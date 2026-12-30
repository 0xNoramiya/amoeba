// SPDX-License-Identifier: Apache-2.0
//! Groups that share one port. A newcomer names its group in its first data, and by then a member must have answered
//! its SYN. SYN cookies allow that: a kernel that answers with one keeps no state about the caller, and all members
//! have the same secret. So every member receives a newcomer's SYN, one member's answer reaches the caller, and the
//! member that has the group takes over from the first data packet on. No sequence number is ever changed.
//!
//! A cookie contains the minute it was made in, by its maker's clock. A kernel accepts one of its own minute or of the
//! one before, but not of a later one. A daughter's clock is behind, so the member furthest behind has to answer.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context, Error, Result, ensure};
use newborn::sockets::{Clock, Seen};
use regex_automata::dfa::{Automaton, StartKind, dense};
use regex_automata::nfa::thompson::pikevm::PikeVM;
use regex_automata::util::syntax;
use regex_automata::{Anchored, Input, PatternID};
use serde::{Deserialize, Serialize};

use crate::daemon::Daemon;
use crate::family::Family;
use crate::held::By;
use crate::programs::{ASKS, Flow, Owner, Programs, WAIT, mtu_of};
use crate::wire::{self, cut};

/// How many bytes a caller may send before its group is clear. No member acknowledges them until then, and a caller
/// sends about 14 KB unacknowledged.
const MOST_WORDS: usize = 8 << 10;
/// How long a caller may take for that. A cookie is valid for at least one minute.
const PATIENCE: Duration = Duration::from_secs(30);
/// Limit for all packets kept of callers that no member has yet, in bytes.
const MOST_KEPT: usize = 16 << 20;
/// Limits for one such caller: this many packets, and this many bytes.
const MOST_PACKETS: usize = 64;
const MOST_OF_ONE: usize = 128 << 10;
/// About how much memory a packet takes beside its own bytes.
pub const BESIDE: usize = 128;
/// How often a member is sent a caller's first data again before we accept that it refuses the caller, and has not only
/// missed a packet. If its clock may be behind that of the member that answered the SYN, that much time has to pass as
/// well.
const BELIEVED_AFTER: u32 = 3;
/// How often data that the caller will not retransmit is sent again after the member has answered the first frame of
/// it.
const TO_BE_SURE: u32 = 2;
/// Size limit for the table of a pattern, in bytes.
const LARGEST: usize = 4 << 20;
/// How long we wait, when the first machine leaves Amoeba, until it has the data that we have acknowledged to callers.
const HANDING_OVER: Duration = Duration::from_secs(5);
/// Allowance for the clocks of two members being read one after the other.
const MARGIN: Duration = Duration::from_millis(10);
/// How much less exact the measurement of a clock gets from one round to the next, in microseconds: clocks drift.
const DRIFT: i64 = 50;

/// How newcomers ask for a group: a regular expression that matches from the first byte on, with the group's name in
/// its one pair of parentheses.
#[derive(Clone)]
pub struct Pattern(Arc<Compiled>);

struct Compiled {
    text: String,
    dfa: dense::DFA<Vec<u32>>,
    names: PikeVM,
}

/// What a caller asks for, judging by its data so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    /// More data can still change it.
    Unclear,
    Group(u64),
    /// Nothing that matches the pattern.
    None,
    /// Still unclear after `MOST_WORDS` bytes.
    TooLong,
}

/// The number of a group: FNV-1a of its name. It is stored in the kernel, so another build of the daemon has to compute
/// the same one. 0 is no group.
fn number_of(name: &[u8]) -> u64 {
    let hash = name
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3));
    hash.max(1)
}

impl Pattern {
    fn read(&self, said: &[u8], ended: bool) -> Wants {
        let Compiled { dfa, names, .. } = &*self.0;
        let (all, ended) = (said.len() < MOST_WORDS, ended && said.len() <= MOST_WORDS);
        let said = &said[..said.len().min(MOST_WORDS)];
        let input = Input::new(said).anchored(Anchored::Yes);
        // Dead: no further data can change the result. The DFA reports a match one byte late, so a state that every
        // byte leads to a dead one is as good.
        let clear = || {
            let Ok(first) = dfa.start_state_forward(&input) else { return true };
            let state = said.iter().fold(first, |state, byte| dfa.next_state(state, *byte));
            let is_dead = |state| dfa.is_dead_state(state) || dfa.is_quit_state(state);
            is_dead(state) || (0..=u8::MAX).all(|byte| is_dead(dfa.next_state(state, byte)))
        };
        if !ended && !clear() {
            return if all { Wants::Unclear } else { Wants::TooLong };
        }
        let mut found = names.create_captures();
        names.captures(&mut names.create_cache(), input, &mut found);
        found.get_group(1).map_or(Wants::None, |name| Wants::Group(number_of(&said[name.range()])))
    }
}

impl FromStr for Pattern {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        // Callers send bytes, not text.
        let syntax = syntax::Config::new().unicode(false).utf8(false);
        let nfa = regex_automata::nfa::thompson::Config::new().utf8(false);
        let names = PikeVM::builder().syntax(syntax).thompson(nfa.clone()).build(text)?;
        ensure!(
            names.get_nfa().group_info().group_len(PatternID::ZERO) == 2,
            "it needs one pair of (), around the name"
        );
        let config = dense::Config::new()
            .start_kind(StartKind::Anchored)
            .dfa_size_limit(Some(LARGEST))
            .determinize_size_limit(Some(2 * LARGEST));
        let dfa = dense::Builder::new().configure(config).syntax(syntax).thompson(nfa).build(text)?;
        Ok(Self(Arc::new(Compiled { text: text.to_owned(), dfa, names })))
    }
}

impl fmt::Debug for Pattern {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.text.fmt(to)
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.0.text == other.0.text
    }
}
impl Eq for Pattern {}

impl Serialize for Pattern {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&self.0.text)
    }
}

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        String::deserialize(from)?.parse().map_err(serde::de::Error::custom)
    }
}

/// The ports of a family whose newcomers ask for a group, and the pattern that finds it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Asks {
    pub ports: BTreeSet<u16>,
    pub by: Pattern,
    /// The names of groups that always stay with the first machine.
    #[serde(default)]
    pub pinned: BTreeSet<String>,
}

impl Asks {
    /// Whether this group stays with the first machine.
    pub fn pins(&self, group: u64) -> bool {
        self.pinned.iter().any(|name| number_of(name.as_bytes()) == group)
    }

    /// The number of the group that this data asks for.
    #[cfg(test)]
    pub fn number(&self, said: &str) -> u64 {
        if let Wants::Group(group) = self.by.read(said.as_bytes(), true) { group } else { 0 }
    }
}

/// A caller that has begun to send data.
struct Caller {
    since: Instant,
    /// The door of the family it calls.
    door: u32,
    /// The number of its first byte, and whether we know it. After a flood of callers it may be the first byte we saw.
    begins: u32,
    known: bool,
    packets: Vec<Vec<u8>>,
    /// The group, or 0 for none, once it is clear.
    wants: Option<u64>,
    /// The packets were passed on. They are kept until the member has answered, because a daughter that is captured at
    /// this moment may not have received them.
    passed_on: bool,
    /// How many bytes it had sent without a gap when we last checked.
    heard: usize,
    /// We have acknowledged them, so the caller does not retransmit. We have to, until the member has them.
    told: bool,
    /// How many frames its data took when it was last passed on, and how often that was after the member had answered.
    frames: u32,
    repeated: u32,
    /// How often the member has refused it, and since when.
    refused: u32,
    doubted: Option<Instant>,
    /// By how much the member's clock may be behind that of the member that answered the SYN.
    early: Duration,
    /// When it is passed on, if that is too early by the member's clock now.
    due: Option<Instant>,
}

/// What a member's refusal means.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// The member may have missed the beginning, or it is too early by its clock. It is sent the data again after this
    /// time.
    Again(Duration),
    /// It has refused another frame of the same data already.
    Known,
    Meant,
}

impl Caller {
    fn bytes(&self) -> usize {
        self.packets.iter().map(|packet| packet.len() + BESIDE).sum()
    }

    /// Makes one packet of all data that has no gap in it.
    fn put_together(&mut self) {
        let Some(whole) = self.whole() else { return };
        let said = wire::words(&whole).map_or(0, |(_, words, _)| words.len());
        let behind =
            |packet: &Vec<u8>| wire::words(packet).is_some_and(|(at, ..)| at.wrapping_sub(self.begins) as usize > said);
        self.packets.retain(behind);
        self.packets.insert(0, whole);
    }

