// SPDX-License-Identifier: Apache-2.0
//! Groups behind one port. What a newcomer wants is in the first thing they say, and by then somebody has to have
//! answered them. That is no obstacle: a kernel that answers with SYN cookies remembers nothing of whom it answered, and
//! all members have the same secret. So every member hears a newcomer dial, one of them is heard answering, and whoever
//! has the group gets the connection from the first word on. No number in it is ever changed.
//!
//! A cookie holds the minute it was made in, by the clock of its maker. Of an earlier minute it is good, of a later one it
//! is not. A copy's clock is behind, so the one who answers has to be the one whose clock is furthest behind.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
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
use crate::programs::{ASKS, Flow, MOST_GROUPS, Programs, WAIT, mtu_of};
use crate::wire::{self, cut};

/// How much a caller may say before it is clear what they want. Nobody acknowledges it until then, and a caller says about
/// 14 KB unacknowledged.
const MOST_WORDS: usize = 8 << 10;
/// How long a caller may take for it. A cookie is good for one minute at least.
const PATIENCE: Duration = Duration::from_secs(30);
/// All that is kept of callers who have not finished, in bytes.
const MOST_KEPT: usize = 16 << 20;
/// How often a member may refuse a caller before we believe that she means it, and not only that she missed something.
const BELIEVED_AFTER: u32 = 3;
/// How large the table of a pattern may get, in bytes.
const LARGEST: usize = 4 << 20;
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
        if !ended && said.len() < MOST_WORDS && !clear() {
            return Wants::Unclear;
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
    /// How often the member has refused them.
    refused: u32,
}

impl Caller {
    /// Whether they wait for a sign that they were heard: they say again what we know. A caller may have only ten packets
    /// on their way before that, however small.
    fn waits_for_a_sign(&mut self, said: usize) -> bool {
        let again = said == std::mem::replace(&mut self.heard, said);
        again && self.known && said > 0
    }

