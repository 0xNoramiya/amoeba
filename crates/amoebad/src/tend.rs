// SPDX-License-Identifier: Apache-2.0
//! The upkeep of a family between divisions: entries of closed connections are forgotten, newcomers spread, daughters
//! that are leaving removed, and watched members divided when they are busy.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use newborn::sockets::{Clock, Seen, processes};
use serde_json::Value;
use tokio::task::JoinSet;
use virtax::Phase;

use crate::asks::silent;
use crate::daemon::{Daemon, UPKEEP};
use crate::divide::Who;
use crate::family::{Family, Member, Watch, can_part};
use crate::programs::{ASKS, Flow, Home, Owner, name_of, tap_of};

/// How long a watched family is left alone after one of its divisions failed. The pause doubles with each further
/// failure, up to the longest: the cause often persists, as with a slow disk, and an attempt can cost the family
/// something.
const AFTER_A_FAILURE: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(16 * 60);

/// How long a machine must have been without a connection before its entry is forgotten. A busy machine learns of a new
/// one late: a SYN was seen to wait 150 ms, and forgetting the entry then cuts the connection off as it opens.
const LINGER: Duration = Duration::from_secs(2);

/// No SYN cookie is accepted for longer.
const COOKIE: Duration = Duration::from_secs(120);

/// What the daemon remembers of a family from one look to the next. A restart may lose it.
#[derive(Default)]
pub struct Tended {
    missing: Missing,
    processors: HashMap<u32, Processors>,
    /// Each member's load, by its tap: percent of its processors since the last look.
    pub loads: HashMap<u32, f64>,
    /// Each member's callers, by its tap.
    pub callers: HashMap<u32, Vec<Flow>>,
    /// The group each caller has asked for. Callers that asked for none are not in it.
    pub asked: HashMap<Flow, u64>,
    /// How far each member's clock is behind ours, by its tap.
    pub clocks: HashMap<u32, Clock>,
    /// Members whose clock is too far behind the others' to get newcomers.
    pub left: BTreeSet<u32>,
    /// When the member that answers newcomers changed, and the tap of the one before. The oldest change first.
    answered: Vec<(Instant, u32)>,
    /// Members that did not answer at the last look.
    pub silent: BTreeSet<u32>,
    /// Connections that were behind a gate at the last look.
    shut: Vec<Flow>,
    judge: Judge,
    /// How many wishes of the watch have failed in a row. In practice these are divisions.
    failures: u32,
    /// The last message, so that it is printed once and not at every look.
    said: String,
}

impl Tended {
    /// Makes the watch leave the family alone, and returns for how long.
    fn failed(&mut self, now: Instant) -> Duration {
        let pause = (AFTER_A_FAILURE * 2u32.pow(self.failures.min(10))).min(LONGEST);
        self.failures += 1;
        self.judge.not_before = Some(now + pause);
        pause
    }

    pub fn begin_anew(&mut self) {
        (self.failures, self.judge.not_before) = (0, None);
    }

    pub fn answers_no_more(&mut self, tap: u32, now: Instant) {
        self.answered.retain(|(changed, _)| now.duration_since(*changed) < COOKIE);
        self.answered.push((now, tap));
    }

    /// The tap of the member that answered a caller whose SYN came so long `ago`, if another member answers by now. If
    /// `ago` is not known, the SYN may have come before any change.
    pub fn answered_before(&self, ago: Option<Duration>, now: Instant) -> Option<u32> {
        let was = |changed: Instant| ago.is_none_or(|ago| now.duration_since(changed) < ago);
        self.answered.iter().find(|(changed, _)| was(*changed)).map(|(_, tap)| *tap)
    }
}

/// Entries whose machine did not know the connection at the last look, and since when. An entry has the time of its
/// caller's SYN: another connection from the same port is another entry.
#[derive(Debug, Default)]
struct Missing(BTreeMap<(Flow, Owner), Instant>);