    /// A member refuses each frame separately: if the first is lost, it refuses all the others. And while the minute
    /// may have turned for the member that answered the SYN but not for this one, it refuses what it will accept later.
    fn is_refused(&mut self, now: Instant) -> Refusal {
        let (before, frames) = (self.refused, self.frames.max(1));
        let doubted = now.duration_since(*self.doubted.get_or_insert(now));
        self.refused += 1;
        match before / frames {
            tries if tries >= BELIEVED_AFTER && doubted >= self.early => Refusal::Meant,
            _ if !before.is_multiple_of(frames) => Refusal::Known,
            tries if tries == 0 || self.early.is_zero() => Refusal::Again(Duration::ZERO),
            tries => Refusal::Again(MARGIN * (1 << (tries - 1).min(4))),
        }
    }

    /// Whether the data need not be kept any more, now that the member has answered. The answer shows that it has the
    /// first frame. The caller retransmits the rest, unless we have acknowledged it.
    fn is_heard(&self) -> bool {
        !self.told || self.frames <= 1 || self.repeated >= TO_BE_SURE
    }

    /// Whether the caller waits for an acknowledgement: it sends again what we have. Before the first one a caller may
    /// have only ten packets in flight, however small.
    fn waits_for_a_sign(&mut self, said: usize) -> bool {
        let again = said == std::mem::replace(&mut self.heard, said);
        again && self.known && said > 0
    }

    /// The packets for the member. The data goes as one, which in a single frame arrives whole or not at all: the end
    /// is refused without the beginning. `later` corrects the echoed time, so that the member measures the round trip
    /// by its own clock.
    fn packets(&self, later: Option<i64>) -> Vec<Vec<u8>> {
        let heard = self.whole().map_or_else(|| self.packets.clone(), |whole| vec![whole]);
        let later = later.map_or(NO_TIME, |later| later as u32);
        heard.into_iter().map(|packet| wire::told_later(packet, later)).collect()
    }

    /// The data without a gap, in one packet. `None` as long as the beginning is missing.
    fn whole(&self) -> Option<Vec<u8>> {
        let first = self.packets.iter().find(|packet| wire::words(packet).is_some_and(|(at, ..)| at == self.begins));
        let (said, ended) = self.words();
        first.and_then(|first| wire::saying(first, &said, ended))
    }

    /// The data up to the first gap, and whether the caller has ended there (FIN).
    fn words(&self) -> (Vec<u8>, bool) {
        let mut parts: Vec<_> = self.packets.iter().filter_map(|packet| wire::words(packet)).collect();
        parts.sort_by_key(|(sequence, ..)| sequence.wrapping_sub(self.begins));
        let (mut said, mut ended) = (Vec::new(), false);
        for (sequence, words, last) in parts {
            let at = sequence.wrapping_sub(self.begins) as usize;
            // A retransmission, perhaps with more data after it.
            let Some(known) = said.len().checked_sub(at) else { break };
            said.extend(words.get(known..).unwrap_or_default());
            ended |= last && known <= words.len();
        }
        (said, ended)
    }
}

/// Half the range of a TCP timestamp. A kernel measures no round trip by an echo that is this far from its clock.
const NO_TIME: u32 = 1 << 31;
const SAME: Clock = Clock { behind: 0, unsure: 0 };
/// How far apart, in microseconds, the clocks of members may be that take newcomers answered by the same member. A
/// kernel accepts a cookie of its own minute and of the one before. The 5 seconds missing to a full minute are for
/// callers that take their time.
const TOGETHER: i64 = 55_000_000;

/// By how many milliseconds the TCP timestamp that a caller echoes has to be raised for the member that gets the caller
/// now. A kernel takes the time since the echoed timestamp for the round trip, and waits three times that before it
/// retransmits. But the timestamp is from the clock of the member that `answered`, which may be seconds behind that of
/// the new member, and the caller may have been silent since it dialed, so long `ago`. The new member is to measure
/// only the real round trip, `way`, and at most 64 ms more: the last six bits hold the options of the caller's SYN. All
/// but the result in microseconds.
fn later(answered: Clock, hers: Clock, ago: i64, way: i64) -> i64 {
    let ahead = answered.behind - hers.behind - answered.unsure - hers.unsure;
    (ago - way + ahead).div_euclid(1_000) & !63
}

/// How long it may take until a member's clock is in the same minute as that of the member that `answered`. A kernel
/// does not accept a cookie of a minute that has not begun by its own clock. Zero when the member's clock is certainly
/// ahead.
fn early(answered: Clock, hers: Clock) -> Duration {
    let behind = hers.behind - answered.behind + hers.unsure + answered.unsure;
    u64::try_from(behind).ok().filter(|it| *it > 0).map_or(Duration::ZERO, |it| Duration::from_micros(it) + MARGIN)
}

/// Which measurement of a member's clock to use, the one `known` before or the one `seen` now: the more exact one. But
/// if the two contradict each other, the clock has stood still in between, and the new one holds. From virtax 0.1.25 on
/// that happens while a machine is paused, which is whenever the operator pauses it or a point of it is taken.
fn better(known: Clock, seen: Clock) -> Clock {
    let known = Clock { unsure: known.unsure + DRIFT, ..known };
    let has_jumped = seen.behind.abs_diff(known.behind) > (seen.unsure + known.unsure) as u64;
    if has_jumped || seen.unsure <= known.unsure { seen } else { known }
}

/// How long it takes until a member's clock has passed the moment when another member answered the caller, so long
/// `ago`. Until then its packets have older timestamps than the caller has received, and the caller's kernel drops
/// them. After that the cookie's minute has begun for it too.
fn too_early(answered: Clock, hers: Clock, ago: Duration) -> Duration {
    early(answered, hers).saturating_sub(ago)
}

/// The groups whose newcomers have to wait, while a member divides, or was woken and its clock is not measured yet.
enum Halt {
    /// All groups of the family: the first machine was woken.
    All,
    /// All groups of this member: it was woken, or it is not decided yet which go.
    Hers(u32),
    These(BTreeSet<u64>),
    /// None, and callers need not name one any more: the first machine has all groups, and keeps them.
    Over,
}

/// Newcomers on their way to the member that has their group.
#[derive(Default)]
pub struct Coming {
    callers: HashMap<Flow, Caller>,
    bytes: usize,
    /// Those whose group is not clear yet, the oldest first.
    unclear: BTreeSet<(Instant, Flow)>,
    /// Those of them that had to make room for others. They still have to be refused.
    given_up: Vec<(Flow, Caller)>,
    /// By door.
    halted: HashMap<u32, Halt>,
    /// The members that are paused. No newcomer is given to them.
    paused: BTreeSet<u32>,
    /// Callers that dial from a port that has an entry, by the member that owns the entry: it has to say whether that
    /// connection is over. A list exists while the member is being asked, and one answer is for all callers on it at
    /// that time.
    asked_about: HashMap<u32, BTreeMap<Flow, (Owner, Vec<u8>)>>,
}

impl Coming {
    /// The door of a family is another tap now. Until now no member could serve its callers, or refuse them, so their
    /// `PATIENCE` begins anew.
    pub fn moves(&mut self, door: u32, tap: u32) {
        let now = Instant::now();
        for (flow, caller) in self.callers.iter_mut().filter(|(_, it)| it.door == door) {
            if self.unclear.remove(&(caller.since, *flow)) {
                self.unclear.insert((now, *flow));
            }
            (caller.door, caller.since) = (tap, now);
        }
        if let Some(halt) = self.halted.remove(&door) {
            self.halted.insert(tap, halt);
        }
    }

    /// Keeps a packet. `begins` is the number of the first byte, from the caller's SYN or acknowledgement. Another
    /// connection from the same port has another one.
    fn keep(&mut self, door: u32, flow: Flow, packet: &[u8], begins: Option<u32>, now: Instant) -> Option<&mut Caller> {
        let (first, ..) = wire::words(packet)?;
        // Data from before the beginning belongs to an earlier connection, and came late.
        if begins.is_some_and(|begins| first.wrapping_sub(begins) >= 1 << 20) {
            return None;
        }
        if begins.is_some_and(|begins| self.callers.get(&flow).is_some_and(|caller| caller.begins != begins)) {
            self.forget(&flow);
        }
        let size = packet.len() + BESIDE;
        while self.bytes + size > MOST_KEPT {
            // The oldest is dropped, not the next one to come. Callers whose group is clear stay: they only wait for a
            // gate, and that opens soon.
            let (_, slowest) = *self.unclear.first()?;
            let caller = self.forget(&slowest)?;
            self.given_up.push((slowest, caller));
            if slowest == flow {
                return None;
            }
        }
        let known = begins.is_some();
        let begins = begins.unwrap_or(first);
        let packets = Vec::new();
        let fresh = || Caller {
            since: now,
            door,
            begins,
            known,
            packets,
            wants: None,
            passed_on: false,
            heard: 0,
            told: false,
            frames: 0,
            repeated: 0,
            refused: 0,
            doubted: None,
            early: Duration::ZERO,
            due: None,
        };
        let caller = self.callers.entry(flow).or_insert_with(fresh);
        if caller.wants.is_none() {
            self.unclear.insert((caller.since, flow));
        }
        if !caller.packets.iter().any(|kept| wire::place(kept) == wire::place(packet)) {
            let is_too_much = |it: &Caller| it.packets.len() >= MOST_PACKETS || it.bytes() + size > MOST_OF_ONE;
            if is_too_much(caller) {
                self.bytes -= caller.bytes();
                caller.put_together();
                self.bytes += caller.bytes();
            }
            // Still too much, so it has a gap. No kernel sends that much before the beginning is acknowledged.
            if is_too_much(caller) {
                return None;
            }
            self.bytes += size;
            caller.packets.push(packet.to_vec());
        }
        Some(caller)
    }

