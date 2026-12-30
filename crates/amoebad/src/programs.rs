// SPDX-License-Identifier: Apache-2.0
//! The BPF programs and their maps. They are pinned: if the daemon dies, connections keep flowing.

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
use newborn::sockets::{Socket, clock};

const OBJECT: &[u8] = aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/amoeba.bpf.o"));
/// virtax's map from the four bytes of an address to its `struct Net`: network u64, at u64, place u32, kind u8,
/// padding.
const NETS: &str = "/sys/fs/bpf/virtax-net/VIRTAX_NETS";

// The types of bpf/amoeba.h. Addresses and ports are bytes in network order.

/// The most members of a family that can get newcomers.
pub const MOST_HOMES: usize = 32;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// The first machine's tap.
    pub door: u32,
    pub family: [u8; 4],
    pub own: [u8; 4],
    pub hardware: [u8; 6],
    /// Whether it may send only ARP and packets to its own callers.
    isolated: u8,
    pad: u8,
}

/// A member that takes newcomers, and how many callers it has. The program increments the count, we correct it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Home {
    pub tap: u32,
    pub callers: u32,
}
type Homes = [Home; MOST_HOMES];

/// Which member gets the newcomers to a port: the one with the fewest callers.
pub const ANYBODY: u32 = 0;
/// No tap has this number: the connection has no owner.
const NOBODY: u32 = 0;
/// None for now: the group at this port is moving. Any other number is the tap of the member that has the group.
pub const WAIT: u32 = u32::MAX;
/// The member that has the group the newcomer asks for.
pub const ASKS: u32 = u32::MAX - 1;
/// The taps of the members that receive the SYNs of newcomers to a port with `ASKS`. The first of them answers.
type Hearing = [u32; MOST_HOMES];
/// How many groups that callers ask for fit into the programs' map.
const MOST_GROUPS: usize = 65536;

/// A port of the family at `door` whose connections may move.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Port {
    door: u32,
    port: [u8; 2],
    pad: [u8; 2],
}

/// A group of the family at `door` that callers ask for.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Group {
    door: u32,
    pad: u32,
    group: u64,
}

/// A caller that has sent no data yet at a port with `ASKS`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Begins {
    /// When its SYN came, by the kernel's clock, in nanoseconds. 0 if unknown.
    dialed: u64,
    /// How long it took to acknowledge our answer, in microseconds. 0 if it has not.
    way: u32,
    number: [u8; 4],
}

/// A connection, by the machine's end and the caller's.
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
    /// When the caller last sent a SYN, by the kernel's clock. It tells a connection from an earlier one with the same
    /// addresses and ports.
    pub dialed: u64,
    /// The number of the group the caller asked for at a port with `ASKS`, or 0 if we know of none.
    pub group: u64,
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
const _: () = assert!(size_of::<Owner>() == 24 && size_of::<Stray>() == 20 && size_of::<Group>() == 16);
const _: () = assert!(size_of::<Begins>() == 16);

// SAFETY: plain numbers and bytes, without hidden padding (`Member` declares its own).
unsafe impl Pod for Member {}
// SAFETY: as above, and so is an array of them.
unsafe impl Pod for Home {}
// SAFETY: as above.
unsafe impl Pod for Port {}
// SAFETY: as above.
unsafe impl Pod for Flow {}
// SAFETY: as above.
unsafe impl Pod for Owner {}
// SAFETY: as above.
unsafe impl Pod for Group {}
// SAFETY: as above.
unsafe impl Pod for Begins {}