impl Missing {
    /// Takes what was missing at one look, and returns what is closed. The machines were asked at `asked`, and the
    /// entries read after that, at `read`. So an entry can be of a connection that is newer than the answer.
    fn closed(&mut self, missing: BTreeSet<(Flow, Owner)>, asked: Instant, read: Instant) -> Vec<(Flow, Owner)> {
        self.0.retain(|entry, _| missing.contains(entry));
        for entry in missing {
            self.0.entry(entry).or_insert(read);
        }
        let closed = self.0.extract_if(.., |_, since| asked.saturating_duration_since(*since) >= LINGER);
        closed.map(|(entry, _)| entry).collect()
    }
}

/// A family, the answers of its members, and one `Look` for each.
type Looked = (Family, BTreeMap<u32, Result<Seen>>, Vec<Look>);

/// The processors of a member, and what it had used of them at the last look.
struct Processors {
    count: u32,
    vmm: i32,
    used: Duration,
    at: Instant,
}

/// One member at one look.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub tap: u32,
    pub callers: usize,
    /// Whether at least two of the callers can go to different members.
    pub can_part: bool,
    pub load: Option<f64>,
    pub leaving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Divide(u32),
    Retire(u32),
    /// The member was about to leave, and is needed after all.
    Keep(u32),
}

/// Since when members have been busy, and the family idle.
#[derive(Debug, Default)]
pub struct Judge {
    busy: HashMap<u32, Instant>,
    idle: Option<Instant>,
    not_before: Option<Instant>,
}

impl Judge {
    /// What a watched family should do now. Every wish resets the judge, because a division shows in the load only
    /// later. No member of a stateful family is retired.
    pub fn wish(&mut self, watch: &Watch, now: Instant, door: u32, stateful: bool, looks: &[Look]) -> Option<Wish> {
        if self.not_before.is_some_and(|then| now < then) {
            return None;
        }
        let lasted = |since: &Instant| now.duration_since(*since) >= Duration::from_secs(watch.seconds);
        let above = |look: &&Look| look.load.is_some_and(|load| load > watch.above.into());
        self.busy.retain(|tap, _| looks.iter().filter(above).any(|look| look.tap == *tap));
        for look in looks.iter().filter(above) {
            self.busy.entry(look.tap).or_insert(now);
        }
        let leaving = looks.iter().find(|look| look.leaving);
        let staying: Vec<&Look> = looks.iter().filter(|look| !look.leaving).collect();
        // The others could do all the work and stay below the limit.
        let work: Option<f64> = staying.iter().map(|look| look.load).sum();
        let easy = !stateful
            && leaving.is_none()
            && staying.len() > 1
            && work.is_some_and(|work| work / ((staying.len() - 1) as f64) < watch.below.into());
        self.idle = easy.then(|| self.idle.unwrap_or(now));

        let load = |look: &&&Look| look.load.unwrap_or_default();
        // One caller cannot be halved, nor can one group.
        let busiest = staying
            .iter()
            .filter(|look| look.can_part && self.busy.get(&look.tap).is_some_and(lasted))
            .max_by(|one, other| load(one).total_cmp(&load(other)));
        let wish = match (busiest, leaving) {
            (Some(_), Some(leaving)) => Some(Wish::Keep(leaving.tap)),
            (Some(busiest), None) if looks.len() < watch.at_most => Some(Wish::Divide(busiest.tap)),
            _ if self.idle.as_ref().is_some_and(lasted) => {
                let daughters = staying.iter().filter(|look| look.tap != door);
                daughters.min_by_key(|look| look.callers).map(|look| Wish::Retire(look.tap))
            }
            _ => None,
        };
        if wish.is_some() {
            *self = Self::default();
        }
        wish
    }
}