    fn forget(&mut self, flow: &Flow) -> Option<Caller> {
        let caller = self.callers.remove(flow)?;
        self.unclear.remove(&(caller.since, *flow));
        self.bytes -= caller.bytes();
        Some(caller)
    }

    /// Records the group of a caller.
    fn is_clear(&mut self, flow: &Flow, group: u64) {
        if let Some(caller) = self.callers.get_mut(flow) {
            caller.wants = Some(group);
            self.unclear.remove(&(caller.since, *flow));
        }
    }

    /// Whether this caller's first data is sent to a member again and again until it answers. The member may be too
    /// busy to accept the connection.
    pub fn insists(&self, flow: &Flow) -> bool {
        self.callers.get(flow).is_some_and(|caller| caller.passed_on)
    }

    /// Whether newcomers to a group that is with `home` have to wait.
    fn waits(&self, door: u32, group: u64, home: u32) -> bool {
        match self.halted.get(&door) {
            _ if self.paused.contains(&home) => true,
            Some(Halt::All) => true,
            Some(Halt::Hers(mother)) => home == *mother,
            Some(Halt::These(groups)) => groups.contains(&group),
            Some(Halt::Over) | None => false,
        }
    }

    pub fn is_paused(&self, tap: u32) -> bool {
        self.paused.contains(&tap)
    }

    pub fn pauses(&mut self, tap: u32) {
        // A paused member may have been removed or hibernated in the meantime.
        self.paused.retain(|tap| mtu_of(*tap).is_some());
        self.paused.insert(tap);
    }

    pub fn goes_on(&mut self, tap: u32) {
        self.paused.remove(&tap);
    }

    fn is_over(&self, door: u32) -> bool {
        matches!(self.halted.get(&door), Some(Halt::Over))
    }

    /// Gives up waiting for a group's name: callers that have sent something, but no name yet, count as naming none.
    fn enough(&mut self, door: u32) {
        let begun: Vec<Flow> = self.unclear.iter().map(|(_, flow)| *flow).collect();
        for flow in begun {
            if self.callers.get(&flow).is_some_and(|it| it.door == door && !it.words().0.is_empty()) {
                self.is_clear(&flow, 0);
            }
        }
    }

    /// Whether a caller is on its way to this group.
    pub fn wanted(&self, group: u64) -> bool {
        self.callers.values().any(|caller| caller.wants == Some(group))
    }
}

/// The members whose clocks are so far behind that no answer to a newcomer is valid for them and for the others: they
/// were hibernated, or from virtax 0.1.25 on paused. Such a member keeps its callers and gets no newcomers. Members
/// that do `not_answer` us do not count.
fn left_behind(family: &Family, clocks: &HashMap<u32, Clock>, not_answer: &BTreeSet<u32>) -> BTreeSet<u32> {
    let taps = family.members.iter().filter(|it| !it.isolated && !not_answer.contains(&it.tap)).map(|it| it.tap);
    let behind: Vec<(u32, i64)> = taps.filter_map(|tap| Some((tap, clocks.get(&tap)?.behind))).collect();
    let ahead = behind.iter().map(|(_, behind)| *behind).min().unwrap_or_default();
    behind.into_iter().filter(|(_, behind)| behind - ahead > TOGETHER).map(|(tap, _)| tap).collect()
}

/// The members that receive the SYNs of newcomers, the one that answers first: the one furthest behind, except those
/// left behind and those that do `not_answer` us. The member that answers now stays first while it is not certain that
/// another is further behind.
fn in_order(family: &Family, clocks: &HashMap<u32, Clock>, not_answer: &BTreeSet<u32>, now: Option<u32>) -> Vec<u32> {
    let clock = |tap: &u32| clocks.get(tap).copied().unwrap_or(Clock { behind: i64::MIN / 2, unsure: 0 });
    let left = left_behind(family, clocks, not_answer);
    let mut taps: Vec<u32> = family.members.iter().filter(|it| !it.isolated).map(|it| it.tap).collect();
    taps.sort_by_key(|tap| (not_answer.contains(tap), left.contains(tap), Reverse(clock(tap).behind), *tap));
    let stays = |tap: &u32| Some(*tap) == now && !not_answer.contains(tap) && !left.contains(tap);
    if let Some(at) = taps.iter().position(stays) {
        let (first, she) = (clock(&taps[0]), clock(&taps[at]));
        if first.behind - she.behind <= first.unsure + she.unsure {
            taps[..=at].rotate_right(1);
        }
    }
    taps
}

/// The taps of the members that did not answer us.
pub fn silent(seen: &BTreeMap<u32, Result<Seen>>) -> BTreeSet<u32> {
    seen.iter().filter(|(_, seen)| seen.is_err()).map(|(tap, _)| *tap).collect()
}

impl Daemon {
    /// The door of the family whose newcomers ask for a group at this port, and the pattern that finds it.
    pub fn asked_at(&self, flow: &Flow) -> Option<(u32, Pattern)> {
        let there = |family: &Family| {
            let asks = family.asks.as_ref().filter(|asks| asks.ports.contains(&flow.port()))?;
            Some((family.door(), asks.by.clone()))
        };
        self.family_at(flow.at.into(), there).flatten()
    }

    /// Takes a caller's packet at a port with `ASKS`.
    pub fn hear_out(self: &Arc<Self>, door: u32, by: &Pattern, flow: Flow, packet: &[u8]) {
        let mut programs = self.programs();
        let owner = programs.owner(&flow);
        if programs.newcomers(door, flow.port()) == Some(WAIT) {
            return self.held().keep(flow, By::Caller, packet);
        }
        if wire::dials(packet) {
            return match owner {
                None => self.to_everybody(&mut programs, door, &flow, packet),
                // The caller sends its SYN again after a second.
                Some(owner) if owner.is_gated() => {}
                // A repeated SYN of a caller that is connected by now.
                Some(_) if programs.begins(&flow).is_some_and(|begins| wire::opens(packet, begins)) => {}
                Some(owner) => self.redials(flow, owner, packet.to_vec()),
            };
        }
        let (mut coming, now) = (self.coming(), Instant::now());
        self.make_way(&programs, &mut coming);
        let is_over = coming.is_over(door);
        let Some(caller) = (match owner {
            Some(owner) if owner.is_gated() => return self.held().keep(flow, By::Caller, packet),
            // The member has the caller's first data, or will have it before this packet.
            Some(owner) => {
                if coming.callers.contains_key(&flow) {
                    let caller = coming.keep(door, flow, packet, programs.begins(&flow), now);
                    // The member has not answered. If the first data was lost at its tap, it would refuse this packet.
                    if let Some(caller) = caller.filter(|caller| caller.passed_on && !owner.is_live()) {
                        return self.pass_on(&programs, &flow, caller, owner.member);
                    }
                }
                drop((coming, programs));
                return self.say(&flow, By::Caller, packet);
            }
            None => coming.keep(door, flow, packet, programs.begins(&flow), now),
        }) else {
            return;
        };
        if caller.wants.is_none() {
            let (said, ended) = caller.words();
            let group = match by.read(&said, ended) {
                Wants::Unclear if is_over && !said.is_empty() => 0,
                Wants::Unclear => {
                    if caller.waits_for_a_sign(said.len()) {
                        self.tell(&programs, caller, said.len());
                    }
                    return;
                }
                Wants::TooLong => return self.refuse(&programs, &mut coming, &flow),
                Wants::None if said.is_empty() => return self.refuse(&programs, &mut coming, &flow),
                Wants::None => 0,
                Wants::Group(group) => group,
            };
            coming.is_clear(&flow, group);
        }
        self.let_in(&mut programs, &mut coming, door, &flow);
    }

