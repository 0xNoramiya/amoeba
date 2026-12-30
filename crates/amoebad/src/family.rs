// SPDX-License-Identifier: Apache-2.0
//! Which machines belong together, and what the daemon must still know after a restart.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::path::Path;
use std::{fs, io};

use newborn::sockets::Socket;
use serde::{Deserialize, Serialize};

use crate::asks::Asks;
use crate::groups::Group;
use crate::programs::{Flow, Owner};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub machine: String,
    /// The address virtax gave the member. For the first machine it is the family's.
    pub address: Ipv4Addr,
    pub tap: u32,
    pub generation: u32,
    pub mother: Option<String>,
    /// It gets no newcomers, and is removed when its last caller has left.
    #[serde(default)]
    pub leaving: bool,
    /// It has one caller, and can reach nothing else.
    #[serde(default)]
    pub isolated: bool,
    /// The number of the division it came from. For the first machine, which came from none, 0.
    #[serde(default)]
    pub division: u64,
    /// It hibernates. It has no tap then, and gets another one when it is woken.
    #[serde(default)]
    pub asleep: bool,
}

/// When a family divides and shrinks automatically. Loads are percent of a machine's processors.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Watch {
    /// A member that is busier than this is divided.
    pub above: u32,
    /// When the others could do all the work and stay below this, a daughter is retired.
    pub below: u32,
    /// How long the condition has to hold.
    pub seconds: u64,
    pub at_most: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Family {
    /// The first machine's address, which every member holds.
    pub address: Ipv4Addr,
    /// The net the family uses, by its name in every member.
    pub net: String,
    /// The ports whose connections may move, including those of groups.
    pub ports: BTreeSet<u16>,
    /// Connections that belong together, by port. Others move independently, except at the ports of `asks`.
    #[serde(default)]
    pub groups: Vec<Group>,
    /// The ports where a newcomer's first words name its group.
    #[serde(default)]
    pub asks: Option<Asks>,
    /// The first machine comes first.
    pub members: Vec<Member>,
    #[serde(default)]
    pub watch: Option<Watch>,
    /// How many divisions there have been, including those that were called off.
    #[serde(default)]
    pub divisions: u64,
    /// Daughters that are gone and whose mothers have not been told.
    #[serde(default)]
    pub gone: Vec<Member>,
    /// Machines of daughters that died in a stateful family. Their disks may hold the only copy of something, so only
    /// the owner removes them.
    #[serde(default)]
    pub left: BTreeSet<String>,
    /// The members keep state that must not be lost. What a daughter's groups changed since its division exists only in
    /// the daughter. So it is removed only by an order with --lose-state, and no group is forgotten to make room.
    #[serde(default)]
    pub stateful: bool,
    /// How many seconds virtax may take to write a member's memory before that member is divided.
    #[serde(default = "ten")]
    pub written_within: u64,
}

/// The default limit: the servers in `docs/minecraft.md` survived 4 to 6 seconds, and with 17 to 20 they shut down.
pub fn ten() -> u64 {
    10
}

/// What a connection belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Belongs {
    /// Nothing: it may move independently.
    Alone,
    /// The group at its port, by the group's index in the list.
    Port(usize),
    /// The group its caller has asked for.
    Asked(u64),
    /// The first machine keeps it: its group is pinned or not known. It is not known if the connection is older than
    /// the question, or if the caller named none.
    First,
}

