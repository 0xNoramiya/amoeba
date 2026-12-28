// SPDX-License-Identifier: Apache-2.0
//! Groups behind one port. What a newcomer wants is in the first thing they say, and by then somebody has to have
//! answered them. That is no obstacle: a kernel that answers with SYN cookies remembers nothing of whom it answered, and
//! all members have the same secret. So every member hears a newcomer dial, one of them is heard answering, and whoever
//! has the group gets the connection from the first word on. No number in it is ever changed.
//!
//! A cookie holds the minute it was made in, by the clock of its maker. Of an earlier minute it is good, of a later one it
//! is not. A copy's clock is behind, so the one who answers has to be the one whose clock is furthest behind.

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

/// How much a caller may say before it is clear what they want. Nobody acknowledges it until then, and a caller says about
/// 14 KB unacknowledged.
const MOST_WORDS: usize = 8 << 10;
/// How long a caller may take for it. A cookie is good for one minute at least.
const PATIENCE: Duration = Duration::from_secs(30);
/// All that is kept of callers who have not finished, in bytes.
const MOST_KEPT: usize = 16 << 20;
/// What is kept of one of them: so many packets, and bytes.
const MOST_PACKETS: usize = 64;
const MOST_OF_ONE: usize = 128 << 10;
/// What a packet takes beside its own bytes, about.
pub const BESIDE: usize = 128;
/// How often a member hears a caller's first words again before we believe that she refuses them, and has not only missed
/// something. If her clock may be behind that of the one who answered them, that much time has to pass as well.
const BELIEVED_AFTER: u32 = 3;
/// How often she hears words again that a caller will not repeat, after she has answered the first of them.
const TO_BE_SURE: u32 = 2;
/// How large the table of a pattern may get, in bytes.
const LARGEST: usize = 4 << 20;
/// How long the first machine may take for the words of those who were told that we have heard them, when she is let go of.
const HANDING_OVER: Duration = Duration::from_secs(5);
/// What the clocks of two members are given for being asked one after the other.
const MARGIN: Duration = Duration::from_millis(10);
/// By how much the measure of a clock gets worse from one look to the next, in microseconds: clocks drift.
const DRIFT: i64 = 50;

/// What newcomers say when they ask for a group: a regular expression from the first byte on, with the group's name in
/// the one pair of parentheses.
#[derive(Clone)]
pub struct Pattern(Arc<Compiled>);

struct Compiled {
    text: String,
    dfa: dense::DFA<Vec<u32>>,
    names: PikeVM,
}

/// What a caller wants, going by what they have said so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    /// More words can still change it.
    Unclear,
    Group(u64),
    /// Nothing the pattern knows.
    None,
    /// Whatever it is, it takes them too long to say.
    TooLong,
}

/// The number a group goes by. It is written down in the kernel, so another build of the daemon has to find the same:
/// FNV-1a. 0 is no group.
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
        // Dead: whatever comes, it matches no more than it does already. A match is seen one byte late, so the state
        // before a dead one is as good.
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
        // What callers say is bytes.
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

/// The ports of a family whose newcomers say what group they want, and how.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Asks {
    pub ports: BTreeSet<u16>,
    pub by: Pattern,
    /// The names of groups that stay with the first machine, always.
    #[serde(default)]
    pub pinned: BTreeSet<String>,
}

impl Asks {
    /// Whether this group stays with the first machine.
    pub fn pins(&self, group: u64) -> bool {
        self.pinned.iter().any(|name| number_of(name.as_bytes()) == group)
    }

    /// The number of the group that is asked for with these words.
    #[cfg(test)]
    pub fn number(&self, said: &str) -> u64 {
        if let Wants::Group(group) = self.by.read(said.as_bytes(), true) { group } else { 0 }
    }
}

