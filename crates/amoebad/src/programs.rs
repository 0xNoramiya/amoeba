// SPDX-License-Identifier: Apache-2.0
//! The two programs and their maps, pinned: if the daemon dies, connections keep flowing.

use std::collections::BTreeMap;
use std::fs;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::os::fd::{AsFd, AsRawFd};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use aya::maps::{HashMap, Map, MapData, MapError, PerCpuArray, RingBuf};
use aya::programs::links::{FdLink, LinkOrder};
use aya::programs::{ProgramFd, ProgramInfo, SchedClassifier, TcAttach, TcAttachType, Xdp};
use aya::{EbpfLoader, Pod};
use newborn::sockets::Socket;

const OBJECT: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/amoeba.bpf.o"));
/// `struct Net` of virtax by the four bytes of an address: network u64, at u64, place u32, kind u8, padding.
const NETS: &str = "/sys/fs/bpf/virtax-net/VIRTAX_NETS";

// What bpf/amoeba.h says. Addresses and ports are bytes in network order.

/// The most members of a family who can get newcomers.
pub const MOST_HOMES: usize = 32;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// The first machine's tap.
    pub door: u32,
    pub family: [u8; 4],
    pub own: [u8; 4],
    pub hardware: [u8; 6],
    /// Whether she says nothing but ARP and what callers of hers hear.
    isolated: u8,
    pad: u8,
}

/// Who takes newcomers, and how many callers she has. The program counts up, we set it right.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Home {
    pub tap: u32,
    pub callers: u32,
}
type Homes = [Home; MOST_HOMES];

/// Who gets the newcomers of a port: whoever has the fewest callers.
pub const ANYBODY: u32 = 0;
/// Nobody yet: the group at this port is moving. Any other number is the tap of the member who has the group.
pub const WAIT: u32 = u32::MAX;