    /// Passes a caller's data on to the member that has its group. A caller that names none belongs to the first
    /// machine.
    fn let_in(self: &Arc<Self>, programs: &mut Programs, coming: &mut Coming, door: u32, flow: &Flow) -> bool {
        let Some((caller, group)) = coming.callers.get(flow).and_then(|it| Some((it, it.wants?))) else { return false };
        if caller.passed_on {
            return false;
        }
        let known = if group == 0 { Some(door) } else { programs.home_of(door, group) };
        let home = known.unwrap_or_else(|| programs.emptiest(door));
        if coming.waits(door, group, home) {
            return false;
        }
        if let Some((answered, hers)) = self.clocks_between(programs, flow, home) {
            // The SYN was answered before the caller's acknowledgement came. If that time is unknown, it was before its
            // first data.
            let ago = programs.dialed_ago(flow).map(|(ago, way)| Duration::from_micros((ago - way).max(0) as u64));
            let (now, wait) =
                (Instant::now(), too_early(answered, hers, ago.unwrap_or_else(|| caller.since.elapsed())));
            // The member's clock is too far behind for this caller to wait for it.
            if wait > PATIENCE {
                self.turned_away.fetch_add(1, Ordering::Relaxed);
                self.refuse(programs, coming, flow);
                return false;
            }
            if !wait.is_zero() {
                let caller = coming.callers.get_mut(flow).expect("still there");
                if caller.due.is_none_or(|due| due <= now) {
                    caller.due = Some(now + wait);
                    self.let_in_after(wait, door, *flow);
                }
                return false;
            }
        }
        let (home, group) = match known {
            Some(home) => (home, group),
            None => match programs.give_group(door, group, home) {
                Ok(()) => (home, group),
                // Too many groups. At a member that is not on record for it, the group would be split as soon as there
                // is room again.
                Err(_) => {
                    self.turn_away(programs, coming, flow);
                    return false;
                }
            },
        };
        if programs.member(home).is_none() || mtu_of(home).is_none() {
            return false;
        }
        match programs.let_in(flow, home, group) {
            Ok(true) => {}
            // The table is full.
            Ok(false) => {
                self.turn_away(programs, coming, flow);
                return false;
            }
            Err(error) => {
                println!("a newcomer is not let in: {error:#}");
                return false;
            }
        }
        let caller = coming.callers.get_mut(flow).expect("still there");
        caller.passed_on = true;
        // Nothing may come between the entry and this data: a packet that overtakes it finds no connection.
        self.pass_on(programs, flow, caller, home);
        true
    }

