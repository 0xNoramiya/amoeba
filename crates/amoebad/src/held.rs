// SPDX-License-Identifier: Apache-2.0
//! What is said while the gate is shut, by the callers and by the daughter. It is kept, and played when the gate opens.
//! Without it everybody waits for their own retransmission timer, which has doubled a few times by then.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyhow::Result;
use aya::maps::{MapData, RingBuf};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

use crate::asks::BESIDE;
use crate::daemon::Daemon;
use crate::programs::{ANYBODY, Flow, Owner, WAIT, mtu_of};
use crate::wire::{self, Place, cut};

/// All that is kept at most, in bytes. What does not fit is lost, and whoever said it says it again.
const MOST: usize = 64 << 20;
/// What the programs say in front of each packet: the connection, how long the packet is, and who said it.
const HEAD: usize = size_of::<Flow>() + 8;

/// A caller, or the machine behind a tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum By {
    Caller,
    Machine(u32),
}

/// What was said on one connection, in the order it came, and where in it the packet is that says the same.
#[derive(Default)]
struct Said {
    packets: Vec<(By, Vec<u8>)>,
    places: HashMap<(By, Place), usize>,
}

/// Packets by their connection.
#[derive(Default)]
pub struct Held {
    said: HashMap<Flow, Said>,
    bytes: usize,
}

impl Held {
    /// Keeps a packet. One that says the same bytes again replaces the earlier one: it acknowledges as much or more.
    pub fn keep(&mut self, flow: Flow, by: By, packet: &[u8]) {
        let Some(place) = wire::place(packet) else { return };
        if self.bytes + packet.len() + BESIDE > MOST {
            return;
        }
        let Said { packets, places } = self.said.entry(flow).or_default();
        self.bytes += packet.len() + BESIDE;
        match places.entry((by, place)) {
            Entry::Occupied(at) => {
                let (_, kept) = &mut packets[*at.get()];
                self.bytes -= kept.len() + BESIDE;
                *kept = packet.to_vec();
            }
            Entry::Vacant(at) => {
                at.insert(packets.len());
                packets.push((by, packet.to_vec()));
            }
        }
    }

    /// The connections to these ports of `address` of which something is kept.
    pub fn at(&self, address: Ipv4Addr, ports: &BTreeSet<u16>) -> Vec<Flow> {
        let there = |flow: &&Flow| flow.at == address.octets() && ports.contains(&flow.port());
        self.said.keys().filter(there).copied().collect()
    }

    fn take(&mut self, flow: &Flow) -> Vec<(By, Vec<u8>)> {
        let packets = self.said.remove(flow).unwrap_or_default().packets;
        self.bytes -= packets.iter().map(|(_, packet)| packet.len() + BESIDE).sum::<usize>();
        packets
    }
}

/// The connection, who spoke and the packet in one report of the programs.
fn read(report: &[u8]) -> Option<(Flow, By, &[u8])> {
    let (head, rest) = report.split_at_checked(HEAD)?;
    // SAFETY: a Flow is plain bytes, and the head is longer than one.
    let flow = unsafe { head.as_ptr().cast::<Flow>().read_unaligned() };
    let number = |at: usize| head[at..at + 4].try_into().map(u32::from_ne_bytes).ok();
    let (length, by) = (number(HEAD - 8)?, number(HEAD - 4)?);
    let by = if by == 0 { By::Caller } else { By::Machine(by) };
    Some((flow, by, rest.get(..length as usize)?))
}

/// Whether a member refused these words before she had the connection, and has it by now. The caller must not hear of it.
/// If she has it no more, she says so again to whatever they say next.
fn is_past(owner: Option<Owner>, member: u32, packet: &[u8]) -> bool {
    wire::refuses(packet) && owner.is_some_and(|owner| owner.is_live() && owner.member == member)
}

/// Reads what the programs held, for ever.
pub async fn listen(reports: RingBuf<MapData>, daemon: Arc<Daemon>) -> Result<()> {
    // SAFETY: the ring buffer owns its descriptor and keeps it open and the same for as long as it lives.
    let mut reports = unsafe { AsyncFd::register_with_interest(reports, Interest::READABLE) }?;
    loop {
        let mut ready = reports.readable_mut().await?;
        let mut taken = 0;
        while taken < 256
            && let Some(report) = ready.get_inner_mut().next()
        {
            taken += 1;
            if let Some((flow, by, packet)) = read(&report) {
                daemon.hold(flow, by, packet);
            }
        }
        if taken < 256 {
            ready.clear_ready();
        }
        drop(ready);
        tokio::task::yield_now().await;
    }
}

