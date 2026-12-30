// SPDX-License-Identifier: Apache-2.0
//! Keeps what the callers and the daughter send while the gate is shut, and delivers it when the gate opens. Without
//! this each sender waits for its own retransmission timer, which has doubled a few times by then.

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

/// Limit for all packets kept, in bytes. What does not fit is lost, and its sender retransmits it.
const MOST: usize = 64 << 20;
/// What the programs put before each packet: the connection, the length of the packet, and its sender.
const HEAD: usize = size_of::<Flow>() + 8;

/// A caller, or the machine behind this tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum By {
    Caller,
    Machine(u32),
}

/// The packets of one connection in the order they came. `places` finds the one that a retransmission replaces.
#[derive(Default)]
struct Said {
    packets: Vec<(By, Vec<u8>)>,
    places: HashMap<(By, Place), usize>,
}

/// All packets kept, by connection.
#[derive(Default)]
pub struct Held {
    said: HashMap<Flow, Said>,
    bytes: usize,
}

impl Held {
    /// Keeps a packet. A retransmission replaces the earlier packet, because it acknowledges as much or more.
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

    /// The connections to these ports of `address` that have packets here.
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

/// The connection, the sender and the packet in one report of the programs.
fn read(report: &[u8]) -> Option<(Flow, By, &[u8])> {
    let (head, rest) = report.split_at_checked(HEAD)?;
    // SAFETY: a Flow is plain bytes, and the head is longer than one.
    let flow = unsafe { head.as_ptr().cast::<Flow>().read_unaligned() };
    let number = |at: usize| head[at..at + 4].try_into().map(u32::from_ne_bytes).ok();
    let (length, by) = (number(HEAD - 8)?, number(HEAD - 4)?);
    let by = if by == 0 { By::Caller } else { By::Machine(by) };
    Some((flow, by, rest.get(..length as usize)?))
}

/// Whether this is a refusal from before the member had the connection, which it has by now. The caller must not
/// receive it. If the member has lost it since, it refuses the next packet too.
fn is_past(owner: Option<Owner>, member: u32, packet: &[u8]) -> bool {
    wire::refuses(packet) && owner.is_some_and(|owner| owner.is_live() && owner.member == member)
}

/// Reads the packets the programs hold, in an endless loop.
pub async fn listen(reports: RingBuf<MapData>, daemon: Arc<Daemon>) -> Result<()> {
    // SAFETY: the ring buffer owns its descriptor, which stays open and the same for as long as the ring buffer lives.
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
    /// Keeps a packet while its gate is shut, or a newcomer's while its group is moving. If that has ended since the
    /// program saw the packet, it is delivered now.
    fn hold(self: &Arc<Self>, flow: Flow, by: By, packet: &[u8]) {
        // All packets we pass on get new checksums, and then the damage no longer shows.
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
        // Under the lock of the programs, so that no gate opens between this check and keeping the packet.
        let mut programs = self.programs();
        let home = door.and_then(|door| programs.newcomers(door, flow.port()));
        if home == Some(WAIT) || programs.owner(&flow).is_some_and(|owner| owner.is_gated()) {
            self.held().keep(flow, by, packet);
            return;
        }
        if let Some(home) = home.filter(|home| *home != ANYBODY)
            && let Err(error) = programs.welcome(&flow, home)
        {
            // The caller sends its SYN again, and the programs know the member by then.
            return println!("a newcomer who waited is not let in: {error:#}");
        }
        drop(programs);
        self.say(&flow, by, packet);
    }

    /// Delivers what was kept of these connections, now that their gate is open again.
    pub fn play(&self, flows: &[Flow]) {
        for flow in flows.iter().filter(|_| !cfg!(feature = "without-open")) {
            let packets = self.held().take(flow);
            packets.iter().for_each(|(by, packet)| self.say(flow, *by, packet));
        }
    }

    /// Sends a caller's packet to the owner of the connection, or the owner's to the caller. Those of any other machine
    /// are dropped, such as a daughter whose division was called off. A packet that gets lost is retransmitted by its
    /// sender.
    pub fn say(&self, flow: &Flow, by: By, packet: &[u8]) {
        // A connection without an entry belongs to the first machine.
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
