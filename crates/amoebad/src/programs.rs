// SPDX-License-Identifier: Apache-2.0
//! The two programs and their maps, pinned: if the daemon dies, connections keep flowing.

use std::collections::BTreeMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use aya::maps::{HashMap, Map, MapData, PerCpuArray, RingBuf};
use aya::programs::links::{FdLink, LinkOrder};
use aya::programs::{SchedClassifier, TcAttach, TcAttachType};
use aya::{EbpfLoader, Pod};
use newborn::sockets::Socket;

const OBJECT: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/amoeba.bpf.o"));
/// `struct Net` of virtax by the four bytes of an address: network u64, at u64, place u32, kind u8, padding.
const NETS: &str = "/sys/fs/bpf/virtax-net/VIRTAX_NETS";

// What bpf/amoeba.h says. Addresses and ports are bytes in network order.

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// The first machine's tap.
    pub door: u32,
    pub family: [u8; 4],
    pub own: [u8; 4],
    /// On the door: the tap new callers go to, 0 for the door's own.
    pub newcomers: u32,
    pub hardware: [u8; 6],
    pad: [u8; 2],
}

/// A connection, by its machine's end and its caller's.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Flow {
    pub at: [u8; 4],
    pub caller: [u8; 4],
    pub caller_port: [u8; 2],
    pub port: [u8; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner {
    pub member: u32,
    state: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Stray {
    pub flow: Flow,
    pub member: u32,
    pub acknowledged: [u8; 4],
}

const _: () = assert!(size_of::<Member>() == 24 && size_of::<Flow>() == 12);
const _: () = assert!(size_of::<Owner>() == 8 && size_of::<Stray>() == 20);

// SAFETY: plain numbers and bytes, without padding (`Member` names its own).
unsafe impl Pod for Member {}
// SAFETY: as above.
unsafe impl Pod for Flow {}
// SAFETY: as above.
unsafe impl Pod for Owner {}

pub const MARK_DAEMON: u32 = 0x0a3e_ba01;
const LIVE: u32 = 0;
const GATED: u32 = 1;
const COUNTS: [&str; 6] = ["gated_in", "gated_out", "steered_in", "steered_out", "strayed", "no_member"];

impl Member {
    pub fn new(door: u32, family: Ipv4Addr, own: Ipv4Addr) -> Self {
        Self { door, family: family.octets(), own: own.octets(), newcomers: 0, hardware: hardware(own), pad: [0; 2] }
    }
}

impl Owner {
    pub fn live(member: u32) -> Self {
        Self { member, state: LIVE }
    }
    fn gated(member: u32) -> Self {
        Self { member, state: GATED }
    }
    pub fn is_gated(self) -> bool {
        self.state == GATED
    }
    /// What a gated entry goes back to when its division is called off: the mother has it as before. The first machine
    /// has whatever nobody was given, so there it goes back to nothing.
    fn lifted(self, door: u32) -> Option<Self> {
        (self.member != door).then_some(Self::live(self.member))
    }
}

impl From<Socket> for Flow {
    fn from(socket: Socket) -> Self {
        Self {
            at: socket.here.octets(),
            caller: socket.there.octets(),
            caller_port: socket.there_port.to_be_bytes(),
            port: socket.port.to_be_bytes(),
        }
    }
}

/// The hardware address virtax gives the machine at `address`.
pub fn hardware(address: Ipv4Addr) -> [u8; 6] {
    let [a, b, c, d] = address.octets();
    [2, 0, a, b, c, d]
}

/// The tap of the machine at `address`, from virtax's own map.
pub fn tap_of(address: Ipv4Addr) -> Result<u32> {
    let nets = Map::HashMap(MapData::from_pin(NETS).context("virtax's map of nets: is this a worker?")?);
    let nets: HashMap<_, [u8; 4], [u8; 24]> = HashMap::try_from(nets)?;
    let net = nets.get(&address.octets(), 0).with_context(|| format!("virtax has no net at {address}"))?;
    anyhow::ensure!(net[20] == 1, "{address} is not on this worker");
    Ok(u32::from_ne_bytes([net[16], net[17], net[18], net[19]]))
}

/// Whether the link is still there. It goes when its machine does, and its number is not given again.
pub fn exists(tap: u32) -> bool {
    let mut name = [0; libc::IF_NAMESIZE];
    // SAFETY: a buffer as long as the call asks for.
    !unsafe { libc::if_indextoname(tap, name.as_mut_ptr()) }.is_null()
}

pub struct Programs {
    pins: PathBuf,
    members: HashMap<MapData, u32, Member>,
    owners: HashMap<MapData, Flow, Owner>,
    counted: PerCpuArray<MapData, u64>,
    to_guest: SchedClassifier,
    from_guest: SchedClassifier,
}

impl Programs {
    /// Takes up what is pinned under `pins`, or loads and pins it. Programs of another build stay as long as they have
    /// members: replacing them is not worth a connection. `seen` is where the pinned object is remembered.
    pub fn open(pins: &Path, seen: &Path) -> Result<Self> {
        let here = pins.join("OWNERS").exists();
        if here && fs::read(seen).is_ok_and(|object| object != OBJECT) {
            if Self::take_up(pins)?.members.keys().count() == 0 {
                fs::remove_dir_all(pins)?;
                Self::install(pins)?;
            } else {
                println!("the programs of an earlier build stay until no family is left");
                return Self::take_up(pins);
            }
        } else if !here {
            // A first start that was cut short leaves some of the pins.
            let _ = fs::remove_dir_all(pins);
            Self::install(pins)?;
        }
        fs::write(seen, OBJECT)?;
        Self::take_up(pins)
    }

    fn install(pins: &Path) -> Result<()> {
        fs::create_dir_all(pins.join("links")).context("is bpffs mounted at /sys/fs/bpf?")?;
        let mut object = EbpfLoader::new().load(OBJECT)?;
        for name in ["to_guest", "from_guest"] {
            let program: &mut SchedClassifier = object.program_mut(name).context(name)?.try_into()?;
            program.load()?;
            program.pin(pins.join(name))?;
        }
        // OWNERS last: it is what says that the rest is there.
        for name in ["MEMBERS", "STRAYS", "COUNTED", "OWNERS"] {
            object.map(name).context(name)?.pin(pins.join(name))?;
        }
        Ok(())
    }

    fn take_up(pins: &Path) -> Result<Self> {
        let map = |name: &str| MapData::from_pin(pins.join(name)).with_context(|| format!("the pinned map {name}"));
        Ok(Self {
            members: HashMap::try_from(Map::HashMap(map("MEMBERS")?))?,
            owners: HashMap::try_from(Map::HashMap(map("OWNERS")?))?,
            counted: PerCpuArray::try_from(Map::PerCpuArray(map("COUNTED")?))?,
            to_guest: SchedClassifier::from_pin(pins.join("to_guest"))?,
            from_guest: SchedClassifier::from_pin(pins.join("from_guest"))?,
            pins: pins.to_owned(),
        })
    }

    pub fn strays(&self) -> Result<RingBuf<MapData>> {
        Ok(RingBuf::try_from(Map::RingBuf(MapData::from_pin(self.pins.join("STRAYS"))?))?)
    }

    fn links(&self, tap: u32) -> [PathBuf; 2] {
        ["to_guest", "from_guest"].map(|name| self.pins.join(format!("links/{tap}-{name}")))
    }

    /// Makes the machine behind `tap` a member. First the map, then the programs: until they are attached, virtax's own
    /// program drops all she says in the family's name.
    pub fn admit(&mut self, tap: u32, member: Member) -> Result<()> {
        self.members.insert(&tap, &member, 0)?;
        let [to_guest, from_guest] = self.links(tap);
        for (program, way, pin) in [
            (&mut self.to_guest, TcAttachType::Egress, to_guest),
            (&mut self.from_guest, TcAttachType::Ingress, from_guest),
        ] {
            if pin.exists() {
                fs::remove_file(&pin)?;
            }
            let at_the_front = TcAttach::Tcx { attach_type: way, order: LinkOrder::first() };
            let link = program.attach(tap, at_the_front)?;
            let link: FdLink = program.take_link(link)?.try_into()?;
            link.pin(&pin)?;
        }
        Ok(())
    }

    pub fn member(&self, tap: u32) -> Option<Member> {
        self.members.get(&tap, 0).ok()
    }

    /// Whether the programs are attached to `tap` and she is in the map.
    pub fn is_member(&self, tap: u32) -> bool {
        self.member(tap).is_some() && self.links(tap).iter().all(|pin| pin.exists())
    }

    /// Takes a member out, with every connection she owned. Their callers reach the first machine then, whose reset
    /// tells them the truth.
    pub fn dismiss(&mut self, tap: u32) -> Result<()> {
        for (flow, owner) in self.owned()? {
            if owner.member == tap {
                self.forget(&flow)?;
            }
        }
        for pin in self.links(tap) {
            if pin.exists() {
                fs::remove_file(pin)?;
            }
        }
        if self.member(tap).is_some() {
            self.members.remove(&tap)?;
        }
        Ok(())
    }

    pub fn taps(&self) -> Result<Vec<u32>> {
        Ok(self.members.keys().collect::<Result<_, _>>()?)
    }

    /// Sends new callers of the family at `door` to the member at `tap`.
    pub fn send_newcomers(&mut self, door: u32, tap: u32) -> Result<()> {
        let mut member = self.members.get(&door, 0)?;
        member.newcomers = if tap == door { 0 } else { tap };
        Ok(self.members.insert(&door, &member, 0)?)
    }

    pub fn newcomers(&self, door: u32) -> Result<u32> {
        let to = self.members.get(&door, 0)?.newcomers;
        Ok(if to == 0 { door } else { to })
    }

    pub fn owner(&self, flow: &Flow) -> Option<Owner> {
        self.owners.get(flow, 0).ok()
    }

    pub fn owned(&self) -> Result<BTreeMap<Flow, Owner>> {
        Ok(self.owners.iter().collect::<Result<_, _>>()?)
    }

    /// Shuts the gate for connections of the member at `tap`: from here no packet of theirs passes, either way.
    pub fn gate(&mut self, flows: &[Flow], tap: u32) -> Result<()> {
        flows.iter().try_for_each(|flow| Ok(self.owners.insert(flow, &Owner::gated(tap), 0)?))
    }

    /// Opens it, to the member at `tap`. Each connection is one entry and whole in itself: one that was opened is
    /// hers for good, one that was not can still go back.
    pub fn open_gate(&mut self, flows: &[Flow], tap: u32) -> Result<()> {
        flows.iter().try_for_each(|flow| Ok(self.owners.insert(flow, &Owner::live(tap), 0)?))
    }

    /// Lifts the gate from whichever of `flows` are still behind it. The mother has them as before.
    pub fn lift<'a>(&mut self, flows: impl IntoIterator<Item = &'a Flow>, door: u32) -> Result<usize> {
        let mut lifted = 0;
        for flow in flows {
            let Some(owner) = self.owner(flow).filter(|owner| owner.is_gated()) else { continue };
            match owner.lifted(door) {
                Some(back) => self.owners.insert(flow, &back, 0)?,
                None => self.forget(flow)?,
            }
            lifted += 1;
        }
        Ok(lifted)
    }

    pub fn forget(&mut self, flow: &Flow) -> Result<()> {
        Ok(self.owners.remove(flow)?)
    }

    pub fn counts(&self) -> Result<BTreeMap<&'static str, u64>> {
        let count = |(at, name): (usize, &&'static str)| Ok((*name, self.counted.get(&(at as u32), 0)?.iter().sum()));
        COUNTS.iter().enumerate().map(count).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_that_is_lifted_leaves_things_as_they_were() {
        let (door, daughter) = (3, 7);
        assert_eq!(Owner::gated(door).lifted(door), None, "the first machine has what nobody was given");
        assert_eq!(Owner::gated(daughter).lifted(door), Some(Owner::live(daughter)));
    }

    #[test]
    fn a_flow_is_the_programs_key() {
        let socket = Socket {
            here: Ipv4Addr::new(10, 64, 0, 3),
            port: 7000,
            there: Ipv4Addr::new(10, 64, 0, 4),
            there_port: 0x1234,
        };
        let flow = Flow { at: [10, 64, 0, 3], caller: [10, 64, 0, 4], caller_port: [0x12, 0x34], port: [0x1b, 0x58] };
        assert_eq!(Flow::from(socket), flow);
    }
}