/// A caller who has begun to speak.
struct Caller {
    since: Instant,
    /// The door of the family they call.
    door: u32,
    /// The number of their first byte, and whether we know it. After a flood of callers it may be the first one we saw.
    begins: u32,
    known: bool,
    packets: Vec<Vec<u8>>,
    /// The group, or 0 for none, once it is clear.
    wants: Option<u64>,
    /// The packets were passed on. They are kept until the member has answered: a daughter who is made in this moment may
    /// not have heard them.
    passed_on: bool,
    /// How much they have said without a gap, when we last looked.
    heard: usize,
    /// They were told so, and will not say it again. We have to, until the member has it.
    told: bool,
    /// How many frames their words made when they were last passed on, and how often they were after she had answered.
    frames: u32,
    repeated: u32,
    /// How often the member has refused them, and since when.
    refused: u32,
    doubted: Option<Instant>,
    /// By how much her clock may be behind that of the one who answered them.
    early: Duration,
    /// When they are let in, if it is too early for her now.
    due: Option<Instant>,
}

/// What a member's refusal means.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    /// She may have missed the beginning, or it is too early for her. She has to hear it again after this long.
    Again(Duration),
    /// She has said so before, of another frame of the same words.
    Known,
    Meant,
}

impl Caller {
    fn bytes(&self) -> usize {
        self.packets.iter().map(|packet| packet.len() + BESIDE).sum()
    }

    /// Makes one packet of all that they have said without a gap.
    fn put_together(&mut self) {
        let Some(whole) = self.whole() else { return };
        let said = wire::words(&whole).map_or(0, |(_, words, _)| words.len());
        let behind =
            |packet: &Vec<u8>| wire::words(packet).is_some_and(|(at, ..)| at.wrapping_sub(self.begins) as usize > said);
        self.packets.retain(behind);
        self.packets.insert(0, whole);
    }

    /// She refuses every frame for itself. If the first is lost, she refuses all the others. And as long as the minute may
    /// have turned for the one who answered and not yet for her, she refuses what she will take when it has.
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

    /// Whether their words need to be kept, now that the member has answered. Her answer says that she has the first
    /// frame. The rest a caller says again, but for what they were told we have heard.
    fn is_heard(&self) -> bool {
        !self.told || self.frames <= 1 || self.repeated >= TO_BE_SURE
    }

    /// Whether they wait for a sign that they were heard: they say again what we know. A caller may have only ten packets
    /// on their way before that, however small.
    fn waits_for_a_sign(&mut self, said: usize) -> bool {
        let again = said == std::mem::replace(&mut self.heard, said);
        again && self.known && said > 0
    }

    /// What the member hears of it. It comes in one piece, and arrives whole or not at all: she would refuse the end
    /// without the beginning. `later` is what she has to hear so that she measures the way by her own clock.
    fn packets(&self, later: Option<i64>) -> Vec<Vec<u8>> {
        let heard = self.whole().map_or_else(|| self.packets.clone(), |whole| vec![whole]);
        let later = later.map_or(NO_TIME, |later| later as u32);
        heard.into_iter().map(|packet| wire::told_later(packet, later)).collect()
    }

    /// What they have said without a gap, in one packet. `None` as long as the beginning is missing.
    fn whole(&self) -> Option<Vec<u8>> {
        let first = self.packets.iter().find(|packet| wire::words(packet).is_some_and(|(at, ..)| at == self.begins));
        let (said, ended) = self.words();
        first.and_then(|first| wire::saying(first, &said, ended))
    }

    /// What they have said without a gap, and whether that was all.
    fn words(&self) -> (Vec<u8>, bool) {
        let mut parts: Vec<_> = self.packets.iter().filter_map(|packet| wire::words(packet)).collect();
        parts.sort_by_key(|(sequence, ..)| sequence.wrapping_sub(self.begins));
        let (mut said, mut ended) = (Vec::new(), false);
        for (sequence, words, last) in parts {
            let at = sequence.wrapping_sub(self.begins) as usize;
            // Said again, with more behind it.
            let Some(known) = said.len().checked_sub(at) else { break };
            said.extend(words.get(known..).unwrap_or_default());
            ended |= last && known <= words.len();
        }
        (said, ended)
    }
}