impl Family {
    pub fn first(&self) -> &Member {
        &self.members[0]
    }
    pub fn id(&self) -> &str {
        &self.first().machine
    }
    pub fn door(&self) -> u32 {
        self.first().tap
    }
    pub fn member(&self, machine: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.machine == machine)
    }
    pub fn member_mut(&mut self, machine: &str) -> Option<&mut Member> {
        self.members.iter_mut().find(|member| member.machine == machine)
    }
    pub fn machines(&self) -> BTreeSet<String> {
        self.members.iter().map(|member| member.machine.clone()).collect()
    }
    /// The machines with the family's label that did not remain from a division that was never finished.
    pub fn kept(&self) -> BTreeSet<String> {
        &self.machines() | &self.left
    }

    /// Takes out a daughter that died.
    pub fn lose(&mut self, machine: &str) {
        if self.stateful {
            self.left.insert(machine.to_owned());
        }
        self.take_out(machine);
    }

    /// Takes out a daughter that is gone. Its groups have no callers left: the next newcomer finds them at the first
    /// machine.
    pub fn take_out(&mut self, machine: &str) {
        let Some(at) = self.members.iter().position(|member| member.machine == machine) else { return };
        let (she, door) = (self.members.remove(at), self.door());
        self.groups.iter_mut().filter(|it| it.home == she.tap).for_each(|it| it.home = door);
        self.gone.push(she);
    }

    /// The member is awake, with everything it had, and virtax has given it another tap.
    pub fn wake(&mut self, machine: &str, tap: u32) {
        let Some(she) = self.member_mut(machine) else { return };
        let before = std::mem::replace(&mut she.tap, tap);
        she.asleep = false;
        self.groups.iter_mut().filter(|it| it.home == before).for_each(|it| it.home = tap);
    }

    /// The daughter that came from the last division, if any. It may be gone again.
    pub fn last_born(&self) -> Option<&Member> {
        let all = self.members.iter().chain(&self.gone);
        all.filter(|she| she.mother.is_some()).find(|she| she.division == self.divisions)
    }

    /// The machine that is told when a daughter is gone: its mother, or the first machine if the mother is gone too.
    pub fn mother_of(&self, daughter: &Member) -> &str {
        let mother = daughter.mother.as_deref().and_then(|mother| self.member(mother));
        mother.map_or(self.id(), |mother| &mother.machine)
    }

    /// The groups of the member at `tap`, by their index in the list.
    pub fn groups_of(&self, tap: u32) -> Vec<usize> {
        (0..self.groups.len()).filter(|at| self.groups[*at].home == tap).collect()
    }

    /// Those of these groups that may move, and how many are pinned.
    pub fn free(&self, groups: Vec<usize>) -> (Vec<usize>, usize) {
        let (pinned, free): (Vec<usize>, _) = groups.into_iter().partition(|at| self.groups[*at].pinned);
        (free, pinned.len())
    }

    /// The group a connection belongs to by its port, if any.
    pub fn group_of(&self, flow: &Flow) -> Option<usize> {
        self.groups.iter().position(|group| group.ports.contains(&flow.port()))
    }

    /// The ports whose connections move independently.
    pub fn alone(&self) -> impl Iterator<Item = &u16> {
        let grouped = |port: &u16| self.groups.iter().any(|group| group.ports.contains(port));
        self.ports.iter().filter(move |port| !grouped(port) && !self.asks_at(**port))
    }

    /// Whether newcomers at this port name their group in their first words.
    pub fn asks_at(&self, port: u16) -> bool {
        self.asks.as_ref().is_some_and(|asks| asks.ports.contains(&port))
    }

    /// What a connection with this entry belongs to.
    pub fn belongs(&self, flow: &Flow, owner: Option<Owner>) -> Belongs {
        match (self.group_of(flow), owner.map_or(0, |owner| owner.group)) {
            (Some(at), _) if self.groups[at].pinned => Belongs::First,
            (Some(at), _) => Belongs::Port(at),
            (None, _) if !self.asks_at(flow.port()) => Belongs::Alone,
            (None, group) if group == 0 || self.asks.as_ref().is_some_and(|asks| asks.pins(group)) => Belongs::First,
            (None, group) => Belongs::Asked(group),
        }
    }

    /// Whether the member at `tap` owns this connection, judging by its entry. The first machine owns connections
    /// without one.
    pub fn owns(&self, tap: u32, owner: Option<Owner>) -> bool {
        owner.map_or(tap == self.door(), |owner| owner.member == tap)
    }

    /// Whether this socket of the member at `tap` is a stray: a copy of a connection another member owns, or of a call
    /// its mother made, from an address that only the mother has.
    pub fn is_stray(&self, tap: u32, socket: &Socket, owner: Option<Owner>, borrowed: &BTreeSet<Ipv4Addr>) -> bool {
        if socket.here == self.address { !self.owns(tap, owner) } else { borrowed.contains(&socket.here) }
    }

    /// Whether this socket of the member at `tap` is one of its callers: only those can move.
    pub fn is_caller(&self, tap: u32, socket: &Socket, owner: Option<Owner>) -> bool {
        socket.here == self.address && self.ports.contains(&socket.port) && self.owns(tap, owner)
    }
}