    /// What the member hears of it. It comes in one piece, and arrives whole or not at all: she would refuse the end
    /// without the beginning. `later` is what she has to hear so that she measures the way by her own clock.
    fn packets(&self, later: Option<i64>) -> Vec<Vec<u8>> {
        let first = self.packets.iter().find(|packet| wire::words(packet).is_some_and(|(at, ..)| at == self.begins));
        let (said, ended) = self.words();
        let whole = first.and_then(|first| wire::saying(first, &said, ended));
        let heard = whole.map_or_else(|| self.packets.clone(), |whole| vec![whole]);
        let later = later.map_or(NO_TIME, |later| later as u32);
        heard.into_iter().map(|packet| wire::told_later(packet, later)).collect()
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

/// Newcomers of which groups have to wait, while a member divides.
enum Halt {
    /// All she has: it is not decided yet which go.
    Hers(u32),
    These(BTreeSet<u64>),
}

/// Newcomers on their way to the group they ask for.
#[derive(Default)]
pub struct Coming {
    callers: HashMap<Flow, Caller>,
    bytes: usize,
    /// By the door.
    halted: HashMap<u32, Halt>,
    /// From when on a member's clock is past everything that was answered before she was heard.
    ready: HashMap<u32, Instant>,
    /// Callers who dial from a port that has an entry, while its owner is asked about it.
    asked_about: BTreeSet<Flow>,
}

impl Coming {
    /// Keeps a packet. `begins` is what the caller's SYN or acknowledgement said: another connection from the same port
    /// begins elsewhere.
    fn keep(&mut self, flow: Flow, packet: &[u8], begins: Option<u32>, now: Instant) -> Option<&mut Caller> {
        let (first, ..) = wire::words(packet)?;
        // What was said before the beginning is of an earlier connection, and came late.
        if begins.is_some_and(|begins| first.wrapping_sub(begins) >= 1 << 20) {
            return None;
        }
        if begins.is_some_and(|begins| self.callers.get(&flow).is_some_and(|caller| caller.begins != begins)) {
            self.forget(&flow);
        }
        if self.bytes + packet.len() > MOST_KEPT {
            return None;
        }
        let known = begins.is_some();
        let begins = begins.unwrap_or(first);
        let packets = Vec::new();
        let fresh = || Caller {
            since: now,
            begins,
            known,
            packets,
            wants: None,
            passed_on: false,
            heard: 0,
            told: false,
            refused: 0,
        };
        let caller = self.callers.entry(flow).or_insert_with(fresh);
        if !caller.packets.iter().any(|kept| wire::place(kept) == wire::place(packet)) {
            self.bytes += packet.len();
            caller.packets.push(packet.to_vec());
        }
        Some(caller)
    }

    fn forget(&mut self, flow: &Flow) -> Option<Caller> {
        let caller = self.callers.remove(flow)?;
        self.bytes -= caller.packets.iter().map(Vec::len).sum::<usize>();
        Some(caller)
    }

    /// Whether newcomers to a group that is with `home` have to wait.
    fn waits(&self, door: u32, group: u64, home: u32, now: Instant) -> bool {
        let halted = match self.halted.get(&door) {
            Some(Halt::Hers(mother)) => home == *mother,
            Some(Halt::These(groups)) => groups.contains(&group),
            None => false,
        };
        halted || self.ready.get(&home).is_some_and(|ready| now < *ready)
    }

    /// Whether somebody is on the way to this group.
    pub fn wanted(&self, group: u64) -> bool {
        self.callers.values().any(|caller| caller.wants == Some(group))
    }
}

/// Who hears newcomers, the one who answers first: whoever is furthest behind, but for one who does `not_answer` us either.
/// The one who answers now stays while it is not certain that another is further behind.
fn in_order(family: &Family, clocks: &HashMap<u32, Clock>, not_answer: &BTreeSet<u32>, now: Option<u32>) -> Vec<u32> {
    let clock = |tap: &u32| clocks.get(tap).copied().unwrap_or(Clock { behind: i64::MIN / 2, unsure: 0 });
    let mut taps: Vec<u32> = family.members.iter().filter(|it| !it.isolated).map(|it| it.tap).collect();
    taps.sort_by_key(|tap| (not_answer.contains(tap), Reverse(clock(tap).behind), *tap));
    if let Some(at) = taps.iter().position(|tap| Some(*tap) == now && !not_answer.contains(tap)) {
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
                Some(_) => self.redials(flow, packet.to_vec()),
            };
        }
        let (mut coming, now) = (self.coming(), Instant::now());
        let Some(caller) = (match owner {
            Some(owner) if owner.is_gated() => return self.held().keep(flow, By::Caller, packet),
            // The member has their first words, or will have them before this.
            Some(owner) => {
                if coming.callers.contains_key(&flow) {
                    let caller = coming.keep(flow, packet, programs.begins(&flow), now);
                    // She has not answered. If their first words got lost at her tap, she would refuse these.
                    if let Some(caller) = caller.filter(|caller| caller.passed_on && !owner.is_live()) {
                        return self.pass_on(&programs, &flow, caller, owner.member);
                    }
                }
                drop((coming, programs));
                return self.say(&flow, By::Caller, packet);
            }
            None => coming.keep(flow, packet, programs.begins(&flow), now),
        }) else {
            return;
        };
        if caller.wants.is_none() {
            let (said, ended) = caller.words();
            caller.wants = match by.read(&said, ended) {
                Wants::Unclear => {
                    if caller.waits_for_a_sign(said.len()) {
                        self.tell(&programs, caller, door, said.len());
                    }
                    return;
                }
                Wants::None if said.is_empty() => return self.refuse(&programs, &mut coming, door, &flow),
                Wants::None => Some(0),
                Wants::Group(group) => Some(group),
            };
        }
        self.let_in(&mut programs, &mut coming, door, &flow);
    }

