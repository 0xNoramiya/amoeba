// SPDX-License-Identifier: Apache-2.0
//! Connections that belong together: the players of a room, the two channels of a call. A group here is known by its
//! ports, because a newcomer's first packet has nothing else to tell its group. It is always in one member as a whole.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use anyhow::{Context, Error, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::daemon::Daemon;
use crate::family::Family;
use crate::programs::WAIT;
use crate::tend::Look;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Group {
    pub ports: BTreeSet<u16>,
    /// The tap of the member that has the group.
    pub home: u32,
    /// The group always stays with the first machine.
    #[serde(default)]
    pub pinned: bool,
}

/// As the operator named it.
impl Display for Group {
    fn fmt(&self, out: &mut Formatter) -> fmt::Result {
        let ports: Vec<String> = self.ports.iter().map(ToString::to_string).collect();
        out.write_str(&ports.join(","))
    }
}

/// Groups as the operator names them: `7000`, `7000,7001` for one group at two ports, `7000-7007` for eight groups.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Named(pub Vec<BTreeSet<u16>>);

impl FromStr for Named {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let port = |text: &str| text.parse::<u16>().ok().filter(|port| *port > 0).context("a port is 1 to 65535");
        if let Some((first, last)) = text.split_once('-') {
            let (first, last) = (port(first)?, port(last)?);
            ensure!(first <= last, "the first port comes first");
            return Ok(Self((first..=last).map(|port| [port].into()).collect()));
        }
        Ok(Self(vec![text.split(',').map(port).collect::<Result<_>>()?]))
    }
}

/// Which groups go to the daughter, by index: the largest are dealt out first, so that whole groups come near to half
/// of the callers. `callers` has the callers of each group. `kept` is how many callers, and how many groups, stay in
/// any case. One group alone stays if both are 0.
pub fn share(callers: &[usize], kept: (usize, usize)) -> Vec<usize> {
    let mut order: Vec<usize> = (0..callers.len()).collect();
    order.sort_by_key(|at| Reverse(callers[*at]));
    // Callers and groups that the mother and the daughter have so far.
    let (mut stay, mut go, mut going) = (kept, (0, 0), Vec::new());
    for at in order {
        // The empty groups are shared out by their number, because newcomers will come to them.
        let hers = if callers[at] > 0 { go < stay } else { go.1 < stay.1 };
        let side = if hers { &mut go } else { &mut stay };
        *side = (side.0 + callers[at], side.1 + 1);
        if hers {
            going.push(at);
        }
    }
    going.sort_unstable();
    going
}

impl Daemon {
    /// Holds the newcomers of these groups from here on.
    pub fn halt(&self, family: &Family, groups: &[usize]) -> Result<()> {
        let mut programs = self.programs();
        groups.iter().try_for_each(|at| programs.send_newcomers(family.door(), &family.groups[*at].ports, WAIT))
    }

    /// Sends the newcomers of these groups to the member that has each group, those that were held too.
    pub fn settle(&self, family: &Family, groups: impl IntoIterator<Item = usize>) -> Result<()> {
        for group in groups.into_iter().map(|at| &family.groups[at]) {
            let waited = {
                let mut programs = self.programs();
                programs.send_newcomers(family.door(), &group.ports, group.home)?;
                let mut waited = self.held().at(family.address, &group.ports);
                waited.retain(|flow| !programs.owner(flow).is_some_and(|owner| owner.is_gated()));
                waited.iter().try_for_each(|flow| programs.welcome(flow, group.home))?;
                waited
            };
            self.play(&waited);
        }
        Ok(())
    }

    /// Moves a group of a daughter that is leaving to another member as soon as the group is empty, and not before.
    /// This takes two looks: at the first its newcomers are held, and if it is still empty at the second it moves.
    pub fn rehome(&self, family: &Family, looks: &[Look]) -> Result<()> {
        let leaving: BTreeSet<u32> = family.members.iter().filter(|it| it.leaving).map(|it| it.tap).collect();
        let (mut emptied, mut halted) = (Vec::new(), Vec::new());
        if family.groups.iter().any(|group| leaving.contains(&group.home)) {
            let here = family.address.octets();
            let programs = self.programs();
            let owned = programs.owned()?;
            let taken: BTreeSet<(u32, u16)> = owned
                .iter()
                .filter(|(flow, _)| flow.at == here)
                .map(|(flow, owner)| (owner.member, flow.port()))
                .collect();
            for (at, group) in family.groups.iter().enumerate().filter(|(_, group)| leaving.contains(&group.home)) {
                let waits = group.ports.iter().all(|port| programs.newcomers(family.door(), *port) == Some(WAIT));
                match (group.ports.iter().any(|port| taken.contains(&(group.home, *port))), waits) {
                    (true, _) => {}
                    (false, false) => halted.push(at),
                    (false, true) => emptied.push(at),
                }
            }
        }
        if !emptied.is_empty() {
            let stays =
                |look: &&Look| family.members.iter().any(|it| it.tap == look.tap && !it.leaving && !it.isolated);
            let to = looks.iter().filter(stays).min_by_key(|look| look.callers).map_or(family.door(), |look| look.tap);
            self.change(family.id(), |family| emptied.iter().for_each(|at| family.groups[*at].home = to))?;
        }
        self.halt(family, &halted)?;
        let family = self.family_of(family.id())?;
        let astray = |at: &usize| {
            let (group, programs) = (&family.groups[*at], self.programs());
            !halted.contains(at)
                && group.ports.iter().any(|port| programs.newcomers(family.door(), *port) != Some(group.home))
        };
        let astray: Vec<usize> = (0..family.groups.len()).filter(astray).collect();
        self.settle(&family, astray)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_groups_are_shared_out() {
        let none = (0, 0);
        assert_eq!(share(&[25; 8], none).len(), 4);
        assert_eq!(share(&[10, 1, 1, 1, 7], none), [1, 2, 3, 4], "10 and 10");
        assert_eq!(share(&[100, 3], none), [1], "the large one is not split");
        assert_eq!(share(&[100], none), [0; 0], "nor is one alone");
        assert_eq!(share(&[], none), [0; 0]);
        assert_eq!(share(&[30, 10], (25, 0)), [0], "with 25 who stay anyway");
        assert_eq!(share(&[5, 3, 0, 0, 0, 0], none).len(), 3, "the empty ones are not all given to one");
        assert_eq!(share(&[0, 0], (0, 2)), [0, 1], "two empty ones stay anyway");
    }

    #[test]
    fn the_owner_names_ports_or_a_row_of_groups() {
        let named = |text: &str| text.parse::<Named>().map(|named| named.0).ok();
        assert_eq!(named("7000"), Some(vec![[7000].into()]));
        assert_eq!(named("7000,7100"), Some(vec![[7000, 7100].into()]), "one group at two ports");
        assert_eq!(named("7000-7002"), Some(vec![[7000].into(), [7001].into(), [7002].into()]), "three groups");
        for wrong in ["", "0", "7002-7000", "7000-", "7000,,7001", "70000", "a"] {
            assert_eq!(named(wrong), None, "{wrong:?}");
        }
    }
}