/// Half the circle of a TCP clock. What a caller was told so far from now is no time a kernel measures by.
const NO_TIME: u32 = 1 << 31;
const SAME: Clock = Clock { behind: 0, unsure: 0 };
/// How far apart, in microseconds, the clocks of those may be who take newcomers from one and the same. A kernel believes a
/// cookie of its own minute and of the one before. What is missing here to a minute is for callers who take their time.
const TOGETHER: i64 = 55_000_000;

/// How much later, in milliseconds, a caller has to have been told the time by the clock of the one who `answered`, for the
/// member who gets them now. Her kernel takes what went by since then for the way there and back, and waits three times
/// that before it says something again that got lost. But the clock of the one who answered is behind `hers`, perhaps by
/// seconds, and the caller may have been silent for a while since they dialed so long `ago`. What is to be left of it is
/// the `way`, and at most 64 ms more: the last six bits hold what the caller's SYN had offered. All but the result in
/// microseconds.
fn later(answered: Clock, hers: Clock, ago: i64, way: i64) -> i64 {
    let ahead = answered.behind - hers.behind - answered.unsure - hers.unsure;
    (ago - way + ahead).div_euclid(1_000) & !63
}

/// How long it may be until it is the same minute for a member as for another who `answered`. A cookie of a minute that has
/// not begun for her she does not believe. Nothing is left of it when her clock is certain to be ahead.
fn early(answered: Clock, hers: Clock) -> Duration {
    let behind = hers.behind - answered.behind + hers.unsure + answered.unsure;
    u64::try_from(behind).ok().filter(|it| *it > 0).map_or(Duration::ZERO, |it| Duration::from_micros(it) + MARGIN)
}

/// Which measure of a member's clock holds, what is `known` of it or what was `seen` at this look: the better one. But when
/// the two cannot both be true, her clock has stood still since, and the new one holds. From virtax 0.1.25 on it does so
/// while she is paused, and that is whenever somebody pauses her or takes a point of her.
fn better(known: Clock, seen: Clock) -> Clock {
    let known = Clock { unsure: known.unsure + DRIFT, ..known };
    let has_jumped = seen.behind.abs_diff(known.behind) > (seen.unsure + known.unsure) as u64;
    if has_jumped || seen.unsure <= known.unsure { seen } else { known }
}

/// How long it is until a member's clock has passed the moment when a caller was answered by another, so long `ago`. What
/// she says before that is older than what they were told, and their kernel throws it away. After that it is also the
/// caller's minute for her.
fn too_early(answered: Clock, hers: Clock, ago: Duration) -> Duration {
    early(answered, hers).saturating_sub(ago)
}

/// Newcomers of which groups have to wait, while a member divides, or was woken and nobody has looked at her clock yet.
enum Halt {
    /// It is the first machine who was woken.
    All,
    /// All she has: it is not decided yet which go.
    Hers(u32),
    These(BTreeSet<u64>),
    /// Nobody, and nobody needs to say any more what they want: all of it is with the first machine, and will be.
    Over,
}

/// Newcomers on their way to the group they ask for.
#[derive(Default)]
pub struct Coming {
    callers: HashMap<Flow, Caller>,
    bytes: usize,
    /// Those of whom it is not clear what they want, the slowest first.
    unclear: BTreeSet<(Instant, Flow)>,
    /// Those of them who had to make room for others. Somebody has to hang up on them.
    given_up: Vec<(Flow, Caller)>,
    /// By the door.
    halted: HashMap<u32, Halt>,
    /// The members who are paused. Nobody new gets to them.
    paused: BTreeSet<u32>,
    /// Callers who dial from a port that has an entry, by the member who has it: she has to say whether that connection
    /// is over. There is a list while she is being asked, and one answer is for all who are on it when she is asked.
    asked_about: HashMap<u32, BTreeMap<Flow, (Owner, Vec<u8>)>>,
}