impl Daemon {
    /// Keeps a packet while its gate is shut, or a newcomer's while the group is moving. That may be over since the
    /// program saw it: then it is played now.
    fn hold(self: &Arc<Self>, flow: Flow, by: By, packet: &[u8]) {
        // Whatever we pass on gets new sums, and then nobody could tell any more.
        if by == By::Caller && !wire::is_sound(packet) {
            self.damaged.fetch_add(1, Ordering::Relaxed);
            return;
        }
        if let Some((door, pattern)) = self.asked_at(&flow).filter(|_| by == By::Caller) {
            return self.hear_out(door, &pattern, flow, packet);
        }
        if let By::Machine(member) = by {
            let owner = self.programs().owner(&flow);
            if wire::resets(packet) && owner.is_some_and(|owner| owner.is_coming_to(member)) {
                return self.refused(&flow, member);
            }
            if is_past(owner, member, packet) {
                return;
            }
        }
        let door = self.door_at(flow.at.into()).filter(|_| by == By::Caller && wire::dials(packet));
        // Under the lock of the programs, so that no gate opens between the look and the keeping.
        let mut programs = self.programs();
        let home = door.and_then(|door| programs.newcomers(door, flow.port()));
        if home == Some(WAIT) || programs.owner(&flow).is_some_and(|owner| owner.is_gated()) {
            self.held().keep(flow, by, packet);
            return;
        }
        if let Some(home) = home.filter(|home| *home != ANYBODY)
            && let Err(error) = programs.welcome(&flow, home)
        {
            // They dial again, and the programs know where to then.
            return println!("a newcomer who waited is not let in: {error:#}");
        }
        drop(programs);
        self.say(&flow, by, packet);
    }

    /// Plays what was held of these connections, now that their gate is open again.
    pub fn play(&self, flows: &[Flow]) {
        for flow in flows.iter().filter(|_| !cfg!(feature = "without-open")) {
            let packets = self.held().take(flow);
            packets.iter().for_each(|(by, packet)| self.say(flow, *by, packet));
        }
    }

    /// A caller's packet to whoever owns the connection, or the owner's to the caller. What anybody else said, as a
    /// daughter who was not to be, is nobody's word. One that gets lost is said again by whoever said it.
    pub fn say(&self, flow: &Flow, by: By, packet: &[u8]) {
        // The first machine has whatever nobody was given.
        let door = self.door_at(flow.at.into());
        let programs = self.programs();
        let owner = programs.owner(flow).map(|owner| owner.member).or(door);
        let to = owner.and_then(|tap| Some((tap, programs.member(tap)?.hardware, mtu_of(tap)?)));
        let Some((tap, hardware, mtu)) = to else { return println!("a packet that was held is lost: nobody has it") };
        let said: Result<()> = match by {
            By::Caller => cut(packet, hardware, mtu).iter().try_for_each(|it| Ok(self.wire.say(tap, hardware, it)?)),
            By::Machine(by) if by == tap => {
                let Some(gateway) = packet.first_chunk() else { return };
                cut(packet, *gateway, mtu).iter().try_for_each(|frame| programs.utter(tap, frame))
            }
            By::Machine(_) => Ok(()),
        };
        if let Err(error) = said {
            println!("a packet that was held is lost: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::tests::{FLOW, packet};

    #[test]
    fn what_is_said_again_is_kept_once_and_the_order_stays() {
        let mut held = Held::default();
        for (sequence, acknowledged, text) in [(100, 7, "one"), (103, 7, "two"), (100, 8, "one"), (106, 8, "")] {
            held.keep(FLOW, By::Caller, &packet(sequence, acknowledged, text.as_bytes()));
        }
        held.keep(FLOW, By::Machine(7), &packet(100, 7, b"one"));
        held.keep(Flow { caller_port: [1, 1], ..FLOW }, By::Caller, &packet(1, 1, b"another's"));
        let his = [packet(100, 8, b"one"), packet(103, 7, b"two"), packet(106, 8, b"")].map(|it| (By::Caller, it));
        let hers = (By::Machine(7), packet(100, 7, b"one"));
        assert_eq!(held.take(&FLOW), [his.as_slice(), &[hers]].concat());
        assert_eq!(held.bytes, packet(1, 1, b"another's").len() + BESIDE);
        assert!(held.take(&FLOW).is_empty());
    }

    #[test]
    fn a_refusal_from_before_the_answer_is_not_passed_on() {
        let (mut refuses, mut breaks_off) = (packet(100, 0, b""), packet(100, 7, b""));
        (refuses[47], breaks_off[47]) = (4, 4 | 16);
        let she = |owner| is_past(owner, 7, &refuses);
        assert!(she(Some(Owner::live(7))));
        assert!(!she(Some(Owner::live(8))), "another has the connection");
        assert!(!she(Some(Owner::gated(7))) && !she(None));
        assert!(!is_past(Some(Owner::live(7)), 7, &breaks_off), "she had it");
        assert!(!is_past(Some(Owner::live(7)), 7, &packet(100, 7, b"words")));
    }

    #[test]
    fn many_small_packets_take_no_time() {
        let (mut held, began) = (Held::default(), std::time::Instant::now());
        for at in 0..40_000 {
            held.keep(FLOW, By::Caller, &packet(at, 7, b"x"));
        }
        let took = began.elapsed();
        assert!(took.as_secs_f64() < 1.0, "{took:?}");
        assert_eq!(held.take(&FLOW).len(), 40_000);
    }

    #[test]
    fn a_report_that_says_more_than_it_holds_is_none() {
        let mut report = vec![0; HEAD + 4];
        report[HEAD - 8..HEAD - 4].copy_from_slice(&5_u32.to_ne_bytes());
        assert!(read(&report).is_none());
        report[HEAD - 8..HEAD - 4].copy_from_slice(&3_u32.to_ne_bytes());
        assert_eq!(
            read(&report).map(|(_, by, it)| (by, it.len())),
            Some((By::Caller, 3)),
            "what is behind it is filling"
        );
        assert!(read(&report[..HEAD - 1]).is_none());
    }
}