/// The process that runs the machine behind `tap`: the one that has the tap open.
fn vmm_of(tap: u32) -> Option<i32> {
    let line = format!("iff:\t{}", name_of(tap)?);
    let has_it = |pid: &i32| {
        let files = fs::read_dir(format!("/proc/{pid}/fdinfo")).into_iter().flatten().flatten();
        is_vmm(*pid)
            && files.filter_map(|file| fs::read_to_string(file.path()).ok()).any(|it| it.lines().any(|it| it == line))
    };
    processes("/proc".as_ref()).ok()?.into_iter().find(has_it)
}

fn is_vmm(pid: i32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|name| name.trim_end() == "virtax-vmm")
}

/// The processor time in the text of a `/proc/PID/stat`, in ticks.
fn ticks(stat: &str) -> Option<u64> {
    // The name of the process comes first, in parentheses, and may contain anything.
    let mut words = stat.rsplit_once(") ")?.1.split(' ').skip(11);
    Some(words.next()?.parse::<u64>().ok()? + words.next()?.parse::<u64>().ok()?)
}

fn used(vmm: i32) -> Option<Duration> {
    // SAFETY: a call without pointers.
    let a_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let ticks = ticks(&fs::read_to_string(format!("/proc/{vmm}/stat")).ok()?)?;
    Some(Duration::from_secs_f64(ticks as f64 / a_second))
}

/// How often the daemon checks whether a tap has come or gone.
const STIRS: Duration = Duration::from_millis(5);

fn stirs(member: &Member, door: u32) -> bool {
    if member.asleep {
        return tap_of(member.address).is_ok_and(|tap| tap != member.tap);
    }
    member.tap == door && name_of(door).is_none()
}

impl Daemon {
    /// Does the upkeep of a family once. The task that calls this has to hold the family's turn.
    pub async fn tend(self: &Arc<Self>, id: &str) -> Result<Option<Wish>> {
        let Some((family, seen, looks)) = self.look(id).await? else { return Ok(None) };
        // No division is under way, or it would have the turn.
        let shut = self.tended().get_mut(id).map(|it| std::mem::take(&mut it.shut)).unwrap_or_default();
        self.lift_what_is_left(&family, &shut)?;
        if let Some(asks) = &family.asks {
            self.keep_time(&family, &seen);
            let asked = |port| self.programs().newcomers(family.door(), port) == Some(ASKS);
            if !asks.ports.iter().all(|port| asked(*port)) {
                self.begin_to_ask(&family).await?;
            }
            let silent = silent(&seen);
            self.tended().entry(id.to_owned()).or_default().silent.clone_from(&silent);
            self.attend(&family, &silent)?;
            self.forget_groups(&family)?;
            self.keep_from_the_paused(&family, &silent).await?;
        }
        self.rehome(&family, &looks)?;
        let family = self.family_of(id)?;
        for member in family.members.iter().filter(|member| member.leaving) {
            let entries = self.programs().owned()?.values().filter(|owner| owner.member == member.tap).count();
            if entries == 0 && seen[&member.tap].is_ok() && family.groups_of(member.tap).is_empty() {
                self.part(&family, &member.machine).await?;
                return Ok(None);
            }
        }
        let loads = self.loads(&family).await?;
        // An isolated member takes no part in the work.
        let works = |look: &Look| family.members.iter().any(|it| it.tap == look.tap && !it.isolated);
        let looks = looks.into_iter().filter(works);
        let looks: Vec<Look> = looks.map(|look| Look { load: loads.get(&look.tap).copied(), ..look }).collect();
        let mut tended = self.tended();
        let tended = tended.entry(id.to_owned()).or_default();
        tended.loads = loads;
        let judge = &mut tended.judge;
        let wish = |watch| judge.wish(watch, Instant::now(), family.door(), family.stateful, &looks);
        Ok(family.watch.as_ref().and_then(wish))
    }