impl Coming {
    /// The door of a family is another tap now. Until here nobody could serve its callers, or tell them anything: their
    /// patience begins anew.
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

    /// Keeps a packet. `begins` is what the caller's SYN or acknowledgement said: another connection from the same port
    /// begins elsewhere.
    fn keep(&mut self, door: u32, flow: Flow, packet: &[u8], begins: Option<u32>, now: Instant) -> Option<&mut Caller> {
        let (first, ..) = wire::words(packet)?;
        // What was said before the beginning is of an earlier connection, and came late.
        if begins.is_some_and(|begins| first.wrapping_sub(begins) >= 1 << 20) {
            return None;
        }
        if begins.is_some_and(|begins| self.callers.get(&flow).is_some_and(|caller| caller.begins != begins)) {
            self.forget(&flow);
        }
        let size = packet.len() + BESIDE;
        while self.bytes + size > MOST_KEPT {
            // The slowest gives way, not whoever comes next. Of whom it is clear what they want, they only wait for a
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
            // Still so much, with a gap in it: no kernel says that before the beginning is acknowledged.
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

    /// It is clear what this caller wants.
    fn is_clear(&mut self, flow: &Flow, group: u64) {
        if let Some(caller) = self.callers.get_mut(flow) {
            caller.wants = Some(group);
            self.unclear.remove(&(caller.since, *flow));
        }
    }

    /// Whether the first words of this caller are said to a member again and again until she answers. She may be too busy
    /// to take the connection.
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
        // One may have been removed or hibernated in the meantime.
        self.paused.retain(|tap| mtu_of(*tap).is_some());
        self.paused.insert(tap);
    }

    pub fn goes_on(&mut self, tap: u32) {
        self.paused.remove(&tap);
    }

    fn is_over(&self, door: u32) -> bool {
        matches!(self.halted.get(&door), Some(Halt::Over))
    }

    /// Of those who have said something, but not yet what they want: nobody waits for that any more.
    fn enough(&mut self, door: u32) {
        let begun: Vec<Flow> = self.unclear.iter().map(|(_, flow)| *flow).collect();
        for flow in begun {
            if self.callers.get(&flow).is_some_and(|it| it.door == door && !it.words().0.is_empty()) {
                self.is_clear(&flow, 0);
            }
        }
    }

    /// Whether somebody is on the way to this group.
    pub fn wanted(&self, group: u64) -> bool {
        self.callers.values().any(|caller| caller.wants == Some(group))
    }
}

/// Whose clock is so far behind that no answer to a newcomer is good for her and for the others: somebody had hibernated
/// her, or from virtax 0.1.25 on paused her. She keeps the callers she has, and nobody new gets to her. Whoever does
/// `not_answer` us does not count.
fn left_behind(family: &Family, clocks: &HashMap<u32, Clock>, not_answer: &BTreeSet<u32>) -> BTreeSet<u32> {
    let taps = family.members.iter().filter(|it| !it.isolated && !not_answer.contains(&it.tap)).map(|it| it.tap);
    let behind: Vec<(u32, i64)> = taps.filter_map(|tap| Some((tap, clocks.get(&tap)?.behind))).collect();
    let ahead = behind.iter().map(|(_, behind)| *behind).min().unwrap_or_default();
    behind.into_iter().filter(|(_, behind)| behind - ahead > TOGETHER).map(|(tap, _)| tap).collect()
}

/// Who hears newcomers, the one who answers first: whoever is furthest behind, but for those left behind and for one who
/// does `not_answer` us either. The one who answers now stays while it is not certain that another is further behind.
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

/// The taps of those who did not say what we asked them.
pub fn silent(seen: &BTreeMap<u32, Result<Seen>>) -> BTreeSet<u32> {
    seen.iter().filter(|(_, seen)| seen.is_err()).map(|(tap, _)| *tap).collect()
}

impl Daemon {
    /// The door of the family whose newcomers say at this port what they want, and the pattern it is read by.
    pub fn asked_at(&self, flow: &Flow) -> Option<(u32, Pattern)> {
        let there = |family: &Family| {
            let asks = family.asks.as_ref().filter(|asks| asks.ports.contains(&flow.port()))?;
            Some((family.door(), asks.by.clone()))
        };
        self.family_at(flow.at.into(), there).flatten()
    }