pub const MARK_DAEMON: u32 = 0x0a3e_ba01;
const LIVE: u32 = 0;
/// From linux/bpf.h.
const BPF_NOEXIST: u64 = 1;
const BPF_MAP_LOOKUP_AND_DELETE_ELEM: libc::c_long = 21;
const BPF_PROG_TEST_RUN: libc::c_long = 10;
const BPF_F_TEST_XDP_LIVE_FRAMES: u32 = 2;
const GATED: u32 = 1;
const COMING: u32 = 2;
const COUNTS: [&str; 9] =
    ["gated_in", "gated_out", "steered_in", "steered_out", "strayed", "no_member", "kept_in", "no_room", "dialed"];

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
        Self { member, state: LIVE, dialed: 0, group: 0 }
    }
    /// The same for a caller that asked for this group.
    pub fn asking(self, group: u64) -> Self {
        Self { group, ..self }
    }
    pub fn gated(member: u32) -> Self {
        Self { state: GATED, ..Self::live(member) }
    }
    /// For a caller that dials now, by the clock of the programs.
    fn dialed_now(member: u32) -> Self {
        Self { dialed: clock() * 1_000, ..Self::live(member) }
    }
    pub fn is_gated(self) -> bool {
        self.state == GATED
    }
    /// Whether the caller's first data was passed on to this member, which has not answered yet.
    pub fn is_coming_to(self, member: u32) -> bool {
        self.state == COMING && self.member == member
    }
    /// Whether packets pass: neither gated nor waiting for a first answer.
    pub fn is_live(self) -> bool {
        self.state == LIVE
    }
    /// What a gated entry becomes when its division is called off: the mother has the connection as before. The first
    /// machine owns every connection without an entry, so its own entries are removed. Not at a port with `ASKS`: there
    /// a caller without an entry is one that has sent no data yet.
    fn lifted(self, door: u32, asks: bool) -> Option<Self> {
        (asks || self.member != door).then_some(Self::live(self.member).asking(self.group))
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

/// What a map has for a key, if anything. A failed look is not the same as nothing.
fn found<T>(looked: Result<T, MapError>) -> Result<Option<T>> {
    match looked {
        Ok(it) => Ok(Some(it)),
        Err(MapError::KeyNotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The tap of the machine at `address`, from virtax's own map.
pub fn tap_of(address: Ipv4Addr) -> Result<u32> {
    let nets = Map::HashMap(MapData::from_pin(NETS).context("virtax's map of nets: is this a worker?")?);
    let nets: HashMap<_, [u8; 4], [u8; 24]> = HashMap::try_from(nets)?;
    let net = nets.get(&address.octets(), 0).with_context(|| format!("virtax has no net at {address}"))?;
    anyhow::ensure!(net[20] == 1, "{address} is not on this worker");
    Ok(u32::from_ne_bytes([net[16], net[17], net[18], net[19]]))
}

/// The longest IP packet that the machine behind a tap accepts.
pub fn mtu_of(tap: u32) -> Option<usize> {
    let mtu = fs::read_to_string(Path::new("/sys/class/net").join(name_of(tap)?).join("mtu")).ok()?;
    mtu.trim().parse().ok()
}

/// The name of a tap, if it still exists. A tap goes when its machine does, and its number is not used again.
pub fn name_of(tap: u32) -> Option<String> {
    let mut name = [0; libc::IF_NAMESIZE];
    // SAFETY: the buffer is as long as the call requires.
    if unsafe { libc::if_indextoname(tap, name.as_mut_ptr()) }.is_null() {
        return None;
    }
    // SAFETY: the call wrote a name that ends with a zero.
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
    /// The same map, for a call that aya does not have.
    owners_raw: MapData,
    ports: HashMap<MapData, Port, u32>,
    homes: HashMap<MapData, u32, Homes>,
    hearing: HashMap<MapData, u32, Hearing>,
    begins: HashMap<MapData, Flow, Begins>,
    groups: HashMap<MapData, Group, u32>,
    /// A copy of `groups`. Only we write to that map, and we look a group up for every newcomer.
    known: BTreeMap<Group, u32>,
    counted: PerCpuArray<MapData, u64>,
    as_she_would: ProgramFd,
}

impl Programs {
    /// Takes over the programs pinned under `pins`, or loads and pins them. Programs of another build stay as long as
    /// they have members: replacing them is not worth a lost connection. `seen` is the file with a copy of the pinned
    /// object.
    pub fn open(pins: &Path, seen: &Path) -> Result<Self> {
        let here = pins.join("OWNERS").exists();
        if here && fs::read(seen).is_ok_and(|object| object != OBJECT) {
            // Members are counted by their links: this build may not be able to read the other one's maps.
            if fs::read_dir(pins.join("links"))?.next().is_none() {
                fs::remove_dir_all(pins)?;
                Self::install(pins)?;
            } else {
                println!("the programs of an earlier build stay until no family is left");
                return Self::take_up(pins).context(
                    "these programs are too old for this build: start the earlier one, retire its families, and come \
                     back",
                );
            }
        } else if !here {
            // An interrupted first start leaves some of the pins.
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
        // OWNERS last: its pin is the sign that all the others are there.
        for name in ["MEMBERS", "HOMES", "PORTS", "HEARING", "GROUPS", "BEGINS", "STRAYS", "HELD", "COUNTED", "OWNERS"]
        {
            object.map(name).context(name)?.pin(pins.join(name))?;
        }
        Ok(())
    }

    fn take_up(pins: &Path) -> Result<Self> {
        let map = |name: &str| MapData::from_pin(pins.join(name)).with_context(|| format!("the pinned map {name}"));
        let groups: HashMap<_, Group, u32> = HashMap::try_from(Map::HashMap(map("GROUPS")?))?;
        Ok(Self {
            hearing: HashMap::try_from(Map::HashMap(map("HEARING")?))?,
            begins: HashMap::try_from(Map::LruHashMap(map("BEGINS")?))?,
            known: groups.iter().collect::<Result<_, _>>()?,
            groups,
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

    /// The ring buffer with this name: `STRAYS`, or `HELD` for packets stopped at the gate.
    pub fn reports(&self, name: &str) -> Result<RingBuf<MapData>> {
        Ok(RingBuf::try_from(Map::RingBuf(MapData::from_pin(self.pins.join(name))?))?)
    }

    fn links(&self, tap: u32) -> [PathBuf; 2] {
        ["to_guest", "from_guest"].map(|name| self.pins.join(format!("links/{tap}-{name}")))
    }

    /// Makes the machine behind `tap` a member. This writes the map, and the closure it returns attaches the programs.
    /// Until that is called, virtax's own program drops all that the machine sends from the family address. Attaching
    /// takes the kernel tens of milliseconds, and nothing else has to wait for that.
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

    /// A member was woken and has another tap: all entries for `before` change to `tap`, and for the first machine the
    /// door too. As with `admit`, the closure this returns attaches the programs.
    #[must_use = "she is no member before the programs are attached"]
    pub fn wake(&mut self, before: u32, tap: u32, she: Member) -> Result<impl FnOnce() -> Result<()> + Send + use<>> {
        let now = |it: u32| if it == before { tap } else { it };
        for (other, member) in self.members.iter().collect::<Result<Vec<_>, _>>()? {
            if member.door == before && other != before {
                self.members.insert(&other, &Member { door: tap, ..member }, 0)?;
            }
        }
        for (port, to) in self.ports.iter().collect::<Result<Vec<_>, _>>()? {
            if port.door == before || to == before {
                self.ports.insert(&Port { door: now(port.door), ..port }, &now(to), 0)?;
            }
        }
        for (door, homes) in self.homes.iter().collect::<Result<Vec<_>, _>>()? {
            if door == before || homes.iter().any(|home| home.tap == before) {
                self.homes.insert(&now(door), &homes.map(|home| Home { tap: now(home.tap), ..home }), 0)?;
            }
        }
        for (door, hearing) in self.hearing.iter().collect::<Result<Vec<_>, _>>()? {
            if door == before || hearing.contains(&before) {
                self.hearing.insert(&now(door), &hearing.map(now), 0)?;
            }
        }
        for (group, home) in self.known.clone() {
            if group.door == before || home == before {
                self.give_group(now(group.door), group.group, now(home))?;
            }
        }
        for (flow, owner) in self.owned()?.into_iter().filter(|(_, owner)| owner.member == before) {
            self.owners.insert(&flow, &Owner { member: tap, ..owner }, 0)?;
        }
        // No entry for the old tap is needed any more.
        self.dismiss(before)?;
        self.admit(tap, she)
    }

    pub fn member(&self, tap: u32) -> Option<Member> {
        self.members.get(&tap, 0).ok()
    }

    /// Whether `tap` is in the map and the programs are attached to it.
    pub fn is_member(&self, tap: u32) -> bool {
        self.member(tap).is_some() && self.links(tap).iter().all(|pin| pin.exists())
    }

    /// Removes a member and the entries of all its connections. Their callers then reach the first machine, whose
    /// kernel does not know them and resets them.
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
        self.name_no_port(tap)?;
        // The next caller that asks for one of its groups gets another member for it.
        let hers: Vec<Group> =
            self.known.iter().filter(|(group, home)| group.door == tap || **home == tap).map(|(it, _)| *it).collect();
        hers.iter().try_for_each(|it| self.forget_group(it.door, it.group))?;
        for door in self.hearing.keys().collect::<Result<Vec<_>, _>>()? {
            let hear = self.hearing(door);
            if door == tap {
                self.hearing.remove(&door)?;
            } else if hear.contains(&tap) {
                self.set_hearing(door, &hear.into_iter().filter(|other| *other != tap).collect::<Vec<_>>())?;
            }
        }
        Ok(())
    }

    /// The members that receive the SYNs of newcomers to the ports of `door` with `ASKS`. The first one answers.
    pub fn hearing(&self, door: u32) -> Vec<u32> {
        let hear = self.hearing.get(&door, 0).unwrap_or_default();
        hear.into_iter().take_while(|tap| *tap != 0).collect()
    }

    pub fn set_hearing(&mut self, door: u32, taps: &[u32]) -> Result<()> {
        let mut hear = Hearing::default();
        hear.iter_mut().zip(taps).for_each(|(at, tap)| *at = *tap);
        self.hearing.insert(&door, &hear, 0).context("saying who hears newcomers")
    }

    /// The sequence number of a caller's first byte, from its SYN or its acknowledgement.
    pub fn begins(&self, flow: &Flow) -> Option<u32> {
        self.begins.get(flow, 0).ok().map(|begins| u32::from_be_bytes(begins.number))
    }

    /// How long ago a caller dialed, and its round-trip time, both in microseconds. `None` if one of them is not known.
    pub fn dialed_ago(&self, flow: &Flow) -> Option<(i64, i64)> {
        let begins = self.begins.get(flow, 0).ok().filter(|begins| begins.dialed != 0 && begins.way != 0)?;
        Some((clock().saturating_sub(begins.dialed / 1_000) as i64, begins.way.into()))
    }

    /// Records the start of a connection whose SYN the daemon sent to the members, and not the programs.
    pub fn dialed(&mut self, flow: &Flow, syn: &[u8]) -> Result<()> {
        if let Some((sequence, ..)) = crate::wire::words(syn) {
            let number = sequence.wrapping_add(1).to_be_bytes();
            self.begins.insert(flow, &Begins { dialed: clock() * 1_000, way: 0, number }, 0)?;
        }
        Ok(())
    }

    /// The member that has a group.
    pub fn home_of(&self, door: u32, group: u64) -> Option<u32> {
        self.known.get(&Group { door, pad: 0, group }).copied()
    }

    /// The groups callers ask for in the family at `door`, and the member that has each.
    pub fn groups_at(&self, door: u32) -> Vec<(u64, u32)> {
        let all = Group { door, pad: 0, group: 0 }..=Group { door, pad: 0, group: u64::MAX };
        self.known.range(all).map(|(it, home)| (it.group, *home)).collect()
    }

    /// Whether there is hardly room for more groups. All families share the map.
    pub fn is_crowded(&self) -> bool {
        self.known.len() > MOST_GROUPS / 4 * 3
    }

    pub fn give_group(&mut self, door: u32, group: u64, home: u32) -> Result<()> {
        let group = Group { door, pad: 0, group };
        self.groups.insert(&group, &home, 0).context("writing down who has a group")?;
        self.known.insert(group, home);
        Ok(())
    }

    pub fn forget_group(&mut self, door: u32, group: u64) -> Result<()> {
        let group = Group { door, pad: 0, group };
        if self.known.remove(&group).is_some() {
            self.groups.remove(&group)?;
        }
        Ok(())
    }

    /// The member with the fewest callers among those that take newcomers.
    pub fn emptiest(&self, door: u32) -> u32 {
        let homes = self.homes.get(&door, 0).unwrap_or_default();
        let named = homes.iter().filter(|home| home.tap != 0 && self.member(home.tap).is_some());
        named.min_by_key(|home| home.callers).map_or(door, |home| home.tap)
    }

    /// Assigns a newcomer to the member that has its group. The member has not received anything from it yet. Returns
    /// false when the table is full.
    pub fn let_in(&mut self, flow: &Flow, home: u32, group: u64) -> Result<bool> {
        let door = self.member(home).map_or(home, |member| member.door);
        if !self.write(flow, Owner { state: COMING, group, ..Owner::dialed_now(home) })? {
            return Ok(false);
        }
        // Otherwise all newcomers until the next count would go to the same member.
        if let Ok(mut homes) = self.homes.get(&door, 0)
            && let Some(it) = homes.iter_mut().find(|it| it.tap == home)
        {
            it.callers += 1;
            self.homes.insert(&door, &homes, 0)?;
        }
        Ok(true)
    }

    /// Records a caller that the member at `tap` already has. What it asked for is not known.
    pub fn keep(&mut self, flow: &Flow, tap: u32) -> Result<bool> {
        self.write(flow, Owner::live(tap))
    }

    /// Until this connection of the member at `tap` is forgotten, no member owns it: what the member sends on it counts
    /// as a stray's. False when the caller has dialed again since, or the table is full.
    pub fn disown(&mut self, flow: &Flow, tap: u32) -> Result<bool> {
        match self.owner(flow) {
            Some(owner) if owner == Owner::live(NOBODY) => Ok(true),
            Some(owner) if owner != Owner::live(tap) => Ok(false),
            _ => self.write(flow, Owner::live(NOBODY)),
        }
    }

    /// Forgets a connection that no member owns.
    pub fn forget_nobodys(&mut self, flow: &Flow) -> Result<()> {
        // The daemon also removes entries that belong to no member, so this one may be gone.
        if self.owner(flow) == Some(Owner::live(NOBODY)) { self.forget(flow) } else { Ok(()) }
    }

    /// False when the table is full.
    fn write(&mut self, flow: &Flow, owner: Owner) -> Result<bool> {
        match self.owners.insert(flow, &owner, 0) {
            Err(MapError::SyscallError(error)) if error.io_error.raw_os_error() == Some(libc::E2BIG) => Ok(false),
            other => Ok(other.map(|()| true)?),
        }
    }

    pub fn taps(&self) -> Result<Vec<u32>> {
        Ok(self.members.keys().collect::<Result<_, _>>()?)
    }

    /// Sets where newcomers to these ports of the family at `door` go: to a member, `ANYBODY`, `ASKS`, or nowhere while
    /// they `WAIT`. Callers at a port that is not named never move.
    pub fn send_newcomers<'a>(&mut self, door: u32, ports: impl IntoIterator<Item = &'a u16>, to: u32) -> Result<()> {
        for port in ports {
            self.ports
                .insert(&Port { door, port: port.to_be_bytes(), pad: [0; 2] }, &to, 0)
                .context("naming a port")?;
        }
        Ok(())
    }

    /// From now on newcomers go to the first machine, whatever the port.
    pub fn name_no_port(&mut self, door: u32) -> Result<()> {
        for port in self.ports.keys().collect::<Result<Vec<_>, _>>()?.iter().filter(|port| port.door == door) {
            self.ports.remove(port)?;
        }
        Ok(())
    }

    /// Where newcomers to a port go, if it is named.
    pub fn newcomers(&self, door: u32, port: u16) -> Option<u32> {
        self.ports.get(&Port { door, port: port.to_be_bytes(), pad: [0; 2] }, 0).ok()
    }

    /// Assigns a newcomer that the programs held to the member that has its group. An entry for another member belongs
    /// to an earlier connection from the same port.
    pub fn welcome(&mut self, flow: &Flow, tap: u32) -> Result<()> {
        if self.owner(flow).is_none_or(|owner| owner.member != tap) {
            self.owners.insert(flow, &Owner::dialed_now(tap), 0)?;
        }
        Ok(())
    }

    /// Sets which members take the newcomers of the family at `door`, and how many callers each has.
    pub fn set_homes(&mut self, door: u32, callers: impl IntoIterator<Item = Home>) -> Result<()> {
        let mut homes = Homes::default();
        homes.iter_mut().zip(callers).for_each(|(home, it)| *home = it);
        if self.homes.get(&door, 0).ok() != Some(homes) {
            self.homes.insert(&door, &homes, 0)?;
        }
        Ok(())
    }

    /// From now on this member gets no newcomers.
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

    /// Shuts the gate for connections of the member at `tap`: from now on none of their packets pass, in either
    /// direction. Returns those whose first data the member has not answered yet, because it may not have received it.
    pub fn gate(&mut self, flows: &[Flow], tap: u32) -> Result<Vec<Flow>> {
        let mut unheard = Vec::new();
        for flow in flows {
            let before = found(self.owners.get(flow, 0))?;
            let group = before.map_or(0, |owner| owner.group);
            self.owners.insert(flow, &Owner::gated(tap).asking(group), 0)?;
            if before.is_some_and(|owner| owner.state == COMING) {
                unheard.push(*flow);
            }
        }
        Ok(unheard)
    }

    /// Opens the gate to the member at `tap`. Each connection is a single entry: once opened it belongs to that member
    /// for good, and until then it can still go back.
    pub fn open_gate(&mut self, flows: &[Flow], tap: u32) -> Result<()> {
        flows.iter().try_for_each(|flow| {
            let group = found(self.owners.get(flow, 0))?.map_or(0, |owner| owner.group);
            Ok(self.owners.insert(flow, &Owner::live(tap).asking(group), 0)?)
        })
    }

    /// Lifts the gate from those of `flows` that are still behind it: the mother has them as before. Returns those. If
    /// it cannot be lifted from some, it is lifted from the others all the same, and the error says how many wait.
    pub fn lift<'a>(&mut self, flows: impl IntoIterator<Item = &'a Flow>, door: u32) -> (Vec<Flow>, Result<()>) {
        let (mut lifted, mut shut, mut why) = (Vec::new(), 0, None);
        for flow in flows {
            match self.lift_one(flow, door) {
                Ok(true) => lifted.push(*flow),
                Ok(false) => {}
                Err(error) => {
                    shut += 1;
                    why.get_or_insert(error);
                }
            }
        }
        let left = |error: anyhow::Error| Err(error.context(format!("{shut} connections are still behind the gate")));
        (lifted, why.map_or(Ok(()), left))
    }

    /// Whether this connection was behind the gate. Not to know it is an error.
    fn lift_one(&mut self, flow: &Flow, door: u32) -> Result<bool> {
        let Some(owner) = found(self.owners.get(flow, 0))?.filter(|owner| owner.is_gated()) else { return Ok(false) };
        let asks = found(self.ports.get(&Port { door, port: flow.port, pad: [0; 2] }, 0))? == Some(ASKS);
        match owner.lifted(door, asks) {
            Some(back) => self.owners.insert(flow, &back, 0)?,
            None => self.forget(flow)?,
        }
        Ok(true)
    }

    pub fn forget(&mut self, flow: &Flow) -> Result<()> {
        self.forget_begins(flow)?;
        Ok(self.owners.remove(flow)?)
    }

    /// Forgets where a connection began, before its entry is removed: after that the number is the next connection's. A
    /// caller that goes on without an entry is then read from the middle, and we do not wait for a beginning.
    fn forget_begins(&mut self, flow: &Flow) -> Result<()> {
        match self.begins.remove(flow) {
            Err(MapError::SyscallError(error)) if error.io_error.raw_os_error() == Some(libc::ENOENT) => Ok(()),
            Err(MapError::KeyNotFound) => Ok(()),
            other => Ok(other?),
        }
    }

    /// Forgets a closed connection whose entry was `seen`. If the caller has dialed again from the same port since
    /// then, the entry belongs to the new connection and stays.
    pub fn forget_closed(&mut self, flow: &Flow, seen: Owner) -> Result<()> {
        self.forget_begins(flow)?;
        // Read and removed in one step. If a SYN creates a new entry before this one is put back, the new entry stays.
        match self.take(flow)? {
            Some(taken) if taken != seen => match self.owners.insert(flow, &taken, BPF_NOEXIST) {
                Err(MapError::SyscallError(error)) if error.io_error.raw_os_error() == Some(libc::EEXIST) => Ok(()),
                other => Ok(other?),
            },
            _ => Ok(()),
        }
    }

    /// Removes an entry and returns it.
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
        // SAFETY: the kernel reads the key and writes the value. Both have the size the map was made for, and are alive
        // here.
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

    /// Sends a frame in the name of the machine behind `tap`: the kernel takes it as if it had come in there.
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
        // SAFETY: the kernel reads the frame and the packet. Both are as long as we say, and alive here.
        let result =
            unsafe { libc::syscall(libc::SYS_bpf, BPF_PROG_TEST_RUN, &raw mut attributes, size_of::<Attributes>()) };
        if result < 0 { Err(std::io::Error::last_os_error().into()) } else { Ok(()) }
    }

    /// The counters of the programs. Those of an earlier build may have fewer.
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
        assert_eq!(Owner::gated(door).lifted(door, false), None, "the first machine has what nobody was given");
        assert_eq!(Owner::gated(daughter).lifted(door, false), Some(Owner::live(daughter)));
        let asked = Owner::gated(door).asking(9).lifted(door, true);
        assert_eq!(asked, Some(Owner::live(door).asking(9)), "without an entry they would be a newcomer");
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