    fn let_in_after(self: &Arc<Self>, wait: Duration, door: u32, flow: Flow) {
        let daemon = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let let_in = {
                let (mut programs, mut coming) = (daemon.programs(), daemon.coming());
                daemon.let_in(&mut programs, &mut coming, door, &flow)
            };
            if let_in {
                daemon.play(&[flow]);
            }
        });
    }

    /// The clock of the member that answered this caller's SYN, and that of the member that gets the caller now. `None`
    /// if one of them is not known.
    fn clocks_between(&self, programs: &Programs, flow: &Flow, to: u32) -> Option<(Clock, Clock)> {
        let door = programs.member(to)?.door;
        let ago = programs.dialed_ago(flow).map(|(ago, _)| Duration::from_micros(ago.unsigned_abs()));
        let tended = self.tended();
        let family = tended.values().find(|it| it.clocks.contains_key(&to));
        let answered = family
            .and_then(|it| it.answered_before(ago, Instant::now()))
            .or_else(|| programs.hearing(door).first().copied())
            .unwrap_or(door);
        // It is the same clock, so nothing is uncertain.
        if answered == to {
            return Some((SAME, SAME));
        }
        let clocks = &family?.clocks;
        clocks.get(&answered).copied().zip(clocks.get(&to).copied())
    }

    /// There is no room for this caller now. It sends its data again, unless we have acknowledged it.
    fn turn_away(&self, programs: &Programs, coming: &mut Coming, flow: &Flow) {
        self.turned_away.fetch_add(1, Ordering::Relaxed);
        if coming.callers.get(flow).is_some_and(|caller| caller.told) {
            self.refuse(programs, coming, flow);
        } else {
            coming.forget(flow);
        }
    }

    /// Refuses the callers that had to make room for others.
    fn make_way(&self, programs: &Programs, coming: &mut Coming) {
        for (flow, caller) in coming.given_up.drain(..) {
            self.turned_away.fetch_add(1, Ordering::Relaxed);
            self.hang_up(programs, &flow, &caller);
        }
    }

    fn pass_on(&self, programs: &Programs, flow: &Flow, caller: &mut Caller, to: u32) {
        let Some((she, mtu)) = programs.member(to).zip(mtu_of(to)) else { return };
        let clocks = self.clocks_between(programs, flow, to);
        caller.early = caller.early.max(clocks.map_or(Duration::ZERO, |(answered, hers)| early(answered, hers)));
        let later =
            clocks.zip(programs.dialed_ago(flow)).map(|((answered, hers), (ago, way))| later(answered, hers, ago, way));
        let frames: Vec<_> = caller.packets(later).iter().flat_map(|packet| cut(packet, she.hardware, mtu)).collect();
        caller.frames = frames.len() as u32;
        for frame in frames {
            if let Err(error) = self.wire.say(to, she.hardware, &frame) {
                println!("a newcomer's words are lost: {error}");
            }
        }
    }

    /// A member refuses a caller whose first data we have passed on. If the data is long, its beginning may have been
    /// lost on the way, or the minute in the caller's cookie has not begun by the member's clock. So the member is sent
    /// the data again a few times, and only then is the caller refused.
    pub fn refused(self: &Arc<Self>, flow: &Flow, member: u32) {
        let (mut programs, mut coming) = (self.programs(), self.coming());
        if !programs.owner(flow).is_some_and(|owner| owner.is_coming_to(member)) {
            return;
        }
        if let Some(caller) = coming.callers.get_mut(flow) {
            match caller.is_refused(Instant::now()) {
                Refusal::Again(Duration::ZERO) => return self.pass_on(&programs, flow, caller, member),
                Refusal::Again(after) => {
                    let (daemon, flow, since) = (self.clone(), *flow, caller.since);
                    tokio::spawn(async move {
                        tokio::time::sleep(after).await;
                        daemon.say_again(&flow, member, since);
                    });
                    return;
                }
                Refusal::Known => return,
                Refusal::Meant => {}
            }
        }
        // A caller whose data we do not have sends it again.
        match programs.forget(flow) {
            Ok(()) => self.refuse(&programs, &mut coming, flow),
            Err(error) => println!("a caller waits for a member who does not want them: {error:#}"),
        }
    }

    /// Passes the data on again, unless the member has answered, or the connection has another owner or is a new one.
    fn say_again(&self, flow: &Flow, member: u32, since: Instant) {
        let (programs, mut coming) = (self.programs(), self.coming());
        let caller = coming.callers.get_mut(flow).filter(|caller| caller.passed_on && caller.since == since);
        if let Some(caller) = caller
            && programs.owner(flow).is_some_and(|owner| owner.is_coming_to(member))
        {
            self.pass_on(&programs, flow, caller, member);
        }
    }

    /// Acknowledges this much of a caller's data, in the first machine's name, because no member has the connection
    /// yet.
    fn tell(&self, programs: &Programs, caller: &mut Caller, said: usize) {
        let door = caller.door;
        let first = programs.member(door).zip(caller.packets.last());
        let heard = caller.begins.wrapping_add(said as u32);
        let Some(frame) = first.and_then(|(first, last)| wire::heard(last, first.hardware, heard)) else { return };
        match programs.utter(door, &frame) {
            Ok(()) => caller.told = true,
            Err(error) => println!("a caller does not hear that we have heard them: {error:#}"),
        }
    }

    /// Passes on the callers that had to wait and need not any more.
    pub fn let_all_in(self: &Arc<Self>, family: &Family) {
        let here = family.address.octets();
        let let_in: Vec<Flow> = {
            let (mut programs, mut coming) = (self.programs(), self.coming());
            let waiting =
                coming.callers.iter().filter(|(flow, it)| flow.at == here && !it.passed_on && it.wants.is_some());
            let waiting: Vec<Flow> = waiting.map(|(flow, _)| *flow).collect();
            waiting.into_iter().filter(|flow| self.let_in(&mut programs, &mut coming, family.door(), flow)).collect()
        };
        // Some of them were behind a gate too.
        self.play(&let_in);
    }

    fn to_everybody(&self, programs: &mut Programs, door: u32, flow: &Flow, packet: &[u8]) {
        if let Err(error) = programs.dialed(flow, packet) {
            println!("where a caller begins is not known: {error:#}");
        }
        for tap in programs.hearing(door) {
            let Some(member) = programs.member(tap) else { continue };
            for frame in cut(packet, member.hardware, mtu_of(tap).unwrap_or(1500)) {
                let _ = self.wire.say(tap, member.hardware, &frame);
            }
        }
    }

    /// A caller dials from a port that has an entry. Either that connection is over, and the caller is a newcomer like
    /// any other, or its owner still has it, and its kernel answers the SYN. If the owner does not answer us, we
    /// believe the caller: a SYN with a new number shows that its kernel knows of no connection from that port.
    fn redials(self: &Arc<Self>, flow: Flow, owner: Owner, packet: Vec<u8>) {
        let member = owner.member;
        match self.coming().asked_about.entry(member) {
            Entry::Occupied(mut asked) => return drop(asked.get_mut().insert(flow, (owner, packet))),
            Entry::Vacant(nobody) => drop(nobody.insert([(flow, (owner, packet))].into())),
        }
        let daemon = self.clone();
        tokio::spawn(async move {
            loop {
                // A caller that dials while the member is asked may have hung up after it looked, and is for the next
                // question.
                let dialed = {
                    let mut coming = daemon.coming();
                    let dialed = coming.asked_about.get_mut(&member).map(std::mem::take).unwrap_or_default();
                    if dialed.is_empty() {
                        coming.asked_about.remove(&member);
                        return;
                    }
                    dialed
                };
                let machine = daemon
                    .families()
                    .iter()
                    .find_map(|family| family.members.iter().find(|it| it.tap == member).map(|it| it.machine.clone()));
                // The callers send their SYNs again after a second.
                let Some(machine) = machine else { continue };
                let is_silent = daemon.tended().values().any(|family| family.silent.contains(&member));
                let seen = if is_silent { None } else { daemon.cluster.seen(&machine).await.ok() };
                let has: HashSet<Flow> =
                    seen.iter().flat_map(|seen| seen.live.iter().chain(&seen.passing)).map(|it| (*it).into()).collect();
                for (flow, (owner, packet)) in dialed {
                    daemon.dialed_again(&flow, owner, &packet, !has.contains(&flow));
                }
            }
        });
    }

    fn dialed_again(&self, flow: &Flow, asked: Owner, packet: &[u8], is_over: bool) {
        let Some(door) = self.door_at(flow.at.into()) else { return };
        let mut programs = self.programs();
        if asked.is_gated() || programs.owner(flow) != Some(asked) {
            return;
        }
        if !is_over {
            drop(programs);
            return self.say(flow, By::Caller, packet);
        }
        self.coming().forget(flow);
        match programs.forget(flow) {
            Ok(()) => self.to_everybody(&mut programs, door, flow, packet),
            Err(error) => println!("the entry of a closed connection stays: {error:#}"),
        }
    }

    /// Refuses a caller that no member has.
    fn refuse(&self, programs: &Programs, coming: &mut Coming, flow: &Flow) {
        if let Some(caller) = coming.forget(flow) {
            self.hang_up(programs, flow, &caller);
        }
    }

    /// Sends the RST that the member that answered would send.
    fn hang_up(&self, programs: &Programs, flow: &Flow, caller: &Caller) {
        // The family may be gone, and a machine of another family may be behind this tap.
        let answered = programs.hearing(caller.door).first().and_then(|tap| Some((*tap, programs.member(*tap)?)));
        if let (Some((tap, she)), Some(last)) =
            (answered.filter(|(_, she)| she.family == flow.at), caller.packets.last())
            && let Some(frame) = wire::refusal(last, she.hardware)
            && let Err(error) = programs.utter(tap, &frame)
        {
            println!("a caller waits for an answer that does not come: {error:#}");
        }
    }

    /// Forgets the data of callers that are connected, and refuses those that have taken too long.
    pub fn tidy_up(&self) {
        let (mut programs, mut coming, now) = (self.programs(), self.coming(), Instant::now());
        self.make_way(&programs, &mut coming);
        // While the first machine hibernates there is no door, and a refusal would not reach the caller.
        let old = |caller: &Caller| now.duration_since(caller.since) > PATIENCE && mtu_of(caller.door).is_some();
        let passed_on: Vec<Flow> =
            coming.callers.iter().filter(|(_, it)| it.passed_on).map(|(flow, _)| *flow).collect();
        for flow in passed_on {
            let Some(caller) = coming.callers.get_mut(&flow) else { continue };
            let owner = programs.owner(&flow);
            match owner {
                Some(owner) if owner.is_gated() => {}
                // The caller does not retransmit.
                Some(owner) if caller.told && !old(caller) && !(owner.is_live() && caller.is_heard()) => {
                    caller.repeated += u32::from(owner.is_live());
                    self.pass_on(&programs, &flow, caller, owner.member);
                }
                // The member has not accepted the caller in all this time, and we have acknowledged the data.
                Some(owner) if caller.told && !owner.is_live() => match programs.forget(&flow) {
                    Ok(()) => self.refuse(&programs, &mut coming, &flow),
                    Err(error) => println!("a caller waits for a member who does not take them: {error:#}"),
                },
                // The member is gone.
                None if caller.told => self.refuse(&programs, &mut coming, &flow),
                Some(owner) if !owner.is_live() && !old(caller) => {}
                _ => drop(coming.forget(&flow)),
            }
        }
        let silent: Vec<Flow> =
            coming.callers.iter().filter(|(_, it)| !it.passed_on && old(it)).map(|(flow, _)| *flow).collect();
        for flow in silent {
            self.refuse(&programs, &mut coming, &flow);
        }
    }

    /// From now on newcomers to the groups of this member wait.
    pub fn halt_hers(&self, family: &Family, mother: u32) {
        if family.asks.is_some() {
            self.coming().halted.insert(family.door(), Halt::Hers(mother));
        }
    }

    /// A member was woken, and its clock is not known yet. A caller whose cookie it does not accept would be lost, and
    /// going by its old clock we would refuse callers without need. Without the first machine no caller is served
    /// anyway.
    pub fn halt_for_the_woken(&self, family: &Family, tap: u32, door: u32) {
        if family.asks.is_some() {
            self.coming().halted.insert(door, if tap == door { Halt::All } else { Halt::Hers(tap) });
        }
    }

    /// From now on only newcomers to these groups wait.
    pub fn halt_these(&self, family: &Family, groups: &[u64]) {
        if family.asks.is_some() {
            self.coming().halted.insert(family.door(), Halt::These(groups.iter().copied().collect()));
        }
    }

    /// From now on no newcomer waits.
    pub fn halt_nobody(self: &Arc<Self>, family: &Family) {
        if family.asks.is_some() {
            self.coming().halted.remove(&family.door());
            self.let_all_in(family);
        }
    }

    /// The first machine is about to leave Amoeba. If we have only the first part of a caller's data by now, the
    /// machine has to have it before it receives the rest: for the rest alone its kernel knows no connection.
    pub async fn hand_over(self: &Arc<Self>, family: &Family) -> Result<()> {
        let Some(asks) = &family.asks else { return Ok(()) };
        let (door, start) = (family.door(), Instant::now());
        self.coming().halted.insert(door, Halt::Over);
        loop {
            self.coming().enough(door);
            self.let_all_in(family);
            let is_done = {
                let (programs, coming) = (self.programs(), self.coming());
                let has = |flow, it: &Caller| it.is_heard() && programs.owner(flow).is_some_and(Owner::is_live);
                let is_left =
                    |flow, it: &Caller| if it.passed_on { it.told && !has(flow, it) } else { it.wants.is_some() };
                !coming.callers.iter().any(|(flow, it)| it.door == door && is_left(flow, it))
            };
            if is_done || start.elapsed() > HANDING_OVER {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        self.programs().name_no_port(door)?;
        self.play(&self.held().at(family.address, &asks.ports));
        // What the programs held before that is still on its way to us.
        tokio::time::sleep(Duration::from_millis(20)).await;
        let mut coming = self.coming();
        let hers: Vec<Flow> = coming.callers.iter().filter(|(_, it)| it.door == door).map(|(flow, _)| *flow).collect();
        hers.iter().for_each(|flow| drop(coming.forget(flow)));
        coming.halted.remove(&door);
        Ok(())
    }

    /// These connections belong to a daughter now, which may not have received the callers' first data. They wait
    /// behind the gate, as the daughter's, until it can accept them.
    pub fn begin_again(&self, fresh: &[Flow], daughter: u32) -> Result<()> {
        let mut programs = self.programs();
        programs.gate(fresh, daughter)?;
        let mut coming = self.coming();
        for flow in fresh {
            match coming.callers.get_mut(flow) {
                Some(caller) => (caller.passed_on, caller.since) = (false, Instant::now()),
                // The caller sends its data again.
                None => {
                    let group = programs.owner(flow).map_or(0, |owner| owner.group);
                    programs.let_in(flow, daughter, group)?;
                }
            }
        }
        Ok(())
    }

    /// A member hibernates. Callers that were passed on to it just before and got no answer wait from now on, like
    /// those that come after them. If the member has the connection after all, its packets reach no caller, and it is
    /// reset.
    pub fn take_back(&self, member: u32) {
        let (mut programs, mut coming) = (self.programs(), self.coming());
        for (flow, caller) in coming.callers.iter_mut().filter(|(_, it)| it.passed_on) {
            if programs.owner(flow).is_some_and(|owner| owner.is_coming_to(member)) {
                match programs.forget(flow) {
                    Ok(()) => caller.passed_on = false,
                    Err(error) => println!("a caller waits for a member who is away: {error:#}"),
                }
            }
        }
    }

    /// Sets which members receive the SYNs of newcomers, and which one answers. If a member's clock is further behind
    /// than that of the previous one to answer, its newcomers wait until it shows what the other shows now.
    pub fn attend(self: &Arc<Self>, family: &Family, not_answer: &BTreeSet<u32>) -> Result<()> {
        let Some(asks) = &family.asks else { return Ok(()) };
        let door = family.door();
        let clocks = {
            let mut tended = self.tended();
            let tended = tended.entry(family.id().to_owned()).or_default();
            let left = left_behind(family, &tended.clocks, not_answer);
            for member in family.members.iter().filter(|it| left.contains(&it.tap) && !tended.left.contains(&it.tap)) {
                println!("{}'s clock is too far behind the others': nobody new gets to her", member.machine);
            }
            tended.left = left;
            tended.clocks.clone()
        };
        let mut programs = self.programs();
        let before = programs.hearing(door);
        let order = in_order(family, &clocks, not_answer, before.first().copied());
        if order == before {
            return Ok(());
        }
        // A kernel that has made no cookie for two minutes accepts none. No caller has the address this SYN is from, so
        // none receives the answer.
        for tap in order.iter().filter(|tap| !before.contains(tap)) {
            let Some(member) = programs.member(*tap) else { continue };
            for port in &asks.ports {
                self.wire.dial(*tap, member.hardware, family.address, *port)?;
            }
        }
        programs.set_hearing(door, &order)?;
        // Callers that dialed before this were answered by the previous member. Its clock may be ahead of those that
        // take newcomers from now on.
        if let Some(first) = before.first().filter(|first| order.first() != Some(first)) {
            self.tended().entry(family.id().to_owned()).or_default().answers_no_more(*first, Instant::now());
        }
        Ok(())
    }

    /// After a division or a wake: measures both clocks anew, and sets which member answers newcomers. Most likely that
    /// is the daughter, whose clock is behind. The mother's may have stood still.
    pub async fn take_newcomers(self: &Arc<Self>, family: &Family, halves: [u32; 2]) -> Result<()> {
        if family.asks.is_none() {
            return Ok(());
        }
        // Newcomers wait for this, so only the halves are asked. The others' clocks have gone on, and one may not
        // answer at all.
        let seen = self.seen_of(family.members.iter().filter(|member| halves.contains(&member.tap))).await;
        let mut silent = silent(&seen);
        {
            let mut tended = self.tended();
            let tended = tended.entry(family.id().to_owned()).or_default();
            // Their earlier measurements do not hold any more.
            tended.clocks.retain(|tap, _| !halves.contains(tap));
            silent.extend(tended.silent.iter().filter(|tap| !halves.contains(tap)));
        }
        self.keep_time(family, &seen);
        self.attend(family, &silent)
    }

    /// Remembers how far behind each member's clock is: the best measurement since the clock last stood still.
    pub fn keep_time(&self, family: &Family, seen: &BTreeMap<u32, Result<Seen>>) {
        let mut tended = self.tended();
        let clocks = &mut tended.entry(family.id().to_owned()).or_default().clocks;
        clocks.retain(|tap, _| family.members.iter().any(|member| member.tap == *tap));
        for (tap, clock) in seen.iter().filter_map(|(tap, seen)| Some((*tap, seen.as_ref().ok()?.clock?))) {
            let known = clocks.entry(tap).or_insert(clock);
            *known = better(*known, clock);
        }
    }

    /// From now on newcomers at the ports of `asks` go to the group they ask for. The first machine keeps its present
    /// callers: what they asked for is not known.
    pub async fn begin_to_ask(self: &Arc<Self>, family: &Family) -> Result<()> {
        let Some(asks) = &family.asks else { return Ok(()) };
        let (door, here) = (family.door(), family.address.octets());
        self.programs().send_newcomers(door, &asks.ports, WAIT)?;
        let seen = self.cluster.seen(family.id()).await?;
        ensure!(seen.clock.is_some(), "her guest service is older than the daemon, and does not tell the time");
        {
            let mut programs = self.programs();
            for flow in seen.live.iter().chain(&seen.passing).map(|socket| Flow::from(*socket)) {
                if flow.at == here && asks.ports.contains(&flow.port()) && programs.owner(&flow).is_none() {
                    ensure!(programs.keep(&flow, door)?, "she has more callers than the programs have room for");
                }
            }
            asks.pinned.iter().try_for_each(|name| programs.give_group(door, number_of(name.as_bytes()), door))?;
            if programs.hearing(door).is_empty() {
                programs.set_hearing(door, &[door])?;
            }
            programs.send_newcomers(door, &asks.ports, ASKS)?;
        }
        self.keep_time(family, &[(door, Ok(seen))].into());
        let waited = self.held().at(family.address, &asks.ports);
        self.play(&waited);
        // A caller that was answered before newcomers were halted, and sent more only after the machine was asked, was
        // in no list. Its acknowledgement would be taken for a newcomer's.
        let seen = self.cluster.seen(family.id()).await?;
        let mut programs = self.programs();
        let coming = self.coming();
        for flow in seen.live.iter().chain(&seen.passing).map(|socket| Flow::from(*socket)) {
            let is_hers = flow.at == here && asks.ports.contains(&flow.port());
            if is_hers && programs.owner(&flow).is_none() && !coming.callers.contains_key(&flow) {
                ensure!(programs.keep(&flow, door)?, "she has more callers than the programs have room for");
            }
        }
        Ok(())
    }

    /// Forgets groups without callers: those of a daughter that is leaving, and others when there is hardly room for
    /// more. The next caller of such a group gets another member, which does not have what the last callers left
    /// behind. So a family that keeps state forgets only the first kind.
    pub fn forget_groups(&self, family: &Family) -> Result<()> {
        let mut programs = self.programs();
        let pinned = |group| family.asks.as_ref().is_some_and(|asks| asks.pins(group));
        let groups: Vec<_> = programs.groups_at(family.door()).into_iter().filter(|(it, _)| !pinned(*it)).collect();
        let leaving: BTreeSet<u32> = family.members.iter().filter(|it| it.leaving).map(|it| it.tap).collect();
        let crowded = programs.is_crowded() && !family.stateful;
        if !crowded && !groups.iter().any(|(_, home)| leaving.contains(home)) {
            return Ok(());
        }
        let here = family.address.octets();
        let taken: BTreeSet<u64> =
            programs.owned()?.iter().filter(|(flow, _)| flow.at == here).map(|(_, owner)| owner.group).collect();
        let coming = self.coming();
        for (group, _) in groups.iter().filter(|(group, home)| {
            (crowded || leaving.contains(home)) && !taken.contains(group) && !coming.wanted(*group)
        }) {
            programs.forget_group(family.door(), *group).context("forgetting an empty group")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::tests::{DAUGHTER, DOOR, family};
    use crate::wire::tests::{FLOW, packet, timed};

    const ROOM: &str = "GET /room/([^ /?]+)";

    fn wants(pattern: &str, said: &str, ended: bool) -> Wants {
        pattern.parse::<Pattern>().unwrap().read(said.as_bytes(), ended)
    }

    #[test]
    fn a_group_is_clear_when_its_name_has_ended() {
        let one = Wants::Group(number_of(b"one"));
        assert_eq!(wants(ROOM, "GET /room/one HTTP/1.1\r\n", false), one);
        assert_eq!(wants(ROOM, "GET /room/one ", false), one);
        for begun in ["", "G", "GET /room/", "GET /room/on", "GET /room/one"] {
            assert_eq!(wants(ROOM, begun, false), Wants::Unclear, "{begun:?}");
        }
        assert_eq!(wants(ROOM, "GET /room/one", true), one, "nothing more comes");
        assert_eq!(wants(ROOM, "GET /room/", true), Wants::None);
    }

    #[test]
    fn whoever_says_something_else_wants_none() {
        for other in ["POST ", "GET /rooms/one ", "\x16\x03\x01", " GET /room/one "] {
            assert_eq!(wants(ROOM, other, false), Wants::None, "{other:?}");
        }
        assert_eq!(wants("(?s).*Room: (\\w+)\r\n", &"x".repeat(MOST_WORDS - 1), false), Wants::Unclear);
        for ended in [false, true] {
            // The caller may belong to a group, but we cannot tell to which.
            assert_eq!(wants("(?s).*Room: (\\w+)\r\n", &"x".repeat(MOST_WORDS + 1), ended), Wants::TooLong);
        }
        assert_ne!(number_of(b"one"), number_of(b"two"));
    }

    /// The first packet of a Minecraft player: its length, its type, a version, the host name dialed, the port, and
    /// what the player wants to do next. The port is no part of the name, whatever its bytes look like.
    #[test]
    fn a_player_of_minecraft_names_a_world() {
        let pattern: Pattern = r"(?s).\x00[\x80-\xff]*[\x00-\x7f].([A-Za-z0-9-]+)\.".parse().unwrap();
        for (host, port, up_to) in
            [("one.example", 25565_u16, 2), ("one.example", 30001, 1), ("one.10-0-0-1.example", 25565, 3)]
        {
            let mut said = vec![0x00, 0x87, 0x06, host.len() as u8];
            said.extend(host.bytes().chain(port.to_be_bytes()).chain([up_to]));
            said.insert(0, said.len() as u8);
            assert_eq!(pattern.read(&said, false), Wants::Group(number_of(b"one")), "{host}");
            assert_eq!(pattern.read(&said[..8], false), Wants::Unclear);
        }
        assert_eq!(pattern.read(b"\xfe\x01\xfa", false), Wants::None, "what a very old one asks first");
    }

    #[test]
    fn a_pattern_has_one_name_in_it() {
        for wrong in ["GET /room", "(a)(b)", "(", "((?:a{99}){99}){99}"] {
            assert!(wrong.parse::<Pattern>().is_err(), "{wrong}");
        }
        let pattern: Pattern = ROOM.parse().unwrap();
        let written = serde_json::to_string(&pattern).unwrap();
        assert_eq!(serde_json::from_str::<Pattern>(&written).unwrap(), pattern);
    }

    #[test]
    fn words_are_put_together_whatever_way_they_come() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        let begins = u32::MAX - 3;
        let mut heard = |at: u32, words: &str| {
            let caller =
                coming.keep(DOOR, FLOW, &packet(begins.wrapping_add(at), 7, words.as_bytes()), Some(begins), now);
            String::from_utf8(caller.unwrap().words().0).unwrap()
        };
        assert_eq!(heard(6, "oom/one "), "", "the second packet came first");
        assert_eq!(heard(0, "GET "), "GET ");
        assert_eq!(heard(0, "GET /r"), "GET /room/one ", "said again, with more");
        assert_eq!(heard(6, "oom/one "), "GET /room/one ");
        let bytes: usize = coming.callers[&FLOW].packets.iter().map(|packet| packet.len() + BESIDE).sum();
        assert_eq!(coming.bytes, bytes);
        coming.forget(&FLOW);
        assert_eq!(coming.bytes, 0);
    }

    #[test]
    fn who_never_comes_to_the_point_keeps_nobody_out() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        let from = |at: u32| Flow { caller_port: (at as u16).to_be_bytes(), ..FLOW };
        let long = [b"GET /room/".as_slice(), &[b'x'; 7900]].concat();
        for at in 0..3000 {
            coming.keep(DOOR, from(at), &packet(1, 7, &long), Some(1), now + Duration::from_millis(at.into()));
        }
        let later = now + Duration::from_secs(4);
        let whole = [b"GET /room/one ".as_slice(), &long].concat();
        assert!(coming.keep(DOOR, from(5000), &packet(1, 7, &whole), Some(1), later).is_some());
        assert!(coming.bytes <= MOST_KEPT);
        let (kept, given_up) = (coming.callers.len(), coming.given_up.len());
        assert!(given_up > 0 && kept + given_up == 3001 && coming.given_up[0].0 == from(0), "the slowest first");
        // A caller whose group is clear does not make room for one whose group is not.
        coming.is_clear(&from(5000), 1);
        for at in 6000..9000 {
            coming.keep(DOOR, from(at), &packet(1, 7, &long), Some(1), later);
        }
        assert!(coming.callers.contains_key(&from(5000)) && coming.bytes <= MOST_KEPT);
        for flow in coming.callers.keys().copied().collect::<Vec<_>>() {
            coming.forget(&flow);
        }
        assert_eq!((coming.bytes, coming.unclear.len()), (0, 0));
    }

    #[test]
    fn whoever_waited_while_the_first_machine_slept_has_time_again() {
        let (mut coming, long_ago) = (Coming::default(), Instant::now() - 3 * PATIENCE);
        coming.keep(DOOR, FLOW, &packet(1, 7, b"GET /ro"), Some(1), long_ago);
        coming.moves(DOOR, 99);
        let caller = &coming.callers[&FLOW];
        assert!(caller.door == 99 && caller.since.elapsed() < PATIENCE);
        coming.forget(&FLOW);
        assert_eq!((coming.bytes, coming.unclear.len()), (0, 0));
    }

    #[test]
    fn a_lost_beginning_is_no_refusal_however_many_frames_follow_it() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        let caller = coming.keep(DOOR, FLOW, &packet(1, 7, b"GET /room/one "), Some(1), now).unwrap();
        caller.frames = 10;
        // The first of ten was lost, and the member refuses the other nine. When they are sent again the same happens.
        let again = Refusal::Again(Duration::ZERO);
        let once: Vec<_> = (0..9).map(|_| caller.is_refused(now)).collect();
        assert_eq!(once.iter().filter(|it| **it == again).count(), 1);
        assert!(!once.contains(&Refusal::Meant));
        let more: Vec<_> = (9..31).map(|_| caller.is_refused(now)).collect();
        assert_eq!(more.iter().filter(|it| **it == again).count(), 2);
        assert_eq!(more.iter().position(|it| *it == Refusal::Meant), Some(21), "after three times");
        (caller.frames, caller.refused) = (1, 0);
        let all = [(); 4].map(|()| caller.is_refused(now));
        assert_eq!(all, [again, Refusal::Again(Duration::ZERO), Refusal::Again(Duration::ZERO), Refusal::Meant]);
    }

    #[test]
    fn who_may_be_behind_the_one_who_answered_is_asked_until_her_minute_has_turned() {
        let clock = |behind, unsure| Clock { behind, unsure };
        assert_eq!(early(clock(300_000, 2_000), clock(0, 2_000)), Duration::ZERO, "she is ahead for certain");
        assert_eq!(early(clock(300_000, 9_000), clock(290_000, 9_000)), Duration::from_millis(8) + MARGIN);
        let (mut coming, start) = (Coming::default(), Instant::now());
        let caller = coming.keep(DOOR, FLOW, &packet(1, 7, b"GET /room/one "), Some(1), start).unwrap();
        for early in [18, 100, 700].map(Duration::from_millis) {
            (caller.refused, caller.doubted, caller.early) = (0, None, early);
            // The member refuses at once, over and over, and is sent the data again after the time returned.
            let (mut now, mut tries) = (start, 0);
            while let Refusal::Again(after) = caller.is_refused(now) {
                (now, tries) = (now + after, tries + 1);
            }
            let took = now.duration_since(start);
            assert!(took >= early && took < 2 * early + 2 * MARGIN && tries < 12, "{tries} tries in {took:?}");
        }
    }

    #[test]
    fn who_was_told_is_not_heard_with_the_first_frame() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        let caller = coming.keep(DOOR, FLOW, &packet(1, 7, b"GET /room/one "), Some(1), now).unwrap();
        caller.frames = 2;
        assert!(caller.is_heard(), "they say it again themselves");
        caller.told = true;
        assert!(!caller.is_heard());
        caller.frames = 1;
        assert!(caller.is_heard());
        (caller.frames, caller.repeated) = (2, TO_BE_SURE);
        assert!(caller.is_heard());
    }

    #[test]
    fn many_small_packets_are_not_looked_through_again_and_again() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        // The first byte never comes.
        for at in 1..5000 {
            coming.keep(DOOR, FLOW, &packet(100 + at, 7, b"x"), Some(100), now);
        }
        let kept = coming.callers[&FLOW].packets.len();
        assert!(kept <= 128, "{kept} packets of one caller");
        // Data typed byte by byte is understood.
        let other = Flow { caller_port: [1, 1], ..FLOW };
        let said = format!("GET /room/{} ", "x".repeat(3000));
        for (at, byte) in said.bytes().enumerate() {
            let caller = coming.keep(DOOR, other, &packet(100 + at as u32, 7, &[byte]), Some(100), now).unwrap();
            assert!(caller.packets.len() <= 128);
        }
        assert_eq!(coming.callers[&other].words().0, said.as_bytes());
    }

    #[test]
    fn who_repeats_themselves_waits_for_a_sign() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        let mut waits = |at: u32, words: &str, begins| {
            let caller = coming.keep(DOOR, FLOW, &packet(100 + at, 7, words.as_bytes()), begins, now).unwrap();
            let said = caller.words().0.len();
            caller.waits_for_a_sign(said)
        };
        assert!(!waits(0, "G", Some(100)));
        assert!(!waits(1, "E", Some(100)));
        assert!(waits(0, "GE", Some(100)), "nothing new in it");
        assert!(!waits(2, "T", Some(100)));
        let caller = coming.callers.get_mut(&FLOW).unwrap();
        let all = caller.packets(None);
        assert_eq!(all.iter().map(|it| wire::words(it).unwrap()).collect::<Vec<_>>(), [(100, &b"GET"[..], false)]);
        coming.forget(&FLOW);
        let mut unknown = || {
            let caller = coming.keep(DOOR, FLOW, &packet(105, 7, b"oom"), None, now).unwrap();
            let said = caller.words().0.len();
            caller.waits_for_a_sign(said)
        };
        assert!(!unknown() && !unknown(), "there may be something before it that nobody heard");
    }

    #[test]
    fn a_caller_waits_until_her_clock_has_passed_the_moment_when_they_were_answered() {
        let clock = |behind, unsure| Clock { behind, unsure };
        let (mother, daughter, ms) = (clock(0, 5_000), clock(150_000, 5_000), Duration::from_millis);
        assert_eq!(too_early(mother, daughter, ms(0)), ms(160) + MARGIN);
        assert_eq!(too_early(mother, daughter, ms(100)), ms(60) + MARGIN);
        assert_eq!(too_early(mother, daughter, ms(400)), Duration::ZERO);
        assert_eq!(too_early(daughter, mother, ms(0)), Duration::ZERO, "her clock is ahead");
        assert_eq!(too_early(SAME, SAME, ms(0)), Duration::ZERO, "it was her");
    }

    #[test]
    fn a_clock_that_stood_still_is_measured_anew() {
        let clock = |behind, unsure| Clock { behind, unsure };
        assert_eq!(better(clock(1_000, 200), clock(1_100, 400)), clock(1_000, 250), "the better one so far");
        assert_eq!(better(clock(1_000, 380), clock(1_100, 400)), clock(1_100, 400), "clocks drift");
        // The machine was paused for 70 seconds, and virtax 0.1.25 leaves that out of its clock.
        assert_eq!(better(clock(1_000, 200), clock(70_001_000, 900)), clock(70_001_000, 900));
        // Or it was copied, which takes some milliseconds.
        assert_eq!(better(clock(1_000, 200), clock(9_000, 900)), clock(9_000, 900));
        assert_eq!(better(clock(9_000, 200), clock(1_000, 900)), clock(1_000, 900), "or it was set forward");
    }

    #[test]
    fn a_member_measures_the_way_by_her_own_clock() {
        let clock = |behind, unsure| Clock { behind, unsure };
        // The member that answered, whose clock is 2.4 s behind, sent the caller the time 101 (with what is in the
        // lowest six bits). The round trip took 75 ms, and then the caller was silent for a second.
        let (dialed, now, way) = (5_000_000, 6_075_000, 75_000);
        let later = later(clock(3_000_000, 0), clock(600_000, 0), now - dialed, way);
        let her_time = 101 + 2_400 + 1_075;
        let measured = her_time - (101 + later);
        assert!((75..75 + 64).contains(&measured), "{measured} ms");
        assert_eq!(later % 64, 0);
        let unsure = super::later(clock(3_000_000, 30_000), clock(600_000, 40_000), now - dialed, way);
        assert_eq!(later - unsure, 64, "rather too long than too short");
        assert_eq!(
            super::later(clock(0, 0), clock(5_000_000, 0), 1_000, 1_000),
            -5_056,
            "she is behind the one who answered"
        );

        let (mut coming, now) = (Coming::default(), Instant::now());
        for (at, words) in [(0, &b"GET /ro"[..]), (7, b"om/one ")] {
            coming.keep(DOOR, FLOW, &timed(&packet(100 + at, 7, words), 9, 0x65), Some(100), now);
        }
        let caller = &coming.callers[&FLOW];
        assert_eq!(caller.packets.len(), 2);
        let heard = |later| {
            let [whole] = &caller.packets(later)[..] else { panic!("one piece") };
            assert_eq!(wire::words(whole), Some((100, &b"GET /room/one "[..], false)));
            assert_eq!(whole[58..62], [0, 0, 0, 9]);
            u32::from_be_bytes(whole[62..66].try_into().unwrap())
        };
        assert_eq!((heard(Some(640)), heard(Some(-128))), (0x65 + 640, 0x65_u32.wrapping_sub(128)));
        assert_eq!(heard(None), 0x8000_0065, "no time she could measure by");
    }

    #[test]
    fn another_connection_from_the_same_port_starts_anew() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        coming.keep(DOOR, FLOW, &packet(100, 7, b"GET /ro"), Some(100), now);
        let caller = coming.keep(DOOR, FLOW, &packet(9000, 7, b"GET /room/two "), Some(9000), now).unwrap();
        assert_eq!(caller.words().0, b"GET /room/two ");
        let lost =
            coming.keep(DOOR, Flow { caller_port: [1, 1], ..FLOW }, &packet(500, 7, b"GET "), None, now).unwrap();
        assert_eq!(lost.words().0, b"GET ", "nobody saw where they begin");
        let late = |coming: &mut Coming, at, begins| {
            coming.keep(DOOR, FLOW, &packet(at, 7, b"late"), Some(begins), now).is_some()
        };
        assert!(!late(&mut coming, 107, 9000), "a word of the connection before");
        assert_eq!(coming.callers[&FLOW].words().0, b"GET /room/two ");
        coming.forget(&FLOW);
        assert!(
            !late(&mut coming, 107, 9000) && !coming.callers.contains_key(&FLOW),
            "also when the new one has said nothing yet"
        );
    }

    #[test]
    fn the_one_furthest_behind_answers() {
        let clocks = |mother, daughter| {
            HashMap::from(
                [(DOOR, mother), (DAUGHTER, daughter)].map(|(tap, behind)| (tap, Clock { behind, unsure: 100 })),
            )
        };
        let (family, nobody) = (family(), BTreeSet::new());
        assert_eq!(in_order(&family, &clocks(0, 300_000), &nobody, Some(DOOR)), [DAUGHTER, DOOR]);
        assert_eq!(in_order(&family, &clocks(300_000, 0), &nobody, None), [DOOR, DAUGHTER]);
        assert_eq!(in_order(&family, &clocks(150, 0), &nobody, Some(DAUGHTER)), [DAUGHTER, DOOR], "not certain");
        assert_eq!(in_order(&family, &clocks(0, 300_000), &[DAUGHTER].into(), Some(DAUGHTER)), [DOOR, DAUGHTER]);
    }

    #[test]
    fn who_hibernated_for_long_does_not_answer_for_the_others() {
        let clocks = |mother, daughter| {
            HashMap::from(
                [(DOOR, mother), (DAUGHTER, daughter)].map(|(tap, behind)| (tap, Clock { behind, unsure: 100 })),
            )
        };
        let (family, nobody) = (family(), BTreeSet::new());
        // The daughter's minute is up to two behind the mother's, which would refuse its cookies.
        assert_eq!(in_order(&family, &clocks(0, 70_000_000), &nobody, Some(DAUGHTER)), [DOOR, DAUGHTER]);
        assert_eq!(left_behind(&family, &clocks(0, 70_000_000), &nobody), [DAUGHTER].into());
        assert_eq!(in_order(&family, &clocks(70_000_000, 0), &nobody, Some(DOOR)), [DAUGHTER, DOOR]);
        assert_eq!(left_behind(&family, &clocks(70_000_000, 0), &nobody), [DOOR].into(), "the first machine too");
        assert_eq!(left_behind(&family, &clocks(70_000_000, 70_300_000), &nobody), nobody, "both did");
        assert_eq!(left_behind(&family, &clocks(0, 40_000_000), &nobody), nobody, "it is the minute before at most");
        assert_eq!(in_order(&family, &clocks(0, 40_000_000), &nobody, Some(DOOR)), [DAUGHTER, DOOR]);
        assert_eq!(left_behind(&family, &clocks(0, 70_000_000), &[DOOR].into()), nobody, "she is all there is");
        assert_eq!(in_order(&family, &clocks(0, 70_000_000), &[DOOR].into(), Some(DOOR)), [DAUGHTER, DOOR]);
    }

    #[test]
    fn newcomers_wait_for_a_group_that_moves() {
        let mut coming = Coming::default();
        assert!(!coming.waits(DOOR, 5, DOOR));
        coming.halted.insert(DOOR, Halt::Hers(DOOR));
        assert!(coming.waits(DOOR, 5, DOOR) && !coming.waits(DOOR, 6, DAUGHTER));
        coming.halted.insert(DOOR, Halt::These([5].into()));
        assert!(coming.waits(DOOR, 5, DAUGHTER) && !coming.waits(DOOR, 6, DOOR));
        coming.halted.insert(DOOR, Halt::All);
        assert!(coming.waits(DOOR, 5, DAUGHTER) && coming.waits(DOOR, 6, DOOR));
        coming.halted.clear();
        assert!(!coming.waits(DOOR, 5, DAUGHTER));
        coming.pauses(DAUGHTER);
        coming.halted.insert(DOOR, Halt::Hers(DOOR));
        assert!(coming.waits(DOOR, 5, DAUGHTER) && coming.waits(DOOR, 6, DOOR), "one is paused while another divides");
        coming.halted.clear();
        assert!(coming.is_paused(DAUGHTER) && coming.waits(DOOR, 5, DAUGHTER) && !coming.waits(DOOR, 6, DOOR));
        coming.goes_on(DAUGHTER);
        assert!(!coming.waits(DOOR, 5, DAUGHTER));
    }
}
