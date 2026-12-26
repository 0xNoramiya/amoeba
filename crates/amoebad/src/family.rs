// SPDX-License-Identifier: Apache-2.0
//! Who belongs together, and what the daemon must still know after a restart.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::path::Path;
use std::{fs, io};

use newborn::sockets::Socket;
use serde::{Deserialize, Serialize};

use crate::groups::Group;
use crate::programs::{Flow, Owner};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub machine: String,
    /// The address virtax gave her; the family's, for the first machine.
    pub address: Ipv4Addr,
    pub tap: u32,
    pub generation: u32,
    pub mother: Option<String>,
    /// She gets no newcomers, and is removed when her last caller has left.
    #[serde(default)]
    pub leaving: bool,
    /// She has one caller, and can reach nobody else.
    #[serde(default)]
    pub isolated: bool,
}

/// When a family divides and shrinks by itself. Loads are percent of a machine's processors.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Watch {
    /// A member who is busier than this is divided.
    pub above: u32,
    /// When the others could do all the work and stay below this, a daughter is retired.
    pub below: u32,
    /// How long it has to be so.
    pub seconds: u64,
    pub at_most: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Family {
    /// The first machine's address, which every member holds.
    pub address: Ipv4Addr,
    /// The net the family lives on, by its name in every member.
    pub net: String,
    /// The ports whose connections may move, those of groups too.
    pub ports: BTreeSet<u16>,
    /// Connections that belong together, by their ports. Those at any other port go each their own way.
    #[serde(default)]
    pub groups: Vec<Group>,
    /// The first machine first.
    pub members: Vec<Member>,
    #[serde(default)]
    pub watch: Option<Watch>,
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
    pub fn machines(&self) -> BTreeSet<String> {
        self.members.iter().map(|member| member.machine.clone()).collect()
    }

    /// The groups the member at `tap` has, by their place in the list.
    pub fn groups_of(&self, tap: u32) -> Vec<usize> {
        (0..self.groups.len()).filter(|at| self.groups[*at].home == tap).collect()
    }

    /// The group a connection belongs to, if any.
    pub fn group_of(&self, flow: &Flow) -> Option<usize> {
        self.groups.iter().position(|group| group.ports.contains(&flow.port()))
    }

    /// Whether these callers of one member can be divided: two at least who do not belong together.
    pub fn can_part(&self, callers: &[Flow]) -> bool {
        let groups: BTreeSet<Option<usize>> = callers.iter().map(|flow| self.group_of(flow)).collect();
        let alone = callers.iter().filter(|flow| self.group_of(flow).is_none()).count();
        // One group and one caller without any are not enough: groups and those callers are halved each by themselves.
        groups.iter().flatten().count() > 1 || alone > 1
    }

    /// Whether the member at `tap` owns this connection, going by its entry. The first machine has what nobody was
    /// given.
    pub fn owns(&self, tap: u32, owner: Option<Owner>) -> bool {
        owner.map_or(tap == self.door(), |owner| owner.member == tap)
    }

    /// Whether this socket of the member at `tap` is a stray: a copy of a connection another member owns, or of a
    /// call her mother made, which has an address only her mother has.
    pub fn is_stray(&self, tap: u32, socket: &Socket, owner: Option<Owner>, borrowed: &BTreeSet<Ipv4Addr>) -> bool {
        if socket.here == self.address { !self.owns(tap, owner) } else { borrowed.contains(&socket.here) }
    }

    /// Whether this socket of the member at `tap` is a caller of hers: only those can move.
    pub fn is_caller(&self, tap: u32, socket: &Socket, owner: Option<Owner>) -> bool {
        socket.here == self.address && self.ports.contains(&socket.port) && self.owns(tap, owner)
    }
}

/// Every second one, so that both halves have callers of every kind that lie next to each other in order.
pub fn half<T: Ord>(mut all: Vec<T>) -> Vec<T> {
    all.sort_unstable();
    all.into_iter().skip(1).step_by(2).collect()
}

/// Reads the families. None is not an error, a file that cannot be read is.
pub fn load(path: &Path) -> io::Result<Vec<Family>> {
    match fs::read(path) {
        Ok(text) => Ok(serde_json::from_slice(&text)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Writes them whole or not at all, also when the server stops in the middle.
pub fn save(path: &Path, families: &[Family]) -> io::Result<()> {
    let beside = path.with_extension("new");
    fs::write(&beside, serde_json::to_vec_pretty(families)?)?;
    fs::File::open(&beside)?.sync_all()?;
    fs::rename(&beside, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOOR: u32 = 3;
    const DAUGHTER: u32 = 7;

    fn member(machine: &str, last: u8, tap: u32, generation: u32) -> Member {
        Member {
            machine: machine.into(),
            address: Ipv4Addr::new(10, 64, 0, last),
            tap,
            generation,
            mother: None,
            leaving: false,
            isolated: false,
        }
    }
    fn family() -> Family {
        let members = vec![member("mch_a", 3, DOOR, 0), member("mch_b", 5, DAUGHTER, 1)];
        let (address, net, ports) = (members[0].address, "eth0".into(), [7000].into());
        Family { address, net, ports, groups: vec![], members, watch: None }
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
        let group = |port| Group { ports: [port].into(), home: DOOR };
        let family = Family { ports: [7000, 7001, 80].into(), groups: vec![group(7000), group(7001)], ..family() };
        let can =
            |ports: &[u16]| family.can_part(&ports.iter().map(|port| Flow::from(socket(3, *port))).collect::<Vec<_>>());
        assert!(!can(&[]) && !can(&[7000]) && !can(&[7000, 7000]) && !can(&[80]));
        assert!(can(&[7000, 7001]) && can(&[80, 80]) && can(&[7000, 80, 80]));
        assert!(!can(&[7000, 80]));
        assert_eq!((family.groups_of(DOOR), family.groups_of(DAUGHTER)), (vec![0, 1], vec![]));
    }

    #[test]
    fn a_family_from_before_there_were_groups_is_read() {
        let mut text = serde_json::to_value(family()).unwrap();
        text.as_object_mut().unwrap().remove("groups");
        assert_eq!(serde_json::from_value::<Family>(text).unwrap(), family());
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