    /// A paused member gets no newcomers. It keeps its tap, and the packets that wait there are the first it receives
    /// when it continues. Its clock has stood still until then, and nobody knows for how long: a caller that it takes
    /// over from the member that answered the SYN receives nothing from it until its clock has passed that moment. So
    /// newcomers wait here, and its clock is measured first.
    async fn keep_from_the_paused(self: &Arc<Self>, family: &Family, silent: &BTreeSet<u32>) -> Result<()> {
        for member in family.members.iter().filter(|member| !member.asleep) {
            let (is_silent, was_paused) = (silent.contains(&member.tap), self.coming().is_paused(member.tap));
            if is_silent && !was_paused {
                let machine = self.cluster.look_up(&member.machine).await?;
                if machine.is_some_and(|machine| machine.phase == Phase::Paused) {
                    println!("{} is paused, and newcomers wait until she goes on", member.machine);
                    self.coming().pauses(member.tap);
                    self.take_back(member.tap);
                }
            } else if !is_silent && was_paused {
                println!("{} goes on", member.machine);
                let taken = self.take_newcomers(family, [member.tap; 2]).await;
                self.coming().goes_on(member.tap);
                self.let_all_in(family);
                taken?;
            }
        }
        Ok(())
    }

    /// The part of the upkeep that cannot wait: which members are gone, which connections are closed, and which member
    /// gets the next newcomer. `None` when the family no longer exists.
    async fn look(self: &Arc<Self>, id: &str) -> Result<Option<Looked>> {
        self.look_after(&self.family_of(id)?).await?;
        // The first machine may have been among those that are gone.
        let Ok(family) = self.family_of(id) else { return Ok(None) };
        self.tell_of_the_gone(&family);
        let asked = Instant::now();
        let seen = self.seen(&family).await;
        let looks = self.keep_up(&family, &seen, asked)?;
        Ok(Some((family, seen, looks)))
    }

    /// Does `work` for a family whose turn is held, and `look` every `UPKEEP` meanwhile.
    pub async fn beside<T>(self: &Arc<Self>, id: &str, work: impl Future<Output = T>) -> T {
        let looking = async {
            loop {
                tokio::time::sleep(UPKEEP).await;
                if let Err(error) = self.look(id).await {
                    self.say_once(id, format!("looking after {id}: {error:#}"));
                }
            }
        };
        tokio::select! {
            done = work => done,
            () = looking => unreachable!("it has no end"),
        }
    }

    /// The connections of every member, or why it did not answer.
    pub async fn seen(&self, family: &Family) -> BTreeMap<u32, Result<Seen>> {
        self.seen_of(&family.members).await
    }

    pub async fn seen_of(&self, members: impl IntoIterator<Item = &Member>) -> BTreeMap<u32, Result<Seen>> {
        let mut asked = JoinSet::new();
        for member in members {
            let (cluster, machine, tap) = (self.cluster.clone(), member.machine.clone(), member.tap);
            // A member that hibernates does not answer, and waiting for it would hold the family's turn.
            let gone = async move {
                while name_of(tap).is_some() {
                    tokio::time::sleep(STIRS).await;
                }
            };
            asked.spawn(async move {
                let seen = tokio::select! {
                    seen = cluster.seen(&machine) => seen,
                    () = gone => Err(anyhow!("{machine} has no tap")),
                };
                (tap, seen)
            });
        }
        asked.join_all().await.into_iter().collect()
    }