    /// Passes on what a caller has said to the member who has their group. Whoever names none is the first machine's.
    fn let_in(&self, programs: &mut Programs, coming: &mut Coming, door: u32, flow: &Flow) -> bool {
        let Some((caller, group)) = coming.callers.get(flow).and_then(|it| Some((it, it.wants?))) else { return false };
        if caller.passed_on {
            return false;
        }
        let known = if group == 0 { Some(door) } else { programs.home_of(door, group) };
        let home = known.unwrap_or_else(|| programs.emptiest(door));
        if coming.waits(door, group, home, Instant::now()) {
            return false;
        }
        let (home, group) = match known {
            Some(home) => (home, group),
            None => match programs.give_group(door, group, home) {
                Ok(()) => (home, group),
                // Too many groups. This one is where every group is that nobody wrote down.
                Err(_) => (door, 0),
            },
        };
        if programs.member(home).is_none() || mtu_of(home).is_none() {
            return false;
        }
        match programs.let_in(flow, home, group) {
            Ok(true) => {}
            // The table is full. They say it again.
            Ok(false) => {
                coming.forget(flow);
                self.turned_away.fetch_add(1, Ordering::Relaxed);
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

    fn pass_on(&self, programs: &Programs, flow: &Flow, caller: &Caller, to: u32) {
        let Some((she, mtu)) = programs.member(to).zip(mtu_of(to)) else { return };
        let answered = programs.hearing(she.door).first().copied().unwrap_or(she.door);
        let clocks = {
            let tended = self.tended();
            let clock = |tap| tended.values().find_map(|tended| tended.clocks.get(&tap).copied());
            // Nothing is unsure about one clock.
            if to == answered { Some((SAME, SAME)) } else { clock(answered).zip(clock(to)) }
        };
        let later =
            clocks.zip(programs.dialed_ago(flow)).map(|((answered, hers), (ago, way))| later(answered, hers, ago, way));
        for frame in caller.packets(later).iter().flat_map(|packet| cut(packet, she.hardware, mtu)) {
            if let Err(error) = self.wire.say(to, she.hardware, &frame) {
                println!("a newcomer's words are lost: {error}");
            }
        }
    }

    /// A member refuses a caller whose first words we have passed on. If they are long, the beginning may have got lost
    /// on the way into her. So she hears them again a few times, and the caller hears of it only after that.
    pub fn refused(&self, flow: &Flow, member: u32) {
        let (mut programs, mut coming) = (self.programs(), self.coming());
        if !programs.owner(flow).is_some_and(|owner| owner.is_coming_to(member)) {
            return;
        }
        if let Some(caller) = coming.callers.get_mut(flow).filter(|caller| caller.refused < BELIEVED_AFTER) {
            caller.refused += 1;
            return self.pass_on(&programs, flow, caller, member);
        }
        // Of whom we know no words, they say them again.
        let door = programs.member(member).map_or(member, |she| she.door);
        match programs.forget(flow) {
            Ok(()) => self.refuse(&programs, &mut coming, door, flow),
            Err(error) => println!("a caller waits for a member who does not want them: {error:#}"),
        }
    }

    /// Tells a caller that we have heard this much, in the first machine's name: nobody has the connection yet.
    fn tell(&self, programs: &Programs, caller: &mut Caller, door: u32, said: usize) {
        let first = programs.member(door).zip(caller.packets.last());
        let heard = caller.begins.wrapping_add(said as u32);
        let Some(frame) = first.and_then(|(first, last)| wire::heard(last, first.hardware, heard)) else { return };
        match programs.utter(door, &frame) {
            Ok(()) => caller.told = true,
            Err(error) => println!("a caller does not hear that we have heard them: {error:#}"),
        }
    }

    /// Lets in whoever had to wait and need not any more.
    pub fn let_all_in(&self, family: &Family) {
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
    /// other, or its owner still has it, and tells them so.
    fn redials(self: &Arc<Self>, flow: Flow, packet: Vec<u8>) {
        if !self.coming().asked_about.insert(flow) {
            return;
        }
        let daemon = self.clone();
        tokio::spawn(async move {
            let seen = daemon.programs().owner(&flow);
            let machine = |family: &Family| {
                family.members.iter().find(|it| Some(it.tap) == seen.map(|it| it.member)).map(|it| it.machine.clone())
            };
            let there = match daemon.family_at(flow.at.into(), machine).flatten() {
                Some(machine) => daemon.cluster.seen(&machine).await.ok(),
                None => None,
            };
            let has = |it: &Seen| it.live.iter().chain(&it.passing).any(|it| Flow::from(*it) == flow);
            let over = there.as_ref().map(|there| !has(there));
            let door = daemon.door_at(flow.at.into());
            let mut programs = daemon.programs();
            daemon.coming().asked_about.remove(&flow);
            let (Some(over), Some(door)) = (over, door) else { return };
            if seen.is_none_or(|seen| programs.owner(&flow) != Some(seen) || seen.is_gated()) {
                return;
            }
            if !over {
                drop(programs);
                return daemon.say(&flow, By::Caller, &packet);
            }
            daemon.coming().forget(&flow);
            match programs.forget(&flow) {
                Ok(()) => daemon.to_everybody(&mut programs, door, &flow, &packet),
                Err(error) => println!("the entry of a closed connection stays: {error:#}"),
            }
        });
    }

    /// Hangs up on a caller nobody has, as the one who answered them would.
    fn refuse(&self, programs: &Programs, coming: &mut Coming, door: u32, flow: &Flow) {
        let Some(caller) = coming.forget(flow) else { return };
        let answered = programs.hearing(door).first().and_then(|tap| Some((*tap, programs.member(*tap)?.hardware)));
        if let (Some((tap, hardware)), Some(last)) = (answered, caller.packets.last())
            && let Some(frame) = wire::refusal(last, hardware)
            && let Err(error) = programs.utter(tap, &frame)
        {
            println!("a caller waits for an answer that does not come: {error:#}");
        }
    }

    /// Forgets the words of those who are connected, and refuses those who never came to an end.
    pub fn tidy_up(&self) {
        let doors: HashMap<[u8; 4], u32> =
            self.families().iter().map(|family| (family.address.octets(), family.door())).collect();
        let (programs, mut coming, now) = (self.programs(), self.coming(), Instant::now());
        coming.ready.retain(|_, ready| now < *ready);
        let old = |caller: &Caller| now.duration_since(caller.since) > PATIENCE;
        let connected: Vec<Flow> = coming
            .callers
            .iter()
            .filter(|(flow, it)| it.passed_on && (old(it) || programs.owner(flow).is_none_or(|owner| owner.is_live())))
            .map(|(flow, _)| *flow)
            .collect();
        for flow in connected {
            coming.forget(&flow);
        }
        // They do not say it again themselves.
        for (flow, caller) in coming.callers.iter().filter(|(_, it)| it.passed_on && it.told) {
            let Some(owner) = programs.owner(flow).filter(|owner| !owner.is_gated()) else { continue };
            self.pass_on(&programs, flow, caller, owner.member);
        }
        let silent: Vec<Flow> = coming.callers.iter().filter(|(_, it)| old(it)).map(|(flow, _)| *flow).collect();
        for flow in silent {
            match doors.get(&flow.at) {
                Some(door) => self.refuse(&programs, &mut coming, *door, &flow),
                None => drop(coming.forget(&flow)),
            }
        }
    }

    /// Newcomers to the groups of this member wait from here on.
    pub fn halt_hers(&self, family: &Family, mother: u32) {
        if family.asks.is_some() {
            self.coming().halted.insert(family.door(), Halt::Hers(mother));
        }
    }

    /// Only those to these groups do.
    pub fn halt_these(&self, family: &Family, groups: &[u64]) {
        if family.asks.is_some() {
            self.coming().halted.insert(family.door(), Halt::These(groups.iter().copied().collect()));
        }
    }

    /// Nobody has to wait any more.
    pub fn halt_nobody(&self, family: &Family) {
        if family.asks.is_some() {
            self.coming().halted.remove(&family.door());
            self.let_all_in(family);
        }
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

    /// Says who hears newcomers and who answers them. Of whoever is further behind than the one who answered so far, the
    /// newcomers wait until her clock is where that one's is now.
    pub fn attend(self: &Arc<Self>, family: &Family, not_answer: &BTreeSet<u32>) -> Result<()> {
        let Some(asks) = &family.asks else { return Ok(()) };
        let door = family.door();
        let clocks = self.tended().entry(family.id().to_owned()).or_default().clocks.clone();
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
        let now = Instant::now();
        let mut last = Duration::ZERO;
        if before.first() != order.first()
            && let Some(answered) = before.first().and_then(|tap| clocks.get(tap))
        {
            let mut coming = self.coming();
            for (tap, clock) in order.iter().filter_map(|tap| Some((tap, clocks.get(tap)?))) {
                let behind = clock.behind - answered.behind + clock.unsure + answered.unsure;
                if let Some(behind) = u64::try_from(behind).ok().filter(|_| clock.behind > answered.behind) {
                    let behind = Duration::from_micros(behind) + MARGIN;
                    coming.ready.insert(*tap, now + behind);
                    last = last.max(behind);
                }
            }
        }
        if !last.is_zero() {
            let (daemon, id) = (self.clone(), family.id().to_owned());
            tokio::spawn(async move {
                // Whoever is ready earlier is let in with whatever they or others say next.
                tokio::time::sleep(last).await;
                if let Ok(family) = daemon.family_of(&id) {
                    daemon.let_all_in(&family);
                }
            });
        }
        Ok(())
    }

    /// A daughter is there. Her clock is behind, so it is most likely her who answers newcomers from now on. Her mother's
    /// may have stood still meanwhile.
    pub async fn take_newcomers(self: &Arc<Self>, family: &Family) -> Result<()> {
        if family.asks.is_none() {
            return Ok(());
        }
        let seen = self.seen(family).await;
        // The measures from before are of another clock.
        self.tended().entry(family.id().to_owned()).or_default().clocks.clear();
        self.keep_time(family, &seen);
        self.attend(family, &silent(&seen))
    }

    /// Remembers how far behind each member's clock is: the best measure so far.
    pub fn keep_time(&self, family: &Family, seen: &BTreeMap<u32, Result<Seen>>) {
        let mut tended = self.tended();
        let clocks = &mut tended.entry(family.id().to_owned()).or_default().clocks;
        clocks.retain(|tap, _| family.members.iter().any(|member| member.tap == *tap));
        for (tap, clock) in seen.iter().filter_map(|(tap, seen)| Some((*tap, seen.as_ref().ok()?.clock?))) {
            let known = clocks.entry(tap).or_insert(clock);
            known.unsure += DRIFT;
            if clock.unsure <= known.unsure {
                *known = clock;
            }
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
        Ok(())
    }

    /// Forgets groups nobody is in: those of a daughter who is leaving, whose next caller finds a new home for them, and
    /// others when there is hardly room for more.
    pub fn forget_groups(&self, family: &Family) -> Result<()> {
        let mut programs = self.programs();
        let pinned = |group| family.asks.as_ref().is_some_and(|asks| asks.pins(group));
        let groups: Vec<_> = programs.groups_at(family.door()).into_iter().filter(|(it, _)| !pinned(*it)).collect();
        let leaving: BTreeSet<u32> = family.members.iter().filter(|it| it.leaving).map(|it| it.tap).collect();
        let crowded = groups.len() > MOST_GROUPS / 4 * 3;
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
        assert_eq!(wants("(?s).*Room: (\\w+)\r\n", &"x".repeat(MOST_WORDS), false), Wants::None, "too long");
        assert_ne!(number_of(b"one"), number_of(b"two"));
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
            let caller = coming.keep(FLOW, &packet(begins.wrapping_add(at), 7, words.as_bytes()), Some(begins), now);
            String::from_utf8(caller.unwrap().words().0).unwrap()
        };
        assert_eq!(heard(6, "oom/one "), "", "the second packet came first");
        assert_eq!(heard(0, "GET "), "GET ");
        assert_eq!(heard(0, "GET /r"), "GET /room/one ", "said again, with more");
        assert_eq!(heard(6, "oom/one "), "GET /room/one ");
        let bytes: usize = coming.callers[&FLOW].packets.iter().map(Vec::len).sum();
        assert_eq!(coming.bytes, bytes);
        coming.forget(&FLOW);
        assert_eq!(coming.bytes, 0);
    }

    #[test]
    fn who_repeats_themselves_waits_for_a_sign() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        let mut waits = |at: u32, words: &str, begins| {
            let caller = coming.keep(FLOW, &packet(100 + at, 7, words.as_bytes()), begins, now).unwrap();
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
            let caller = coming.keep(FLOW, &packet(105, 7, b"oom"), None, now).unwrap();
            let said = caller.words().0.len();
            caller.waits_for_a_sign(said)
        };
        assert!(!unknown() && !unknown(), "there may be something before it that nobody heard");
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
            coming.keep(FLOW, &timed(&packet(100 + at, 7, words), 9, 0x65), Some(100), now);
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
        coming.keep(FLOW, &packet(100, 7, b"GET /ro"), Some(100), now);
        let caller = coming.keep(FLOW, &packet(9000, 7, b"GET /room/two "), Some(9000), now).unwrap();
        assert_eq!(caller.words().0, b"GET /room/two ");
        let lost = coming.keep(Flow { caller_port: [1, 1], ..FLOW }, &packet(500, 7, b"GET "), None, now).unwrap();
        assert_eq!(lost.words().0, b"GET ", "nobody saw where they begin");
        let late =
            |coming: &mut Coming, at, begins| coming.keep(FLOW, &packet(at, 7, b"late"), Some(begins), now).is_some();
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
    fn newcomers_wait_for_a_group_that_moves_and_for_a_clock() {
        let (mut coming, now) = (Coming::default(), Instant::now());
        assert!(!coming.waits(DOOR, 5, DOOR, now));
        coming.halted.insert(DOOR, Halt::Hers(DOOR));
        assert!(coming.waits(DOOR, 5, DOOR, now) && !coming.waits(DOOR, 6, DAUGHTER, now));
        coming.halted.insert(DOOR, Halt::These([5].into()));
        assert!(coming.waits(DOOR, 5, DAUGHTER, now) && !coming.waits(DOOR, 6, DOOR, now));
        coming.halted.clear();
        coming.ready.insert(DAUGHTER, now + MARGIN);
        assert!(coming.waits(DOOR, 5, DAUGHTER, now) && !coming.waits(DOOR, 5, DAUGHTER, now + MARGIN));
    }
}