/// Whether callers that belong to these can be divided: at least two must not belong together.
pub fn can_part(callers: impl IntoIterator<Item = Belongs>) -> bool {
    let (mut groups, mut alone, mut first) = (BTreeSet::new(), 0, 0);
    for it in callers {
        match it {
            Belongs::Alone => alone += 1,
            Belongs::First => first += 1,
            Belongs::Port(_) | Belongs::Asked(_) => drop(groups.insert(it)),
        }
    }
    // One group and one caller without a group are not enough: groups and such callers are halved separately. But
    // callers that the first machine keeps anyway make up its half.
    groups.len() > 1 || alone > 1 || (groups.len() == 1 && first > 0)
}

/// Every second one, so that both halves have callers of every kind that are next to each other in sorted order.
pub fn half<T: Ord>(mut all: Vec<T>) -> Vec<T> {
    all.sort_unstable();
    all.into_iter().skip(1).step_by(2).collect()
}

/// Reads the families. A missing file means none. A file that cannot be read is an error.
pub fn load(path: &Path) -> io::Result<Vec<Family>> {
    match fs::read(path) {
        Ok(text) => Ok(serde_json::from_slice(&text)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Writes the families whole or not at all. It does not wait for a disk, because callers behind a gate would wait too.
pub fn save(path: &Path, families: &[Family]) -> io::Result<()> {
    let beside = path.with_extension("new");
    fs::write(&beside, serde_json::to_vec_pretty(families)?)?;
    fs::rename(&beside, path)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const DOOR: u32 = 3;
    pub const DAUGHTER: u32 = 7;

    fn member(machine: &str, last: u8, tap: u32, generation: u32) -> Member {
        Member {
            machine: machine.into(),
            address: Ipv4Addr::new(10, 64, 0, last),
            tap,
            generation,
            mother: None,
            leaving: false,
            isolated: false,
            division: generation.into(),
            asleep: false,
        }
    }
    pub fn family() -> Family {
        let members = vec![member("mch_a", 3, DOOR, 0), member("mch_b", 5, DAUGHTER, 1)];
        let (address, net, ports) = (members[0].address, "eth0".into(), [7000].into());
        Family {
            address,
            net,
            ports,
            groups: vec![],
            asks: None,
            members,
            watch: None,
            divisions: 1,
            gone: vec![],
            left: BTreeSet::new(),
            stateful: false,
            written_within: 10,
        }
    }
    fn socket(here: u8, port: u16) -> Socket {
        let address = |last| Ipv4Addr::new(10, 64, 0, last);
        Socket { here: address(here), port, there: address(4), there_port: 40000 }
    }

    #[test]
    fn the_first_machine_owns_what_nobody_was_given() {
        assert!(family().owns(DOOR, None));
        assert!(!family().owns(DAUGHTER, None));
        assert!(family().owns(DAUGHTER, Some(Owner::live(DAUGHTER))));
        assert!(!family().owns(DOOR, Some(Owner::live(DAUGHTER))));
    }

    #[test]
    fn strays_are_copies_of_what_another_has() {
        let none = BTreeSet::new();
        let hers = Some(Owner::live(DAUGHTER));
        assert!(family().is_stray(DOOR, &socket(3, 7000), hers, &none));
        assert!(!family().is_stray(DAUGHTER, &socket(3, 7000), hers, &none));
        assert!(family().is_stray(DAUGHTER, &socket(3, 22), None, &none), "a port that never moves is copied too");
        assert!(!family().is_stray(DAUGHTER, &socket(5, 50000), None, &none), "a call she made in her own name");
        assert!(family().is_stray(DAUGHTER, &socket(3 + 90, 50000), None, &[Ipv4Addr::new(10, 64, 0, 93)].into()));
    }

    #[test]
    fn only_callers_on_named_ports_is_caller() {
        assert!(family().is_caller(DOOR, &socket(3, 7000), None));
        assert!(!family().is_caller(DOOR, &socket(3, 22), None));
        assert!(!family().is_caller(DOOR, &socket(3, 7000), Some(Owner::live(DAUGHTER))));
    }

    #[test]
    fn callers_of_one_group_cannot_part() {
        let group = |port| Group { ports: [port].into(), home: DOOR, pinned: false };
        let family = Family { ports: [7000, 7001, 80].into(), groups: vec![group(7000), group(7001)], ..family() };
        let can =
            |ports: &[u16]| can_part(ports.iter().map(|port| family.belongs(&Flow::from(socket(3, *port)), None)));
        assert!(!can(&[]) && !can(&[7000]) && !can(&[7000, 7000]) && !can(&[80]));
        assert!(can(&[7000, 7001]) && can(&[80, 80]) && can(&[7000, 80, 80]));
        assert!(!can(&[7000, 80]));
        assert_eq!((family.groups_of(DOOR), family.groups_of(DAUGHTER)), (vec![0, 1], vec![]));
        assert_eq!(family.alone().collect::<Vec<_>>(), [&80]);
    }

    #[test]
    fn what_is_pinned_is_the_first_machines() {
        let group = |port, pinned| Group { ports: [port].into(), home: DOOR, pinned };
        let by = "GET /room/([^ /?]+)".parse().unwrap();
        let asks = Asks { ports: [8080].into(), by, pinned: ["lobby".into()].into() };
        let groups = vec![group(7000, true), group(7001, false)];
        let family = Family { ports: [7000, 7001, 8080].into(), groups, asks: Some(asks), ..family() };
        assert_eq!(family.free(family.groups_of(DOOR)), (vec![1], 1));
        let belongs = |port, of| family.belongs(&Flow::from(socket(3, port)), Some(Owner::live(DOOR).asking(of)));
        assert_eq!([belongs(7000, 0), belongs(7001, 0)], [Belongs::First, Belongs::Port(1)]);
        let lobby = family.asks.as_ref().unwrap().number("GET /room/lobby HTTP/1.1");
        assert_eq!([belongs(8080, lobby), belongs(8080, 5)], [Belongs::First, Belongs::Asked(5)]);
        assert!(can_part([Belongs::First, Belongs::Port(1)]) && !can_part([Belongs::First, Belongs::First]));
    }

    #[test]
    fn callers_who_asked_part_by_what_they_asked_for() {
        let by = "GET /room/([^ /?]+)".parse().unwrap();
        let asks = Asks { ports: [8080].into(), by, pinned: [].into() };
        let family = Family { ports: [8080].into(), asks: Some(asks), ..family() };
        let entry = |group| Some(Owner::live(DOOR).asking(group));
        let can = |groups: &[u64]| {
            can_part(groups.iter().map(|group| family.belongs(&Flow::from(socket(3, 8080)), entry(*group))))
        };
        assert!(!can(&[]) && !can(&[5, 5, 5]) && !can(&[0, 0]), "nobody knows who belongs together");
        assert!(can(&[5, 6]) && can(&[5, 5, 0]));
        assert_eq!(family.belongs(&Flow::from(socket(3, 8080)), None), Belongs::First);
    }

    #[test]
    fn a_family_from_before_there_were_groups_is_read() {
        let mut text = serde_json::to_value(family()).unwrap();
        text.as_object_mut().unwrap().remove("groups");
        text.as_object_mut().unwrap().remove("asks");
        text.as_object_mut().unwrap().remove("divisions");
        text.as_object_mut().unwrap().remove("gone");
        text.as_object_mut().unwrap().remove("left");
        text.as_object_mut().unwrap().remove("stateful");
        text.as_object_mut().unwrap().remove("written_within");
        text["members"][0].as_object_mut().unwrap().remove("division");
        assert_eq!(serde_json::from_value::<Family>(text).unwrap(), Family { divisions: 0, ..family() });
    }

    #[test]
    fn who_is_taken_out_is_kept_until_her_mother_has_heard() {
        let mut family = family();
        family.groups = vec![Group { ports: [7000].into(), home: DAUGHTER, pinned: false }];
        family.take_out("mch_b");
        assert_eq!((family.machines(), family.groups[0].home), (["mch_a".into()].into(), DOOR));
        assert_eq!(family.gone.iter().map(|she| she.machine.as_str()).collect::<Vec<_>>(), ["mch_b"]);
        assert_eq!(family.mother_of(&family.gone[0]), "mch_a", "the first machine hears of those whose mother is gone");
        family.members.push(Member { mother: Some("mch_b".into()), ..member("mch_c", 6, 8, 2) });
        family.members.push(Member { mother: Some("mch_c".into()), ..member("mch_d", 7, 9, 3) });
        family.take_out("mch_d");
        assert_eq!(family.mother_of(&family.gone[1]), "mch_c");
        family.take_out("mch_x");
        assert_eq!(family.gone.len(), 2);
    }

    #[test]
    fn who_died_with_something_that_has_to_last_is_not_swept_away() {
        let (mut plain, mut stateful) = (family(), Family { stateful: true, ..family() });
        plain.lose("mch_b");
        stateful.lose("mch_b");
        assert_eq!(plain.kept(), ["mch_a".into()].into());
        assert_eq!((stateful.machines(), stateful.kept().len()), (["mch_a".into()].into(), 2));
        let mut retired = Family { stateful: true, ..family() };
        retired.take_out("mch_b");
        assert_eq!(retired.kept(), ["mch_a".into()].into());
    }

    #[test]
    fn who_is_woken_has_her_groups_at_another_tap() {
        let mut family = family();
        let group = |port, home| Group { ports: [port].into(), home, pinned: false };
        family.groups = vec![group(7000, DAUGHTER), group(7001, DOOR)];
        family.members[1].asleep = true;
        family.wake("mch_b", 99);
        assert_eq!((family.members[1].tap, family.members[1].asleep), (99, false));
        assert_eq!(family.groups.iter().map(|it| it.home).collect::<Vec<_>>(), [99, DOOR]);
        family.wake("mch_a", 98);
        assert_eq!((family.door(), family.groups[1].home), (98, 98));
    }

    #[test]
    fn a_division_was_one_also_when_the_daughter_is_gone() {
        let mut family = family();
        (family.members[1].division, family.members[1].mother) = (1, Some("mch_a".into()));
        assert_eq!(family.last_born().map(|she| &*she.machine), Some("mch_b"));
        family.take_out("mch_b");
        assert_eq!(family.last_born().map(|she| &*she.machine), Some("mch_b"));
        family.divisions = 2;
        assert_eq!(family.last_born(), None, "the last one was called off");
    }

    #[test]
    fn half_is_every_second_one() {
        assert_eq!(half(vec![4, 1, 3, 2, 5]), [2, 4]);
        assert_eq!(half(vec![1]), [0; 0]);
    }

    #[test]
    fn what_is_saved_comes_back() {
        let path = std::env::temp_dir().join(format!("amoeba-{}.json", std::process::id()));
        save(&path, &[family()]).unwrap();
        assert_eq!(load(&path).unwrap(), [family()]);
        fs::remove_file(&path).unwrap();
        assert_eq!(load(&path).unwrap(), []);
    }
}