    /// Forgets closed connections, and spreads newcomers over the members that answered.
    fn keep_up(&self, family: &Family, seen: &BTreeMap<u32, Result<Seen>>, asked: Instant) -> Result<Vec<Look>> {
        let mut programs = self.programs();
        let here = family.address.octets();
        let (mut missing, mut looks, mut theirs) = (BTreeSet::new(), Vec::new(), HashMap::new());
        let owned = programs.owned()?;
        let read = Instant::now();
        // Their first words are still sent again and again: the member may only be too busy to take the connection.
        let insists: HashSet<Flow> = {
            let coming = self.coming();
            let new = owned.iter().filter(|(_, owner)| !owner.is_live() && !owner.is_gated());
            new.map(|(flow, _)| *flow).filter(|flow| coming.insists(flow)).collect()
        };
        for member in &family.members {
            let Ok(seen) = &seen[&member.tap] else {
                let leaving = member.leaving;
                looks.push(Look { tap: member.tap, callers: usize::MAX, can_part: true, load: None, leaving });
                continue;
            };
            let there: BTreeSet<Flow> = seen.live.iter().chain(&seen.passing).map(|socket| (*socket).into()).collect();
            let hers = owned.iter().filter(|(flow, owner)| owner.member == member.tap && flow.at == here);
            missing.extend(
                hers.filter(|(flow, owner)| !owner.is_gated() && !there.contains(flow) && !insists.contains(flow))
                    .map(|(flow, owner)| (*flow, *owner)),
            );
            let live = seen.live.iter().map(|socket| (socket, Flow::from(*socket)));
            let hers = live.filter(|(it, flow)| family.is_caller(member.tap, it, owned.get(flow).copied()));
            let callers: Vec<Flow> = hers.map(|(_, flow)| flow).collect();
            let belong = callers.iter().map(|flow| family.belongs(flow, owned.get(flow).copied()));
            let (can_part, leaving) = (can_part(belong), member.leaving);
            looks.push(Look { tap: member.tap, callers: callers.len(), can_part, load: None, leaving });
            theirs.insert(member.tap, callers);
        }
        let mut tended = self.tended();
        let tended = tended.entry(family.id().to_owned()).or_default();
        // A member that did not answer keeps the callers it had.
        for member in &family.members {
            if let (false, Some(before)) = (theirs.contains_key(&member.tap), tended.callers.remove(&member.tap)) {
                theirs.insert(member.tap, before);
            }
        }
        let group = |flow: &Flow| owned.get(flow).map(|owner| (*flow, owner.group)).filter(|(_, group)| *group != 0);
        tended.asked = theirs.values().flatten().filter_map(group).collect();
        tended.shut =
            owned.iter().filter(|(flow, it)| flow.at == here && it.is_gated()).map(|(flow, _)| *flow).collect();
        tended.callers = theirs;
        for (flow, owner) in tended.missing.closed(missing, asked, read) {
            programs.forget_closed(&flow, owner)?;
        }
        // These were given to a daughter at the moment it was taken out.
        let known: BTreeSet<u32> = family.members.iter().map(|member| member.tap).collect();
        for (flow, _) in owned.iter().filter(|(flow, owner)| flow.at == here && !known.contains(&owner.member)) {
            programs.forget(flow)?;
        }
        let apart: BTreeSet<u32> = family.members.iter().filter(|it| it.isolated).map(|it| it.tap).collect();
        let takes = |it: &&Look| !it.leaving && !apart.contains(&it.tap) && !tended.left.contains(&it.tap);
        let answered = looks.iter().filter(takes).filter(|it| it.callers != usize::MAX);
        let mut homes: Vec<Home> =
            answered.map(|look| Home { tap: look.tap, callers: look.callers.try_into().unwrap_or(u32::MAX) }).collect();
        if homes.is_empty() {
            // As if there were no family: the first machine takes them.
            homes.push(Home { tap: family.door(), callers: 0 });
        }
        programs.set_homes(family.door(), homes)?;
        Ok(looks)
    }

    /// Percent of its processors that each member used since the last look.
    async fn loads(&self, family: &Family) -> Result<HashMap<u32, f64>> {
        let mut before = std::mem::take(&mut self.tended().entry(family.id().to_owned()).or_default().processors);
        let (mut now, mut loads) = (HashMap::new(), HashMap::new());
        for member in family.members.iter().filter(|member| !member.asleep) {
            let mut it = match before.remove(&member.tap) {
                Some(it) => it,
                None => {
                    let count = self.cluster.machine(&member.machine).await?.shape.cpus.max(1);
                    let vmm =
                        vmm_of(member.tap).with_context(|| format!("no process has the tap of {}", member.machine))?;
                    Processors { count, vmm, used: Duration::ZERO, at: Instant::now() }
                }
            };
            let (at, Some(used)) = (Instant::now(), used(it.vmm)) else { continue };
            if !it.used.is_zero() {
                let share = used.saturating_sub(it.used).as_secs_f64() / at.duration_since(it.at).as_secs_f64();
                loads.insert(member.tap, 100.0 * share / f64::from(it.count));
            }
            (it.used, it.at) = (used, at);
            now.insert(member.tap, it);
        }
        self.tended().entry(family.id().to_owned()).or_default().processors = now;
        Ok(loads)
    }