/// A port of the family at `door` whose connections may move.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Port {
    door: u32,
    port: [u8; 2],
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Owner {
    pub member: u32,
    state: u32,
    /// When the caller last sent a SYN, by the kernel's clock. It tells a connection from an earlier one of the same
    /// addresses and ports.
    pub dialed: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Stray {
    pub flow: Flow,
    pub member: u32,
    pub acknowledged: [u8; 4],
}

const _: () = assert!(
    size_of::<Member>() == 20 && size_of::<Homes>() == 256 && size_of::<Flow>() == 12 && size_of::<Port>() == 8
);
const _: () = assert!(size_of::<Owner>() == 16 && size_of::<Stray>() == 20);

// SAFETY: plain numbers and bytes, without padding (`Member` names its own).
unsafe impl Pod for Member {}
// SAFETY: as above, and an array of them is one too.
unsafe impl Pod for Home {}
// SAFETY: as above.
unsafe impl Pod for Port {}
// SAFETY: as above.
unsafe impl Pod for Flow {}
// SAFETY: as above.
unsafe impl Pod for Owner {}

pub const MARK_DAEMON: u32 = 0x0a3e_ba01;
const LIVE: u32 = 0;
/// From linux/bpf.h.
const BPF_NOEXIST: u64 = 1;
const BPF_MAP_LOOKUP_AND_DELETE_ELEM: libc::c_long = 21;
const BPF_PROG_TEST_RUN: libc::c_long = 10;
const BPF_F_TEST_XDP_LIVE_FRAMES: u32 = 2;
const GATED: u32 = 1;
const COUNTS: [&str; 8] =
    ["gated_in", "gated_out", "steered_in", "steered_out", "strayed", "no_member", "kept_in", "no_room"];

impl Member {
    pub fn new(door: u32, family: Ipv4Addr, own: Ipv4Addr, isolated: bool) -> Self {
        let (family, own, hardware) = (family.octets(), own.octets(), hardware(own));
        Self { door, family, own, hardware, isolated: isolated.into(), pad: 0 }
    }
    pub fn is_isolated(&self) -> bool {
        self.isolated != 0
    }
}

impl Owner {
    pub fn live(member: u32) -> Self {
        Self { member, state: LIVE, dialed: 0 }
    }
    fn gated(member: u32) -> Self {
        Self { member, state: GATED, dialed: 0 }
    }
    /// Of a caller who dials now, by the clock of the programs.
    fn dialed_now(member: u32) -> Self {
        let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: writes the time to where it is told.
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut now) };
        Self { dialed: now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64, ..Self::live(member) }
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

impl Flow {
    pub fn port(&self) -> u16 {
        u16::from_be_bytes(self.port)
    }
    pub fn is_from(&self, caller: SocketAddrV4) -> bool {
        self.caller == caller.ip().octets() && self.caller_port == caller.port().to_be_bytes()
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

/// The longest IP packet the machine behind a tap takes at once.
pub fn mtu_of(tap: u32) -> Option<usize> {
    let mtu = fs::read_to_string(Path::new("/sys/class/net").join(name_of(tap)?).join("mtu")).ok()?;
    mtu.trim().parse().ok()
}

/// The name of a link that is still there. It goes when its machine does, and its number is not given again.
pub fn name_of(tap: u32) -> Option<String> {
    let mut name = [0; libc::IF_NAMESIZE];
    // SAFETY: a buffer as long as the call asks for.
    if unsafe { libc::if_indextoname(tap, name.as_mut_ptr()) }.is_null() {
        return None;
    }
    // SAFETY: the call wrote a name with a zero at its end.
    Some(unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned())
}

/// Attaches a pinned program in front of all others at a tap.
fn attach(program: &Path, tap: u32, way: TcAttachType, pin: &Path) -> Result<()> {
    if pin.exists() {
        fs::remove_file(pin)?;
    }
    let mut program = SchedClassifier::from_pin(program)?;
    let link = program.attach(tap, TcAttach::Tcx { attach_type: way, order: LinkOrder::first() })?;
    let link: FdLink = program.take_link(link)?.try_into()?;
    link.pin(pin)?;
    Ok(())
}

pub struct Programs {
    pins: PathBuf,
    members: HashMap<MapData, u32, Member>,
    owners: HashMap<MapData, Flow, Owner>,
    /// The same map, for what aya has no call for.
    owners_raw: MapData,
    ports: HashMap<MapData, Port, u32>,
    homes: HashMap<MapData, u32, Homes>,
    counted: PerCpuArray<MapData, u64>,
    as_she_would: ProgramFd,
}

impl Programs {
    /// Takes up what is pinned under `pins`, or loads and pins it. Programs of another build stay as long as they have
    /// members: replacing them is not worth a connection. `seen` is where the pinned object is remembered.
    pub fn open(pins: &Path, seen: &Path) -> Result<Self> {
        let here = pins.join("OWNERS").exists();
        if here && fs::read(seen).is_ok_and(|object| object != OBJECT) {
            // Counted by the links: this build may not be able to read that one's maps.
            if fs::read_dir(pins.join("links"))?.next().is_none() {
                fs::remove_dir_all(pins)?;
                Self::install(pins)?;
            } else {
                println!("the programs of an earlier build stay until no family is left");
                return Self::take_up(pins).context(
                    "these programs are too old for this build: start the earlier one, retire its families, and come back",
                );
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
        let as_she_would: &mut Xdp = object.program_mut("as_she_would").context("as_she_would")?.try_into()?;
        as_she_would.load()?;
        as_she_would.pin(pins.join("as_she_would"))?;
        // OWNERS last: it is what says that the rest is there.
        for name in ["MEMBERS", "HOMES", "PORTS", "STRAYS", "HELD", "COUNTED", "OWNERS"] {
            object.map(name).context(name)?.pin(pins.join(name))?;
        }
        Ok(())
    }

    fn take_up(pins: &Path) -> Result<Self> {
        let map = |name: &str| MapData::from_pin(pins.join(name)).with_context(|| format!("the pinned map {name}"));
        Ok(Self {
            members: HashMap::try_from(Map::HashMap(map("MEMBERS")?))?,
            owners: HashMap::try_from(Map::HashMap(map("OWNERS")?))?,
            owners_raw: map("OWNERS")?,
            ports: HashMap::try_from(Map::HashMap(map("PORTS")?))?,
            homes: HashMap::try_from(Map::HashMap(map("HOMES")?))?,
            counted: PerCpuArray::try_from(Map::PerCpuArray(map("COUNTED")?))?,
            as_she_would: ProgramInfo::from_pin(pins.join("as_she_would"))?.fd()?,
            pins: pins.to_owned(),
        })
    }

    /// What the programs report under this name: `STRAYS`, or packets `HELD` at the gate.
    pub fn reports(&self, name: &str) -> Result<RingBuf<MapData>> {
        Ok(RingBuf::try_from(Map::RingBuf(MapData::from_pin(self.pins.join(name))?))?)
    }

    fn links(&self, tap: u32) -> [PathBuf; 2] {
        ["to_guest", "from_guest"].map(|name| self.pins.join(format!("links/{tap}-{name}")))
    }

    /// Makes the machine behind `tap` a member. First the map, then the programs, by whoever calls what this returns:
    /// until they are attached, virtax's own program drops all she says in the family's name. Attaching takes the
    /// kernel tens of milliseconds, and nobody else has to wait for that.
    #[must_use = "she is no member before the programs are attached"]
    pub fn admit(&mut self, tap: u32, member: Member) -> Result<impl FnOnce() -> Result<()> + Send + use<>> {
        self.members.insert(&tap, &member, 0)?;
        let ([to_guest, from_guest], pins) = (self.links(tap), self.pins.clone());
        Ok(move || {
            std::thread::scope(|both| {
                let other = both.spawn(|| attach(&pins.join("to_guest"), tap, TcAttachType::Egress, &to_guest));
                attach(&pins.join("from_guest"), tap, TcAttachType::Ingress, &from_guest)?;
                other.join().unwrap_or_else(|_| anyhow::bail!("attaching to tap {tap} panicked"))
            })
        })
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
        self.turn_away(tap)?;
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
        if self.homes.get(&tap, 0).is_ok() {
            self.homes.remove(&tap)?;
        }
        for port in self.ports.keys().collect::<Result<Vec<_>, _>>()?.iter().filter(|port| port.door == tap) {
            self.ports.remove(port)?;
        }
        Ok(())
    }

    pub fn taps(&self) -> Result<Vec<u32>> {
        Ok(self.members.keys().collect::<Result<_, _>>()?)
    }

    /// Says who gets the newcomers of these ports of the family at `door`: a member, `ANYBODY`, or nobody while they
    /// `WAIT`. Callers at a port that is not named never move.
    pub fn send_newcomers<'a>(&mut self, door: u32, ports: impl IntoIterator<Item = &'a u16>, to: u32) -> Result<()> {
        for port in ports {
            self.ports
                .insert(&Port { door, port: port.to_be_bytes(), pad: [0; 2] }, &to, 0)
                .context("naming a port")?;
        }
        Ok(())
    }

    /// Who gets the newcomers of a port, if it is named.
    pub fn newcomers(&self, door: u32, port: u16) -> Option<u32> {
        self.ports.get(&Port { door, port: port.to_be_bytes(), pad: [0; 2] }, 0).ok()
    }

    /// Gives a newcomer whom the programs held to the member who has their group. An entry that says otherwise is of an
    /// earlier connection from the same port.
    pub fn welcome(&mut self, flow: &Flow, tap: u32) -> Result<()> {
        if self.owner(flow).is_none_or(|owner| owner.member != tap) {
            self.owners.insert(flow, &Owner::dialed_now(tap), 0)?;
        }
        Ok(())
    }

    /// Says who takes the newcomers of the family at `door`, and how many callers each has.
    pub fn set_homes(&mut self, door: u32, callers: impl IntoIterator<Item = Home>) -> Result<()> {
        let mut homes = Homes::default();
        homes.iter_mut().zip(callers).for_each(|(home, it)| *home = it);
        if self.homes.get(&door, 0).ok() != Some(homes) {
            self.homes.insert(&door, &homes, 0)?;
        }
        Ok(())
    }

    /// Sends no newcomers to this member from here on.
    pub fn turn_away(&mut self, tap: u32) -> Result<()> {
        let Some(door) = self.member(tap).map(|member| member.door) else { return Ok(()) };
        let Ok(homes) = self.homes.get(&door, 0) else { return Ok(()) };
        self.set_homes(door, homes.into_iter().filter(|home| home.tap != tap && home.tap != 0))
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

    /// Forgets a closed connection whose entry was `seen`. When the caller has dialed again from the same port since
    /// then, the entry is the new connection's and stays.
    pub fn forget_closed(&mut self, flow: &Flow, seen: Owner) -> Result<()> {
        // Read and removed in one step. A SYN that comes between that and the way back finds no entry and makes one,
        // which then stands.
        match self.take(flow)? {
            Some(taken) if taken != seen => match self.owners.insert(flow, &taken, BPF_NOEXIST) {
                Err(MapError::SyscallError(error)) if error.io_error.raw_os_error() == Some(libc::EEXIST) => Ok(()),
                other => Ok(other?),
            },
            _ => Ok(()),
        }
    }

    /// Takes the entry out and says what it was.
    fn take(&mut self, flow: &Flow) -> Result<Option<Owner>> {
        #[repr(C)]
        struct Attributes {
            map: u32,
            key: u64,
            value: u64,
            flags: u64,
        }
        let mut owner = Owner::live(0);
        let mut attributes = Attributes {
            map: self.owners_raw.fd().as_fd().as_raw_fd() as u32,
            key: std::ptr::from_ref(flow) as u64,
            value: &raw mut owner as u64,
            flags: 0,
        };
        // SAFETY: the kernel reads a key and writes a value, both as long as the map was made for and alive here.
        let result = unsafe {
            libc::syscall(libc::SYS_bpf, BPF_MAP_LOOKUP_AND_DELETE_ELEM, &raw mut attributes, size_of::<Attributes>())
        };
        if result == 0 {
            return Ok(Some(owner));
        }
        match std::io::Error::last_os_error() {
            error if error.raw_os_error() == Some(libc::ENOENT) => Ok(None),
            error => Err(error).context("taking an entry out of OWNERS"),
        }
    }

    /// Has the machine behind `tap` say a frame: the kernel takes it as if it had come in there.
    pub fn utter(&self, tap: u32, frame: &[u8]) -> Result<()> {
        /// `struct xdp_md`: where the frame begins and ends, and where it came in.
        #[repr(C)]
        struct Packet {
            data: u32,
            data_end: u32,
            data_meta: u32,
            came_in_at: u32,
            queue: u32,
            goes_out_at: u32,
        }
        #[repr(C)]
        #[derive(Default)]
        struct Attributes {
            program: u32,
            result: u32,
            length: u32,
            length_after: u32,
            frame: u64,
            frame_after: u64,
            times: u32,
            took: u32,
            packet_size: u32,
            packet_size_after: u32,
            packet: u64,
            packet_after: u64,
            flags: u32,
            processor: u32,
            at_once: u32,
            pad: u32,
        }
        let length = frame.len() as u32;
        let packet = Packet { data: 0, data_end: length, data_meta: 0, came_in_at: tap, queue: 0, goes_out_at: 0 };
        let mut attributes = Attributes {
            program: self.as_she_would.as_fd().as_raw_fd() as u32,
            length,
            frame: frame.as_ptr() as u64,
            times: 1,
            packet_size: size_of::<Packet>() as u32,
            packet: &raw const packet as u64,
            flags: BPF_F_TEST_XDP_LIVE_FRAMES,
            ..Default::default()
        };
        // SAFETY: the kernel reads a frame and a packet, both as long as we say and alive here.
        let result =
            unsafe { libc::syscall(libc::SYS_bpf, BPF_PROG_TEST_RUN, &raw mut attributes, size_of::<Attributes>()) };
        if result < 0 { Err(std::io::Error::last_os_error().into()) } else { Ok(()) }
    }

    /// What the programs counted. Those of an earlier build may count less.
    pub fn counts(&self) -> Result<BTreeMap<&'static str, u64>> {
        let count = |(at, name): (u32, &&'static str)| Ok((*name, self.counted.get(&at, 0)?.iter().sum()));
        (0..self.counted.len()).zip(&COUNTS).map(count).collect()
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