    /// Hears a caller out at a port that asks.
    pub fn hear_out(self: &Arc<Self>, door: u32, by: &Pattern, flow: Flow, packet: &[u8]) {
        let mut programs = self.programs();
        let owner = programs.owner(&flow);
        if programs.newcomers(door, flow.port()) == Some(WAIT) {
            return self.held().keep(flow, By::Caller, packet);
        }
        if wire::dials(packet) {
            return match owner {
                None => self.to_everybody(&mut programs, door, &flow, packet),
                // They dial again after a second.
                Some(owner) if owner.is_gated() => {}
                // Said again by one who is connected by now.
                Some(_) if programs.begins(&flow).is_some_and(|begins| wire::opens(packet, begins)) => {}
                Some(owner) => self.redials(flow, owner, packet.to_vec()),
            };
        }
        let (mut coming, now) = (self.coming(), Instant::now());
        self.make_way(&programs, &mut coming);
        let is_over = coming.is_over(door);
        let Some(caller) = (match owner {
            Some(owner) if owner.is_gated() => return self.held().keep(flow, By::Caller, packet),
            // The member has their first words, or will have them before this.
            Some(owner) => {
                if coming.callers.contains_key(&flow) {
                    let caller = coming.keep(door, flow, packet, programs.begins(&flow), now);
                    // She has not answered. If their first words got lost at her tap, she would refuse these.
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

    /// Passes on what a caller has said to the member who has their group. Whoever names none is the first machine's.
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
            // They have acknowledged the answer. When nobody knows how long that took them, it was before they spoke.
            let ago = programs.dialed_ago(flow).map(|(ago, way)| Duration::from_micros((ago - way).max(0) as u64));
            let (now, wait) =
                (Instant::now(), too_early(answered, hers, ago.unwrap_or_else(|| caller.since.elapsed())));
            // She was left behind. Nobody is kept waiting for what does not come.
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
                // Too many groups. At a member who is not written down to have it, the group would be split as soon as
                // there is room again.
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
        // Nothing may come between the entry and these words: what overtakes them finds no connection.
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

    /// The clock of the one who told this caller the time when they dialed, and that of the member who gets them now. `None`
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
        // Nothing is unsure about one clock.
        if answered == to {
            return Some((SAME, SAME));
        }
        let clocks = &family?.clocks;
        clocks.get(&answered).copied().zip(clocks.get(&to).copied())
    }

    /// There is no room for this caller now. They say their words again, unless they were told that we have heard them.
    fn turn_away(&self, programs: &Programs, coming: &mut Coming, flow: &Flow) {
        self.turned_away.fetch_add(1, Ordering::Relaxed);
        if coming.callers.get(flow).is_some_and(|caller| caller.told) {
            self.refuse(programs, coming, flow);
        } else {
            coming.forget(flow);
        }
    }

    /// Hangs up on whoever had to make room for others.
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

    /// A member refuses a caller whose first words we have passed on. If they are long, the beginning may have got lost
    /// on the way into her, or it is not yet the minute for her that is in the caller's cookie. So she hears them again a
    /// few times, and the caller hears of it only after that.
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
        // Of whom we know no words, they say them again.
        match programs.forget(flow) {
            Ok(()) => self.refuse(&programs, &mut coming, flow),
            Err(error) => println!("a caller waits for a member who does not want them: {error:#}"),
        }
    }

    /// Unless the member has answered meanwhile, or the caller is somebody else's or another by now.
    fn say_again(&self, flow: &Flow, member: u32, since: Instant) {
        let (programs, mut coming) = (self.programs(), self.coming());
        let caller = coming.callers.get_mut(flow).filter(|caller| caller.passed_on && caller.since == since);
        if let Some(caller) = caller
            && programs.owner(flow).is_some_and(|owner| owner.is_coming_to(member))
        {
            self.pass_on(&programs, flow, caller, member);
        }
    }

    /// Tells a caller that we have heard this much, in the first machine's name: nobody has the connection yet.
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

    /// Lets in whoever had to wait and need not any more.
    pub fn let_all_in(self: &Arc<Self>, family: &Family) {
        let here = family.address.octets();
        let let_in: Vec<Flow> = {
            let (mut programs, mut coming) = (self.programs(), self.coming());
            let waiting =
                coming.callers.iter().filter(|(flow, it)| flow.at == here && !it.passed_on && it.wants.is_some());
            let waiting: Vec<Flow> = waiting.map(|(flow, _)| *flow).collect();
            waiting.into_iter().filter(|flow| self.let_in(&mut programs, &mut coming, family.door(), flow)).collect()
        };
        // Of those who were behind a gate too.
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

    /// Somebody dials from a port that has an entry. Either that connection is over, and they are a newcomer like any
    /// other, or its owner still has it, and tells them so. If she does not answer us, we believe the caller: with a new
    /// beginning they say that their own kernel knows of no connection from that port.
    fn redials(self: &Arc<Self>, flow: Flow, owner: Owner, packet: Vec<u8>) {
        let member = owner.member;
        match self.coming().asked_about.entry(member) {
            Entry::Occupied(mut asked) => return drop(asked.get_mut().insert(flow, (owner, packet))),
            Entry::Vacant(nobody) => drop(nobody.insert([(flow, (owner, packet))].into())),
        }
        let daemon = self.clone();
        tokio::spawn(async move {
            loop {
                // Whoever dials while she is asked may have hung up after she looked: they are for the next question.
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
                // They dial again after a second.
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

    /// Hangs up on a caller nobody has.
    fn refuse(&self, programs: &Programs, coming: &mut Coming, flow: &Flow) {
        if let Some(caller) = coming.forget(flow) {
            self.hang_up(programs, flow, &caller);
        }
    }

    /// Says what the one who answered them would.
    fn hang_up(&self, programs: &Programs, flow: &Flow, caller: &Caller) {
        // The family may be gone, and another's machine be behind this tap.
        let answered = programs.hearing(caller.door).first().and_then(|tap| Some((*tap, programs.member(*tap)?)));
        if let (Some((tap, she)), Some(last)) =
            (answered.filter(|(_, she)| she.family == flow.at), caller.packets.last())
            && let Some(frame) = wire::refusal(last, she.hardware)
            && let Err(error) = programs.utter(tap, &frame)
        {
            println!("a caller waits for an answer that does not come: {error:#}");
        }
    }

    /// Forgets the words of those who are connected, and refuses those who never came to an end.
    pub fn tidy_up(&self) {
        let (mut programs, mut coming, now) = (self.programs(), self.coming(), Instant::now());
        self.make_way(&programs, &mut coming);
        // While the first machine hibernates there is no door, and nobody would hear that we refuse them.
        let old = |caller: &Caller| now.duration_since(caller.since) > PATIENCE && mtu_of(caller.door).is_some();
        let passed_on: Vec<Flow> =
            coming.callers.iter().filter(|(_, it)| it.passed_on).map(|(flow, _)| *flow).collect();
        for flow in passed_on {
            let Some(caller) = coming.callers.get_mut(&flow) else { continue };
            let owner = programs.owner(&flow);
            match owner {
                Some(owner) if owner.is_gated() => {}
                // They do not say it again themselves.
                Some(owner) if caller.told && !old(caller) && !(owner.is_live() && caller.is_heard()) => {
                    caller.repeated += u32::from(owner.is_live());
                    self.pass_on(&programs, &flow, caller, owner.member);
                }
                // She has not taken them in all this time, and they think that they were heard.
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

    /// Newcomers to the groups of this member wait from here on.
    pub fn halt_hers(&self, family: &Family, mother: u32) {
        if family.asks.is_some() {
            self.coming().halted.insert(family.door(), Halt::Hers(mother));
        }
    }

    /// A member was woken, and nobody knows her clock yet. What is not good for her would be lost with her, and by her old
    /// clock others would be refused who need not be. Without the first machine nobody is served anyway.
    pub fn halt_for_the_woken(&self, family: &Family, tap: u32, door: u32) {
        if family.asks.is_some() {
            self.coming().halted.insert(door, if tap == door { Halt::All } else { Halt::Hers(tap) });
        }
    }

    /// Only those to these groups do.
    pub fn halt_these(&self, family: &Family, groups: &[u64]) {
        if family.asks.is_some() {
            self.coming().halted.insert(family.door(), Halt::These(groups.iter().copied().collect()));
        }
    }

    /// Nobody has to wait any more.
    pub fn halt_nobody(self: &Arc<Self>, family: &Family) {
        if family.asks.is_some() {
            self.coming().halted.remove(&family.door());
            self.let_all_in(family);
        }
    }

    /// The first machine is about to be one like any other. Whoever has said half of their words to us by now has to have
    /// them with her before she hears the other half: of that alone she knows no connection.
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
        // What the programs held before that is on its way to us.
        tokio::time::sleep(Duration::from_millis(20)).await;
        let mut coming = self.coming();
        let hers: Vec<Flow> = coming.callers.iter().filter(|(_, it)| it.door == door).map(|(flow, _)| *flow).collect();
        hers.iter().for_each(|flow| drop(coming.forget(flow)));
        coming.halted.remove(&door);
        Ok(())
    }

    /// These connections are a daughter's now, and she may not have heard the callers' first words. They wait behind the
    /// gate, which is hers, until she can take them.
    pub fn begin_again(&self, fresh: &[Flow], daughter: u32) -> Result<()> {
        let mut programs = self.programs();
        programs.gate(fresh, daughter)?;
        let mut coming = self.coming();
        for flow in fresh {
            match coming.callers.get_mut(flow) {
                Some(caller) => (caller.passed_on, caller.since) = (false, Instant::now()),
                // They say it again.
                None => {
                    let group = programs.owner(flow).map_or(0, |owner| owner.group);
                    programs.let_in(flow, daughter, group)?;
                }
            }
        }
        Ok(())
    }

    /// She is away. Whoever was passed on to her in her last moments and got no answer waits from here on, like those who
    /// come after them. If she has the connection after all, she says so to nobody, and is told that it is over.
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

    /// Says who hears newcomers and who answers them. Of whoever is further behind than the one who answered so far, the
    /// newcomers wait until her clock is where that one's is now.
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
        // One who was asked nothing for two minutes believes in no cookie. A caller nobody has, and none hears her answer.
        for tap in order.iter().filter(|tap| !before.contains(tap)) {
            let Some(member) = programs.member(*tap) else { continue };
            for port in &asks.ports {
                self.wire.dial(*tap, member.hardware, family.address, *port)?;
            }
        }
        programs.set_hearing(door, &order)?;
        // Whoever dialed before this has the word of the one before, who may be ahead of those who take newcomers from now on.
        if let Some(first) = before.first().filter(|first| order.first() != Some(first)) {
            self.tended().entry(family.id().to_owned()).or_default().answers_no_more(*first, Instant::now());
        }
        Ok(())
    }

    /// A daughter is there. Her clock is behind, so it is most likely her who answers newcomers from now on. Her mother's
    /// may have stood still meanwhile.
    pub async fn take_newcomers(self: &Arc<Self>, family: &Family, halves: [u32; 2]) -> Result<()> {
        if family.asks.is_none() {
            return Ok(());
        }
        // Newcomers wait for this. The others' clocks have gone on, and one of them may not answer at all.
        let seen = self.seen_of(family.members.iter().filter(|member| halves.contains(&member.tap))).await;
        let mut silent = silent(&seen);
        {
            let mut tended = self.tended();
            let tended = tended.entry(family.id().to_owned()).or_default();
            // The measures from before are of another clock.
            tended.clocks.retain(|tap, _| !halves.contains(tap));
            silent.extend(tended.silent.iter().filter(|tap| !halves.contains(tap)));
        }
        self.keep_time(family, &seen);
        self.attend(family, &silent)
    }

    /// Remembers how far behind each member's clock is: the best measure since it last stood still.
    pub fn keep_time(&self, family: &Family, seen: &BTreeMap<u32, Result<Seen>>) {
        let mut tended = self.tended();
        let clocks = &mut tended.entry(family.id().to_owned()).or_default().clocks;
        clocks.retain(|tap, _| family.members.iter().any(|member| member.tap == *tap));
        for (tap, clock) in seen.iter().filter_map(|(tap, seen)| Some((*tap, seen.as_ref().ok()?.clock?))) {
            let known = clocks.entry(tap).or_insert(clock);
            *known = better(*known, clock);
        }
    }

    /// Has newcomers ask at the ports that do. The first machine's callers so far keep her: what they once asked for,
    /// nobody knows.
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
        // Who had been answered when newcomers were halted, and said more only after she was asked, was on no list. What
        // they acknowledge would be taken for a newcomer's.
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

    /// Forgets groups nobody is in: those of a daughter who is leaving, whose next caller finds a new home for them, and
    /// others when there is hardly room for more. In a family that keeps something the new home would not have what the
    /// group's last callers left behind.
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
            // They may be in a group, and nobody can say in which.
            assert_eq!(wants("(?s).*Room: (\\w+)\r\n", &"x".repeat(MOST_WORDS + 1), ended), Wants::TooLong);
        }
        assert_ne!(number_of(b"one"), number_of(b"two"));
    }

    /// The first packet of a Minecraft player: its length, its kind, a version, the address they dialed, the port, and
    /// what they are up to. The port is no part of the name, whatever its bytes look like.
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
        // Who has come to the point does not give way to who has not.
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
        // The first of ten was lost, and she refuses the other nine. When they are said again it happens again.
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
            // She refuses at once, over and over, and hears the words again when we say so.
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
        // The first one never comes.
        for at in 1..5000 {
            coming.keep(DOOR, FLOW, &packet(100 + at, 7, b"x"), Some(100), now);
        }
        let kept = coming.callers[&FLOW].packets.len();
        assert!(kept <= 128, "{kept} packets of one caller");
        // Who types it is heard.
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
        // Her machine was paused for 70 seconds, and virtax 0.1.25 leaves that out of her clock.
        assert_eq!(better(clock(1_000, 200), clock(70_001_000, 900)), clock(70_001_000, 900));
        // Or she was copied, which takes some milliseconds.
        assert_eq!(better(clock(1_000, 200), clock(9_000, 900)), clock(9_000, 900));
        assert_eq!(better(clock(9_000, 200), clock(1_000, 900)), clock(1_000, 900), "or it was set forward");
    }

    #[test]
    fn a_member_measures_the_way_by_her_own_clock() {
        let clock = |behind, unsure| Clock { behind, unsure };
        // By the clock of the one who answered, 2.4 s behind hers, they were told 101 (and what is in the last six bits).
        // They took 75 ms to hear that and say so, and were silent for a second.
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
        // Her minute is up to two behind theirs, and they would refuse whoever she answered.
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