    /// Removes a daughter that has no callers left. It stays recorded until virtax has removed it, so that a failure is
    /// tried again. Our programs are at its tap for as long as it runs.
    async fn part(&self, family: &Family, machine: &str) -> Result<()> {
        let member = family.member(machine).context("she is no member any more")?;
        self.cluster.destroy(machine).await?;
        self.programs().dismiss(member.tap)?;
        self.change(family.id(), |family| family.take_out(machine))?;
        println!("{machine} is retired");
        self.dish.tell("retired", machine, Value::Null);
        Ok(())
    }

    /// Does the upkeep of every family whose turn is free, each in its own task: one that is stuck delays no other.
    pub fn tend_all(self: &Arc<Self>) {
        if let Err(error) = self.forget_taps(|tap| name_of(tap).is_none()) {
            println!("taps that are gone: {error:#}");
        }
        self.tidy_up();
        for id in self.ids() {
            let Ok(turn) = self.turn_of(&id) else { continue };
            let Ok(turn) = turn.try_lock_owned() else { continue };
            let daemon = self.clone();
            tokio::spawn(async move {
                let done = daemon.tend(&id).await;
                drop(turn);
                let wish = match done {
                    Ok(wish) => {
                        daemon.say_once(&id, String::new());
                        wish
                    }
                    Err(error) => {
                        daemon.say_once(&id, format!("looking after {id}: {error:#}"));
                        None
                    }
                };
                let Some(wish) = wish else { return };
                let done = daemon.fulfil(&id, wish).await;
                let mut tended = daemon.tended();
                let tended = tended.entry(id.clone()).or_default();
                match done {
                    Ok(()) => tended.failures = 0,
                    Err(error) => println!("{id} is left alone for {:?}: {error:#}", tended.failed(Instant::now())),
                }
            });
        }
    }

    /// Waits for the first machine's tap to go, and for a member that hibernates to be woken, and looks after them at
    /// once. The upkeep would do it too, but the packets of all callers arrive at the first machine's tap. Until our
    /// programs are at its new tap, it receives those of its daughters' callers and refuses them.
    pub async fn wait_for_the_woken(self: Arc<Self>) {
        loop {
            tokio::time::sleep(STIRS).await;
            for family in self.families() {
                let door = family.door();
                if !family.members.iter().any(|member| stirs(member, door)) {
                    continue;
                }
                let Ok(turn) = self.turn_of(family.id()) else { continue };
                let _turn = turn.lock().await;
                let Ok(family) = self.family_of(family.id()) else { continue };
                if let Err(error) = self.look_after(&family).await {
                    self.say_once(family.id(), format!("looking after {}: {error:#}", family.id()));
                    tokio::time::sleep(UPKEEP).await;
                }
            }
        }
    }

    pub fn say_once(&self, id: &str, what: String) {
        let mut tended = self.tended();
        let said = &mut tended.entry(id.to_owned()).or_default().said;
        if *said != what {
            if !what.is_empty() {
                println!("{what}");
            }
            *said = what;
        }
    }

    async fn fulfil(self: &Arc<Self>, id: &str, wish: Wish) -> Result<()> {
        let family = self.family_of(id)?;
        let machine = |tap| {
            let member = family.members.iter().find(|member| member.tap == tap);
            member.map(|member| member.machine.as_str()).context("she is gone")
        };
        match wish {
            Wish::Divide(tap) => {
                println!("{} is busy", machine(tap)?);
                self.divide(machine(tap)?, &Who::Half, None).await.map(drop)
            }
            Wish::Retire(tap) => {
                println!(
                    "there is little to do: {} takes no newcomers and goes when her last caller has",
                    machine(tap)?
                );
                self.leave(id, machine(tap)?, true)
            }
            Wish::Keep(tap) => {
                println!("{} was about to go, and is needed after all", machine(tap)?);
                self.leave(id, machine(tap)?, false)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOOR: u32 = 3;
    const WATCH: Watch = Watch { above: 85, below: 30, seconds: 5, at_most: 3 };

    fn look(tap: u32, callers: usize, load: f64) -> Look {
        Look { tap, callers, can_part: callers > 1, load: Some(load), leaving: false }
    }

    /// The first wish of a family that looks the same for `seconds`, and when it came.
    fn wish(judge: &mut Judge, start: Instant, seconds: u64, looks: &[Look]) -> Option<(u64, Wish)> {
        (0..=seconds).find_map(|second| {
            Some((second, judge.wish(&WATCH, start + Duration::from_secs(second), DOOR, false, looks)?))
        })
    }

    #[test]
    fn who_answered_a_caller_is_known_after_it_has_changed() {
        let (mut tended, start) = (Tended::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        let who = |tended: &Tended, dialed, now| tended.answered_before(Some(at(now) - at(dialed)), at(now));
        assert_eq!(who(&tended, 0, 1), None);
        tended.answers_no_more(1, at(10));
        tended.answers_no_more(2, at(20));
        assert_eq!([9, 11, 21].map(|dialed| who(&tended, dialed, 22)), [Some(1), Some(2), None]);
        assert_eq!(tended.answered_before(None, at(22)), Some(1));
        tended.answers_no_more(3, at(131));
        assert_eq!(who(&tended, 9, 132), Some(2), "a cookie from then is too old for anybody");
    }

    #[test]
    fn whoever_is_busy_long_enough_is_divided() {
        let now = Instant::now();
        let looks = [look(DOOR, 100, 90.0), look(7, 100, 95.0)];
        assert_eq!(wish(&mut Judge::default(), now, 20, &looks), Some((5, Wish::Divide(7))), "the busiest first");
        assert_eq!(wish(&mut Judge::default(), now, 20, &[look(DOOR, 100, 80.0)]), None);
        assert_eq!(wish(&mut Judge::default(), now, 20, &[look(DOOR, 1, 100.0)]), None, "one caller has no half");
    }

    #[test]
    fn a_pause_starts_the_count_again() {
        let (mut judge, now) = (Judge::default(), Instant::now());
        assert_eq!(wish(&mut judge, now, 4, &[look(DOOR, 100, 90.0)]), None);
        assert_eq!(wish(&mut judge, now + Duration::from_secs(5), 0, &[look(DOOR, 100, 10.0)]), None);
        assert_eq!(
            wish(&mut judge, now + Duration::from_secs(6), 9, &[look(DOOR, 100, 90.0)]),
            Some((5, Wish::Divide(DOOR)))
        );
    }

    #[test]
    fn after_each_failure_it_waits_twice_as_long() {
        let (mut tended, now) = (Tended::default(), Instant::now());
        let pauses: Vec<u64> = (0..8).map(|_| tended.failed(now).as_secs()).collect();
        assert_eq!(pauses, [30, 60, 120, 240, 480, 960, 960, 960]);
        let busy = [look(DOOR, 100, 90.0)];
        assert_eq!(wish(&mut tended.judge, now, 900, &busy), None, "it is left alone");
        assert_eq!(wish(&mut tended.judge, now + Duration::from_secs(960), 20, &busy), Some((5, Wish::Divide(DOOR))));
        tended.begin_anew();
        assert_eq!(tended.failed(now).as_secs(), 30, "and starts all over after a division");
    }

    #[test]
    fn there_are_never_more_than_were_asked_for() {
        let looks = [look(DOOR, 100, 99.0), look(7, 100, 99.0), look(8, 100, 99.0)];
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &looks), None);
    }

    #[test]
    fn with_little_to_do_the_emptiest_daughter_goes() {
        let looks = [look(DOOR, 1, 10.0), look(7, 9, 20.0), look(8, 4, 20.0)];
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &looks), Some((5, Wish::Retire(8))));
        let work_for_two = [look(DOOR, 1, 20.0), look(7, 9, 20.0), look(8, 4, 25.0)];
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &work_for_two), None);
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &[look(DOOR, 0, 0.0)]), None, "the first stays");
        let unknown = [look(DOOR, 1, 1.0), Look { load: None, ..look(7, 9, 0.0) }];
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &unknown), None, "who does not say may be busy");
    }

    #[test]
    fn nobody_goes_who_keeps_something() {
        let (idle, busy) = ([look(DOOR, 1, 1.0), look(7, 0, 1.0)], [look(DOOR, 9, 99.0), look(7, 0, 1.0)]);
        let (mut judge, now) = (Judge::default(), Instant::now());
        let mut at = |second, looks| judge.wish(&WATCH, now + Duration::from_secs(second), DOOR, true, looks);
        assert!((0..60).all(|second| at(second, &idle).is_none()));
        assert_eq!((60..70).find_map(|second| at(second, &busy)), Some(Wish::Divide(DOOR)), "she divides as before");
    }

    #[test]
    fn one_goes_at_a_time_and_stays_when_she_is_needed() {
        let leaving = Look { leaving: true, ..look(8, 4, 1.0) };
        let idle = [look(DOOR, 1, 1.0), look(7, 9, 1.0), leaving];
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &idle), None);
        let busy = [look(DOOR, 100, 99.0), leaving];
        assert_eq!(wish(&mut Judge::default(), Instant::now(), 20, &busy), Some((5, Wish::Keep(8))));
    }

    #[test]
    fn only_what_is_missing_for_long_is_closed() {
        let entry = |port| {
            let flow = Flow { at: [10, 64, 0, 3], caller: [10, 64, 0, 4], caller_port: [0, port], port: [0x1b, 0x58] };
            (flow, Owner::live(7))
        };
        let (mut missing, start) = (Missing::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        let mut look = |ports: &[u8], asked, read| {
            missing.closed(ports.iter().map(|port| entry(*port)).collect(), at(asked), at(read)).len()
        };
        assert_eq!(look(&[1, 2], 0, 1900), 0, "a look that took long");
        assert_eq!(look(&[1, 2], 1901, 1910), 0, "and one right behind it: they may be new, and their machine slow");
        assert_eq!(look(&[1], 2500, 2510), 0, "the second one was only late");
        assert_eq!(look(&[1, 2], 3910, 3920), 1, "the first was gone for two seconds");
        assert_eq!(look(&[2], 5900, 5910), 0);
        assert_eq!(look(&[2], 5920, 5930), 1);
    }

    #[test]
    fn a_port_that_is_dialed_from_again_is_another_connection() {
        let (mut missing, start) = (Missing::default(), Instant::now());
        let flow = Flow { at: [10, 64, 0, 3], caller: [10, 64, 0, 4], caller_port: [0, 1], port: [0x1b, 0x58] };
        let mut look = |dialed, second| {
            let at = start + Duration::from_secs(second);
            let mut owner = Owner::live(7);
            owner.dialed = dialed;
            missing.closed([(flow, owner)].into(), at, at).len()
        };
        assert_eq!(look(1, 0), 0);
        assert_eq!(look(2, 5), 0, "the first has closed, and the second is so new that its machine does not know it");
        assert_eq!(look(2, 7), 1);
    }

    #[test]
    fn processor_time_is_found_behind_any_name() {
        assert_eq!(ticks("41 (a) b) S 1 41 41 0 -1 4194560 100 0 0 0 250 31 7 8 20 0"), Some(281));
        assert_eq!(ticks("41 (cut"), None);
    }
}
