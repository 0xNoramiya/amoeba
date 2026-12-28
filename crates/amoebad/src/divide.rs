// SPDX-License-Identifier: Apache-2.0
//! One division, step by step as `docs/divide.md` tells it. Before the gate opens everything can be taken back; after
//! it, nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use newborn::proto::amoeba::ReportAnswer;
use newborn::sockets::{Seen, Socket};
use newborn::swap::{Pair, Swapped};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use virtax::{Machine, Point};

use crate::cluster::{self, Which};
use crate::daemon::Daemon;
use crate::disk;
use crate::family::{Belongs, Family, Member, half};
use crate::groups::share;
use crate::programs::{self, Flow, MOST_HOMES, Owner, name_of, tap_of};

/// How long the gate may stay shut. Four families that divide at once take 1.5 seconds at p99: what takes longer than
/// this is stuck, and the callers are better off with the mother.
const PATIENCE: Duration = Duration::from_secs(5);
/// While virtax writes the mother's memory we look this often how far it is.
const LOOKS: Duration = Duration::from_millis(250);
/// virtax may leave her alone for a while before it works on her: for 5 seconds after something of hers has failed, for
/// 30 after the second time, and for 30 when a point of hers was removed while it was being taken. Nothing of hers is
/// slow meanwhile, and nobody waits.
const BEGINS_WITHIN: Duration = Duration::from_secs(120);
/// A point that took longer than this had much to write, and meanwhile much may have changed again.
const QUICK: Duration = Duration::from_millis(500);
const WRITTEN_AT_MOST: u32 = 3;
/// A socket answers a provocation at most every half second.
const BETWEEN_ROUNDS: Duration = Duration::from_millis(600);
const ROUNDS: u32 = 20;
/// How soon we look again when somebody waits for a reset. A machine's answers to a round take less, as a rule.
const SOON: Duration = Duration::from_millis(50);

/// Whose connections move to the daughter.
pub enum Who {
    Half,
    /// One caller, to a daughter who can reach nobody else and has fakes in place of these secrets.
    One(SocketAddrV4, Vec<Pair>),
}

/// Who moves in one division.
#[derive(Debug, Default)]
struct Chosen {
    /// How many callers the mother has at ports that are named.
    movable: usize,
    /// The callers of hers who move.
    callers: Vec<Flow>,
    /// The groups that move, by their place in the family's list.
    groups: Vec<usize>,
    /// And those that were asked for.
    asked: Vec<u64>,
    /// Every connection the gate shuts for: the callers, and what is just being opened or closed in the groups.
    gated: Vec<Flow>,
}

/// Whoever is alone goes by halves, and so do groups, each of them whole. `asked` are the groups of hers that callers
/// asked for, and `owned` the connections with an entry.
fn choose(
    family: &Family,
    mother: u32,
    who: &Who,
    seen: &Seen,
    asked: &[u64],
    owned: &BTreeMap<Flow, Owner>,
) -> Chosen {
    let owner = |flow: &Flow| owned.get(flow).copied();
    let is_caller = |socket: &&Socket| family.is_caller(mother, socket, owner(&Flow::from(**socket)));
    let movable: Vec<Flow> = seen.live.iter().filter(is_caller).map(|socket| Flow::from(*socket)).collect();
    let count = movable.len();
    if let Who::One(caller, _) = who {
        let callers: Vec<Flow> = movable.into_iter().filter(|flow| flow.is_from(*caller)).collect();
        return Chosen { movable: count, gated: callers.clone(), callers, ..Default::default() };
    }
    let belongs = |flow: &Flow| family.belongs(flow, owner(flow));
    let mut sizes = BTreeMap::<Belongs, usize>::new();
    movable.iter().for_each(|flow| *sizes.entry(belongs(flow)).or_default() += 1);
    let size = |of: &Belongs| sizes.get(of).copied().unwrap_or(0);
    let pins = |group: &&u64| family.asks.as_ref().is_some_and(|asks| asks.pins(**group));
    let ((named, pinned), pinned_too) = (family.free(family.groups_of(mother)), asked.iter().filter(pins).count());
    let asked = asked.iter().filter(|group| !pins(group)).copied().map(Belongs::Asked);
    let hers: Vec<Belongs> = named.into_iter().map(Belongs::Port).chain(asked).collect();
    let kept = (size(&Belongs::First), pinned + pinned_too);
    let going = share(&hers.iter().map(size).collect::<Vec<_>>(), kept);
    let going: BTreeSet<Belongs> = going.into_iter().map(|at| hers[at]).collect();
    let goes = |flow: &Flow| going.contains(&belongs(flow));
    let (alone, together): (Vec<Flow>, Vec<Flow>) =
        movable.into_iter().partition(|flow| belongs(flow) == Belongs::Alone);
    let mut callers = half(alone);
    callers.extend(together.into_iter().filter(goes));
    // Of a group also those the mother has just heard of, or has not heard of yet: they are to meet the others.
    let here = family.address.octets();
    let passing = seen.passing.iter().map(|socket| Flow::from(*socket)).filter(|flow| flow.at == here);
    let passing = passing.filter(|flow| family.owns(mother, owner(flow)));
    let entries = owned.iter().filter(|(flow, owner)| owner.member == mother && flow.at == here).map(|(flow, _)| *flow);
    let more = passing.chain(entries).filter(goes);
    let gated: BTreeSet<Flow> = callers.iter().copied().chain(more).collect();
    let groups = going.iter().filter_map(|it| if let Belongs::Port(at) = it { Some(*at) } else { None }).collect();
    let asked =
        going.iter().filter_map(|it| if let Belongs::Asked(group) = it { Some(*group) } else { None }).collect();
    Chosen { movable: count, callers, groups, asked, gated: gated.into_iter().collect() }
}

impl Who {
    fn is_one(&self) -> bool {
        matches!(self, Self::One(..))
    }
}

/// How a division went.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Division {
    pub mother: String,
    pub daughter: String,
    pub moved: usize,
    pub stayed: usize,
    /// Each step and how long it took, in milliseconds.
    pub steps: Vec<(String, f64)>,
    pub gate_shut_ms: f64,
    /// Rounds it took until no stray was left, and how many were left if it was given up.
    pub rounds: u32,
    pub strays_left: usize,
    /// Where fakes were put, and where what is said to an isolated daughter is recorded.
    #[serde(default)]
    pub swapped: Option<Swapped>,
    #[serde(default)]
    pub recording: Option<PathBuf>,
    /// What did not go as it should and was not worth calling the division off.
    pub remarks: Vec<String>,
}

/// Whether a daughter who says this of her birth may have callers: she holds the family's address, and none of her
/// programs draws the random numbers of her mother's. If the owner's command ran before the division, she has to be the
/// copy of a mother in whom the one for afterwards had not run yet.
fn may_have_callers(report: &ReportAnswer, family: Ipv4Addr, generation: u32, prepared: bool) -> Result<()> {
    ensure!(
        report.family == family.to_string() && report.generation == generation,
        "the daughter does not hold the family address: {:?}",
        report.failed
    );
    ensure!(report.prepared || !prepared, "she was copied after the owner's command for afterwards had run");
    ensure!(report.stale.is_empty(), "random numbers may be the mother's in {}", report.stale.join("; "));
    // A guest service of before it was asked leaves it at that. She has the one that was in her mother.
    ensure!(
        report.fresh && report.processes > 0,
        "her guest service does not say that her programs draw random numbers of their own: is it older than the daemon?"
    );
    Ok(())
}

/// The tap virtax gives the machine at `address`, as soon as there is one. What the map says of a machine that had the
/// address before leads to a tap that is gone.
async fn tapped(address: Ipv4Addr) -> u32 {
    loop {
        match tap_of(address) {
            Ok(tap) if name_of(tap).is_some() => return tap,
            _ => tokio::time::sleep(Duration::from_millis(2)).await,
        }
    }
}

/// How many packets the machine behind a tap has said.
fn said_by(tap: u32) -> Result<u64> {
    let name = name_of(tap).context("her tap is gone")?;
    let said = std::fs::read_to_string(format!("/sys/class/net/{name}/statistics/rx_packets"))?;
    Ok(said.trim().parse()?)
}

const MB: u64 = 1_000_000;

/// How long all of `much` is going to take when `so_far` took that long, if that is clearly longer than it may. The
/// storage server writes in pieces and also for others, so we don't judge by the first moments, nor by a little.
fn whole(took: Duration, so_far: u64, much: u64, within: Duration) -> Option<Duration> {
    let whole = took.mul_f64(much as f64 / so_far.max(1) as f64).max(took);
    (took > within / 5 && whole > within * 3 / 2).then_some(whole)
}

/// How far virtax is with the points ahead of the gate.
struct Ahead {
    /// How long all of it may take, from when her memory is frozen: that is when it becomes slow to touch.
    within: Duration,
    /// How many bytes the first point has, if anybody knows.
    much: Option<u64>,
    ordered: Instant,
    /// The last look at which virtax had not frozen her memory yet, and how many bytes it had written then, for whomever.
    began: Instant,
    before: Option<u64>,
    begun: bool,
}

impl Ahead {
    fn new(within: Duration, much: Option<u64>, now: Instant, written: Option<u64>) -> Ahead {
        Ahead { within, much, ordered: now, began: now, before: written, begun: false }
    }

    /// Fails as soon as it is clear that this takes too long. `begun` is whether her memory is frozen by now.
    fn look(&mut self, now: Instant, begun: bool, written: Option<u64>) -> Result<()> {
        self.begun |= begun;
        if !self.begun {
            let waited = now - self.ordered;
            ensure!(waited < BEGINS_WITHIN, "virtax has not begun with a point of her after {} s", waited.as_secs());
            (self.began, self.before) = (now, written);
            return Ok(());
        }
        let (took, within) = (now - self.began, self.within);
        let limit = format!("{} s is the most it may (--written-within)", within.as_secs());
        ensure!(took < within, "her memory was not written after {:.1} s, and {limit}", took.as_secs_f64());
        if let Some((much, so_far)) =
            self.much.zip(written.zip(self.before).map(|(now, then)| now.saturating_sub(then)))
            && let Some(whole) = whole(took, so_far, much, within)
        {
            bail!(
                "the disk has become slow: {} of her {} MB were written after {:.1} s, so all of them would take about \
                 {:.0} s, and {limit}",
                so_far / MB,
                much / MB,
                took.as_secs_f64(),
                whole.as_secs_f64()
            );
        }
        Ok(())
    }
}

struct Steps(Instant, Vec<(String, f64)>);

impl Steps {
    fn done(&mut self, step: &str) {
        let ms = self.0.elapsed().as_secs_f64() * 1e3;
        println!("  {step}: {ms:.1} ms");
        self.1.push((step.to_owned(), ms));
        self.0 = Instant::now();
    }
}

/// A daughter who runs, is born into the family and may be admitted.
struct Born {
    machine: Machine,
    point: Point,
    member: Member,
    borrowed: BTreeSet<Ipv4Addr>,
    /// The owner's command for after the capture, which may still run.
    captured: Option<JoinHandle<Result<()>>>,
    remarks: Vec<String>,
    swapped: Option<Swapped>,
    recording: Option<PathBuf>,
}

/// How she is born.
#[derive(Clone, Copy)]
struct Birth {
    isolated: bool,
    /// The owner's command for before a division has run in her mother.
    prepared: bool,
    /// The division's.
    number: u64,
}

/// What a division that is called off has to give back.
struct Gated<'a> {
    moving: &'a [Flow],
    asked: &'a [u64],
    tap: Option<u32>,
    prepared: bool,
    number: u64,
}

impl Daemon {
    /// Divides `mother`. One division of a family at a time.
    /// `within` is how many seconds virtax may take to write her memory down, in place of the family's.
    pub async fn divide(self: &Arc<Self>, mother: &str, who: &Who, within: Option<u64>) -> Result<Division> {
        let turn = self.turn_of(mother)?;
        let _turn = turn.lock().await;
        let family = self.family_of(mother)?;
        let mother = family.member(mother).context("she is no member any more")?.clone();
        ensure!(family.members.len() < MOST_HOMES, "a family has at most {MOST_HOMES} members");
        ensure!(!mother.leaving, "{} is leaving the family", mother.machine);
        ensure!(!mother.isolated, "{} is isolated, with one caller", mother.machine);
        ensure!(!mother.asleep, "{} hibernates", mother.machine);
        let groups = if who.is_one() { Vec::new() } else { family.groups_of(mother.tap) };
        let one_group = || format!("{} has one group, and a group is never split", mother.machine);
        // Those of a port that asks are not known before the look.
        let others = family.ports.len() - family.groups.iter().map(|group| group.ports.len()).sum::<usize>();
        ensure!(who.is_one() || others > 0 || groups.len() > 1, one_group());
        let nothing = family.free(groups.clone()).0.is_empty();
        ensure!(who.is_one() || others > 0 || !nothing, "all groups of {} are pinned", mother.machine);
        println!("dividing {}, generation {}, of the family {}", mother.machine, mother.generation, family.id());

        let mut steps = Steps(Instant::now(), Vec::new());
        // What an earlier division left behind when it was called off.
        self.cluster.sweep(family.id(), &family.machines()).await?;
        let machine = self.cluster.machine(&mother.machine).await?;
        let nets = machine.shape.nets().count();
        ensure!(!who.is_one() || nets == 1, "{} has {nets} nets, and we watch only the family's", mother.machine);
        // Before anything is done to her: when it says no she is as she was.
        let within = Duration::from_secs(within.unwrap_or(family.written_within));
        let much = self.fits(&mother.machine, within).await?;
        // Of a small mother one point is taken ahead of the gate, and one behind it.
        let room = self.cluster.has_room(&machine, much, 2).await;
        room.map_err(|error| anyhow!("{error:#}. Nothing was done to her mother"))?;
        steps.done("estimated");
        // Written down before anybody is told, so that no other division ever has this number.
        let number = family.divisions + 1;
        self.change(family.id(), |family| family.divisions = number)?;
        let which = Which { family: family.address, generation: mother.generation + 1, division: number };
        // The search of her memory first: after a capture it is many times slower.
        let good_for = 2 * (within + PATIENCE) + BEGINS_WITHIN;
        self.cluster.prepare(&mother.machine, which, good_for).await?;
        steps.done("searched");
        let remembered = self.forget_closed(&family, &mother).await?;
        steps.done("forgotten");
        let earlier = self.write_ahead(&mother.machine, family.id(), much, within).await?;
        // That can have taken a minute. What she has written in it is under her now, and so is a layer for each point.
        let since = disk::unwritten(&mother.machine).map(|it| it.bytes).ok();
        if let Err(error) = self.cluster.has_room(&machine, since, 1).await {
            self.leave_no_point(&earlier).await;
            return Err(error.context("the division was given up before anybody had to wait"));
        }
        steps.done("written ahead");
        let patience = PATIENCE + if who.is_one() { cluster::SWAP } else { Duration::ZERO };
        let prepared = match self.cluster.before(&mother.machine, which, 6 * PATIENCE + patience).await {
            Ok(false) => false,
            Ok(true) => {
                steps.done("prepared");
                true
            }
            Err(error) => {
                self.after_call_off(&mother, number).await;
                self.leave_no_point(&earlier).await;
                return Err(error.context("the owner's command for before a division failed, so there is none"));
            }
        };
        // Nobody may come to a group between the look and the gate, or they would be left behind.
        let listed = async {
            self.halt(&family, &groups)?;
            if !who.is_one() {
                self.halt_hers(&family, mother.tap);
            }
            let seen = self.cluster.seen(&mother.machine).await?;
            let chosen = {
                let programs = self.programs();
                let asked = programs.groups_at(family.door()).into_iter().filter(|(_, home)| *home == mother.tap);
                let asked: Vec<u64> = asked.map(|(group, _)| group).collect();
                choose(&family, mother.tap, who, &seen, &asked, &programs.owned()?)
            };
            if let Who::One(caller, _) = who {
                ensure!(!chosen.callers.is_empty(), "{caller} is no caller of {}", mother.machine);
            }
            // Of groups that are asked for only those with callers count: a name that nobody uses is no group.
            let together = if family.asks.is_some() { chosen.movable > 0 } else { !groups.is_empty() };
            ensure!(!together || !chosen.groups.is_empty() || !chosen.callers.is_empty(), one_group());
            Ok(chosen)
        };
        let Chosen { movable, callers, groups: going, asked, gated: moving } = match listed.await {
            Ok(chosen) => chosen,
            Err(error) => {
                self.halt_nobody(&family);
                let settled = self.settle(&family, groups);
                if prepared {
                    self.after_call_off(&mother, number).await;
                }
                self.leave_no_point(&earlier).await;
                return Err(settled.err().unwrap_or(error));
            }
        };
        steps.done("listed");

        let (shut, mut tap) = (Instant::now(), None);
        let mut unheard = Vec::new();
        let mut born = {
            let gated = self.programs().gate(&moving, mother.tap);
            steps.done("gate");
            self.dish.tell("gate", &mother.machine, json!(self.dish.numbers(&callers)));
            let birth = async {
                unheard = gated?;
                self.settle(&family, groups.iter().copied().filter(|at| !going.contains(at)))?;
                self.halt_these(&family, &asked);
                self.let_all_in(&family);
                let how = Birth { isolated: who.is_one(), prepared, number };
                let mut born = self.birth(&family, &mother, &machine, how, &mut steps, &mut tap).await?;
                if let Who::One(_, pairs) = who {
                    self.isolate(&mut born, pairs, &mut steps).await?;
                }
                Ok(born)
            };
            let admitted = match tokio::time::timeout(patience, birth).await {
                Ok(Ok(born)) => self.admit(&family, &born, &going, &asked).map(|()| born),
                Ok(Err(error)) => Err(error),
                Err(_) => Err(anyhow::anyhow!("not ready after {patience:?}")),
            };
            match admitted {
                Ok(born) => born,
                Err(error) => {
                    let gated = Gated { moving: &moving, asked: &asked, tap, prepared, number };
                    return Err(self.call_off(&family, &mother, gated, error).await);
                }
            }
        };
        steps.done("admit");
        self.spare([mother.tap]);
        // The point of no return, for each connection by itself. Of those who have not been answered the daughter may know
        // nothing. They wait until she can take newcomers.
        let known: Vec<Flow> = moving.iter().filter(|flow| !unheard.contains(flow)).copied().collect();
        if let Err(error) = self.programs().open_gate(&known, born.member.tap) {
            // Some are hers and some still wait. A daemon that starts gives those back to the mother, and ends the rest.
            println!("the gate opened only in part, starting anew: {error:#}");
            std::process::exit(1);
        }
        let gate_shut_ms = shut.elapsed().as_secs_f64() * 1e3;
        self.play(&known);
        // Callers may be waiting for it.
        let after = prepared.then(|| {
            let (cluster, mother, she) = (self.cluster.clone(), mother.machine.clone(), born.member.clone());
            tokio::spawn(async move { cluster.after(&mother, number, Some(&she)).await })
        });
        let settled = match self.family_of(&mother.machine) {
            Ok(family) => {
                let begun = self.begin_again(&unheard, born.member.tap);
                let attended = self.take_newcomers(&family, [mother.tap, born.member.tap]).await;
                self.halt_nobody(&family);
                self.settle(&family, going).and(begun).and(attended)
            }
            Err(error) => Err(error),
        };
        self.show_opened(&family, &mother, &born.member, &callers, gate_shut_ms);
        steps.done("open");

        let mut division = Division {
            mother: mother.machine.clone(),
            daughter: born.machine.id.to_string(),
            moved: callers.len(),
            stayed: movable - callers.len(),
            gate_shut_ms,
            remarks: born.remarks.clone(),
            swapped: born.swapped,
            recording: born.recording.clone(),
            ..Default::default()
        };
        if remembered > 0 {
            let why = "whoever dials again from one of those ports within a minute may not be heard";
            division.remarks.push(format!("the mother's kernel remembers {remembered} closed connections: {why}"));
        }
        let family = self.family_of(&mother.machine)?;
        let mut remark = |what: &str, result: Result<()>| {
            if let Err(error) = result {
                division.remarks.push(format!("{what}: {error:#}"));
            }
        };
        // The upkeep does it again if it fails.
        remark("sending newcomers to her groups", settled);
        // Before any of the copies is reset, and side by side: the program may be waiting for it.
        let told = async |member: &Member| {
            let copies = self.copies(&family, member).await?;
            self.tell_who_moved(&family, member, &born.member, &copies).await
        };
        let (in_mother, in_daughter) = tokio::join!(told(&mother), told(&born.member));
        self.spare_no_more([mother.tap, born.member.tap]);
        steps.done("told");
        remark("telling the mother's program who moved", in_mother);
        remark("telling the daughter's program who moved", in_daughter);
        let left = self.reap(&family, &[(&mother, &BTreeSet::new()), (&born.member, &born.borrowed)]).await;
        steps.done("reap");
        remark("the daughter's release", self.cluster.release(&born.member.machine).await.map(drop));
        remark("the mother's release", self.cluster.release(&mother.machine).await.map(drop));
        remark("removing the point", self.cluster.remove_point(&born.point).await);
        remark("removing the point before it", self.cluster.remove_point(&earlier).await);
        // The owner's commands may take a minute.
        let commands = async {
            let settled = self.settled(&family, &born.member).await;
            let ended = async |command: Option<JoinHandle<Result<()>>>| match command {
                Some(command) => command.await.map_err(Into::into).flatten(),
                None => Ok(()),
            };
            (settled, ended(born.captured.take()).await, ended(after).await)
        };
        let (settled, captured, after) = self.beside(family.id(), commands).await;
        remark("the owner's command for a daughter who has settled", settled);
        remark("the owner's command for after the capture", captured);
        remark("the owner's command for after a division", after);
        steps.done("release");
        match left {
            Ok((rounds, left)) => (division.rounds, division.strays_left) = (rounds, left),
            Err(error) => division.remarks.push(format!("reaping: {error:#}")),
        }
        division.steps = steps.1;
        println!(
            "divided: {} has {} of {movable}, the gate was shut for {gate_shut_ms:.0} ms, {} strays left after {} rounds",
            division.daughter, division.moved, division.strays_left, division.rounds
        );
        division.remarks.iter().for_each(|remark| println!("  {remark}"));
        Ok(division)
    }

    /// Whether virtax would have her memory written within this time, by how much that is and how fast the disk takes it
    /// right now. Returns how many bytes there are to write, if anybody knows.
    async fn fits(&self, mother: &str, within: Duration) -> Result<Option<u64>> {
        let machine = mother.to_owned();
        let asked = tokio::task::spawn_blocking(move || {
            let much = disk::unwritten(&machine)?.bytes;
            anyhow::Ok((much, disk::speed(much)?))
        });
        match asked.await? {
            Ok((much, speed)) => {
                let takes = Duration::from_secs_f64(much as f64 / speed);
                println!(
                    "  to write: {} MB, about {:.1} s at {:.0} MB a second",
                    much / MB,
                    takes.as_secs_f64(),
                    speed / 1e6
                );
                ensure!(
                    takes <= within,
                    "the disk is too slow for her now: it takes {:.0} MB a second, so her {} MB would take about {:.0} s, and \
                     {} s is the most it may (--written-within). Nothing was done to her",
                    speed / 1e6,
                    much / MB,
                    takes.as_secs_f64(),
                    within.as_secs()
                );
                Ok(Some(much))
            }
            // Then we have to find out while it writes.
            Err(error) => {
                println!("  nobody knows how long her memory takes to write: {error:#}");
                Ok(None)
            }
        }
    }

    /// Has virtax write the mother's memory while her callers still talk to her. Of the next point it writes only what
    /// has changed since this one. All of it has to be done `within` this time, and as soon as it is clear that it will
    /// not be there is no division: every point makes her memory slow to touch once more.
    async fn write_ahead(&self, mother: &str, family: &str, much: Option<u64>, within: Duration) -> Result<Point> {
        let layers = || disk::unwritten(mother).map(|it| it.layers).ok();
        let (hers, mut ahead) = (layers(), Ahead::new(within, much, Instant::now(), disk::written()));
        // When nobody can tell, virtax begins at once.
        let begun = || hers.is_none() || layers() != hers;
        let mut earlier: Option<Point> = None;
        for time in 1.. {
            let began = Instant::now();
            let point = match self.cluster.capture(mother, family).await {
                Ok(point) => point,
                Err(error) => {
                    if let Some(earlier) = &earlier {
                        self.leave_no_point(earlier).await;
                    }
                    return Err(error.context("a first point of her"));
                }
            };
            let written = self.written(&point, &mut ahead, begun).await;
            // Only of the first we know how much it is, and it has begun.
            (ahead.much, ahead.begun) = (None, true);
            if let Some(earlier) = earlier.replace(point.clone()) {
                self.cluster.remove_point(&earlier).await?;
            }
            let took = began.elapsed();
            let written = match written {
                // The gate would be shut for as long.
                Ok(()) if time == WRITTEN_AT_MOST && took >= PATIENCE => {
                    Err(anyhow!("she changes so much that the last point of her took {:.1} s", took.as_secs_f64()))
                }
                written => written,
            };
            if let Err(error) = written {
                self.leave_no_point(&point).await;
                return Err(error.context("the division was given up before anybody had to wait"));
            }
            if took < QUICK || time == WRITTEN_AT_MOST {
                break;
            }
        }
        earlier.context("no point")
    }

    /// Removes the point ahead of a gate that is not going to shut. What virtax has written of it is not lost: the next
    /// try has less to write.
    async fn leave_no_point(&self, point: &Point) {
        if let Err(error) = self.cluster.remove_point(point).await {
            println!("  {} stays until the next division: {error:#}", point.id);
        }
    }

    /// Waits until a point is written, but not when that is going to take longer than it may.
    async fn written(&self, point: &Point, ahead: &mut Ahead, begun: impl Fn() -> bool) -> Result<()> {
        let ready = self.cluster.ready(point);
        tokio::pin!(ready);
        loop {
            tokio::select! {
                done = &mut ready => return done.map(drop),
                () = tokio::time::sleep(LOOKS) => {}
            }
            let begun = ahead.begun || begun();
            ahead.look(Instant::now(), begun, disk::written())?;
        }
    }

    /// From the capture until the daughter is born and says so herself.
    /// `tap` is hers as soon as she has one, also when she is never born.
    async fn birth(
        self: &Arc<Self>,
        family: &Family,
        mother: &Member,
        machine: &Machine,
        Birth { isolated, prepared, number }: Birth,
        steps: &mut Steps,
        tap: &mut Option<u32>,
    ) -> Result<Born> {
        let point = self.cluster.capture(&mother.machine, family.id()).await.context("the capture")?;
        steps.done("capture");
        let point = self.cluster.ready(&point).await.context("the point")?;
        steps.done("point ready");
        // She is copied, and need not wait for her daughter. If there is to be none after all, the command for after the
        // division comes later than this one all the same: her guest service sees to that.
        let captured = prepared.then(|| {
            let (cluster, mother) = (self.cluster.clone(), mother.machine.clone());
            tokio::spawn(async move { cluster.captured(&mother, number).await })
        });
        let disks = self.cluster.copy_disks(&point, family.id()).await.context("her disks")?;
        steps.done("disks");
        let daughter = self.cluster.birth(machine, &point, disks, family.id(), isolated).await.context("her start")?;
        steps.done("placed");
        let (_, address) = cluster::net_of(&daughter, Some(&family.net))?;
        let member = |tap| Member {
            machine: daughter.id.to_string(),
            address,
            tap,
            generation: mother.generation + 1,
            mother: Some(mother.machine.clone()),
            leaving: false,
            isolated,
            division: number,
            asleep: false,
        };
        // Her tap is there long before she runs, and the programs can wait at it for her. Whatever she says before the
        // gate opens is stopped by them then, as virtax's own program would.
        let admitted = async {
            let member = member(tapped(address).await);
            *tap = Some(member.tap);
            let (daemon, family, she) = (self.clone(), family.clone(), member.clone());
            // Counted at once: what she says from here on our programs judge, and it is not held against her.
            self.spare([she.tap]);
            let bring_in = move || daemon.bring_in(&family, &she).and_then(|()| said_by(she.tap));
            let said = tokio::task::spawn_blocking(bring_in).await?.context("her programs")?;
            // On a network of her own she still reaches virtax's name server.
            ensure!(!isolated || said == 0, "she said {said} packets before our programs could judge them");
            Ok(member)
        };
        let running = async { self.cluster.running(&daughter).await.context("her start") };
        let (daughter, member) = tokio::try_join!(running, admitted)?;
        ensure!(tap_of(address)? == member.tap, "her tap is not the one she had at first");
        steps.done("running");
        let report = loop {
            // virtax goes on without a guest service that takes long. We do not.
            let report = self.cluster.report(daughter.id.as_str()).await?;
            if report.born {
                break report;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        };
        steps.done("born");
        may_have_callers(&report, family.address, member.generation, prepared)?;
        let borrowed = report.borrowed.iter().filter_map(|address| address.parse().ok()).collect();
        let remarks = report.failed;
        Ok(Born { machine: daughter, point, member, borrowed, captured, remarks, swapped: None, recording: None })
    }

    /// What has to be done before the caller of an isolated daughter hears from her. Whatever of it fails calls the
    /// division off: a caller who is moved here is one the owner does not trust.
    async fn isolate(self: &Arc<Self>, born: &mut Born, pairs: &[Pair], steps: &mut Steps) -> Result<()> {
        if !pairs.is_empty() {
            let swapped = self.cluster.swap(&born.member.machine, pairs).await?;
            let Swapped { left, passes, .. } = swapped;
            ensure!(left == 0, "secrets are left in {left} places after {passes} passes");
            born.swapped = Some(swapped);
            steps.done("swap");
        }
        // After the swap: virtax removes the files it no longer has for her, except those somebody else has written
        // into. A file without a fake is gone in her then, and one with a fake stays.
        self.cluster.without_secrets(&born.machine).await.context("taking virtax's secrets off her")?;
        // It is on a disk, which can stand still.
        let (daemon, she) = (self.clone(), born.member.clone());
        let recording = tokio::task::spawn_blocking(move || daemon.record(&she));
        born.recording =
            Some(tokio::time::timeout(PATIENCE, recording).await.context("the recording does not begin")???);
        Ok(())
    }

    /// From here the page shows those who moved with the daughter, also at the next look.
    fn show_opened(&self, family: &Family, mother: &Member, daughter: &Member, moved: &[Flow], ms: f64) {
        let mut tended = self.tended();
        let callers = &mut tended.entry(family.id().to_owned()).or_default().callers;
        if let Some(hers) = callers.get_mut(&mother.tap) {
            let gone: BTreeSet<&Flow> = moved.iter().collect();
            hers.retain(|flow| !gone.contains(flow));
        }
        callers.insert(daughter.tap, moved.to_vec());
        let more = json!({ "daughter": daughter.machine, "generation": daughter.generation, "shut_ms": ms.round() });
        self.dish.tell("opened", &mother.machine, more);
    }

    /// Writes her down as a member, before the gate opens: a daemon that dies in between must not take a machine with
    /// callers for one that was left behind.
    fn admit(&self, family: &Family, born: &Born, groups: &[usize], asked: &[u64]) -> Result<()> {
        self.change(family.id(), |family| {
            family.members.push(born.member.clone());
            groups.iter().for_each(|at| family.groups[*at].home = born.member.tap);
        })?;
        let mut programs = self.programs();
        asked.iter().try_for_each(|group| programs.give_group(family.door(), *group, born.member.tap))
    }

    /// Runs the owner's command for after a division that was called off. Nobody is there any more who could be told that
    /// it failed.
    async fn after_call_off(&self, mother: &Member, number: u64) {
        if let Err(error) = self.cluster.after(&mother.machine, number, None).await {
            println!("  the owner's command for after a division: {error:#}");
        }
    }

    /// The daughter is not to be. The gate is lifted first: nothing was said on those connections since it shut, so
    /// the mother carries on with all of them.
    async fn call_off(
        self: &Arc<Self>,
        family: &Family,
        mother: &Member,
        Gated { moving, asked, tap, prepared, number }: Gated<'_>,
        why: anyhow::Error,
    ) -> anyhow::Error {
        let lifted = self.programs().lift(moving, family.door());
        self.play(moving);
        self.spare_no_more(tap.into_iter().chain([mother.tap]));
        // Callers may be waiting for it. It is not waited for here.
        if prepared {
            let (daemon, mother) = (self.clone(), mother.clone());
            tokio::spawn(async move { daemon.after_call_off(&mother, number).await });
        }
        self.dish.tell("called off", &mother.machine, Value::Null);
        println!("called off: {why:#}; {lifted:?} connections are {}'s as before", mother.machine);
        let mut why = why.context("the division was called off, and nobody lost a connection");
        if let Err(error) = lifted {
            why = why.context(format!("the gate could not be lifted, restart the daemon: {error:#}"));
        }
        // Whoever was written down and never opened to is taken out again.
        let known = family.machines();
        let _ = self.change(family.id(), |now| {
            now.members.retain(|member| known.contains(&member.machine));
            now.groups.clone_from(&family.groups);
        });
        {
            let mut programs = self.programs();
            // They are in the table, so there is room for them.
            asked.iter().for_each(|group| drop(programs.give_group(family.door(), *group, mother.tap)));
        }
        self.halt_nobody(family);
        if let Err(error) = self.settle(family, family.groups_of(mother.tap)) {
            println!("  newcomers of her groups wait for the next look: {error:#}");
        }
        let _ = self.cluster.release(&mother.machine).await;
        match self.cluster.sweep(family.id(), &known).await {
            Ok(removed) => {
                println!("  removed {removed:?}");
                // Only now that she runs no more.
                if let Some(Err(error)) = tap.map(|tap| self.programs().dismiss(tap)) {
                    println!("  her programs stay: {error:#}");
                }
            }
            // She may run on, so our programs stay at her tap. The upkeep takes them away once it is gone.
            Err(error) => println!("  what is left of it goes before the next division: {error:#}"),
        }
        why
    }

    /// The copies a member has of callers whom another member has.
    pub async fn copies(&self, family: &Family, member: &Member) -> Result<Vec<Socket>> {
        let sockets = self.cluster.sockets(&member.machine).await?;
        let programs = self.programs();
        let is_copy = |it: &Socket| {
            it.here == family.address
                && family.ports.contains(&it.port)
                && !family.owns(member.tap, programs.owner(&Flow::from(*it)))
        };
        Ok(sockets.into_iter().filter(is_copy).collect())
    }

    /// Leaves word for a member's program that these callers are with the other half, after the division `daughter` came
    /// by.
    pub async fn tell_who_moved(
        &self,
        family: &Family,
        member: &Member,
        daughter: &Member,
        copies: &[Socket],
    ) -> Result<()> {
        let is_she = member.tap == daughter.tap;
        self.cluster.moved(&member.machine, family.address, daughter.generation, is_she, copies).await
    }

    /// Has a machine's kernel forget the connections her programs have closed, at the ports that ask. Returns how many it
    /// still remembers. From `adopt` on it remembers none, but it keeps those of before for a minute, and would answer who
    /// dials again from such a port with a number of its own instead of a cookie. So would the copies of it in all halves,
    /// each by its own clock, and whoever then has the caller refuses their words, or does not hear them at all.
    async fn forget_closed(&self, family: &Family, member: &Member) -> Result<usize> {
        let Some(asks) = &family.asks else { return Ok(0) };
        let (mut disowned, mut round, mut last) = (BTreeSet::new(), 0, None::<Instant>);
        let left = loop {
            let closed = match self.cluster.closed(&member.machine).await {
                Ok(closed) => closed,
                Err(error) => break Err(error),
            };
            let here = |socket: &Socket| socket.here == family.address && asks.ports.contains(&socket.port);
            let closed: BTreeSet<Flow> = closed.into_iter().filter(here).map(Flow::from).collect();
            {
                let mut programs = self.programs();
                // Whoever dials from there now is heard again.
                disowned.difference(&closed).try_for_each(|flow| programs.forget_nobodys(flow))?;
                disowned.retain(|flow| closed.contains(flow));
                if closed.is_empty() || round == ROUNDS {
                    break Ok(closed.len());
                }
                if last.is_none_or(|last| last.elapsed() >= BETWEEN_ROUNDS) {
                    for flow in closed {
                        // She answers like any copy, and is reset like one.
                        if programs.disown(&flow, member.tap)? {
                            self.wire.provoke(member.tap, programs::hardware(member.address), &flow, round)?;
                            disowned.insert(flow);
                        }
                    }
                    (round, last) = (round + 1, Some(Instant::now()));
                }
            }
            tokio::time::sleep(SOON).await;
        };
        let mut programs = self.programs();
        disowned.iter().try_for_each(|flow| programs.forget_nobodys(flow))?;
        left
    }

    /// Has every stray of these members speak and be reset, in rounds, until none is left. Returns the rounds and
    /// how many strays are left.
    pub async fn reap(&self, family: &Family, of: &[(&Member, &BTreeSet<Ipv4Addr>)]) -> Result<(u32, usize)> {
        let mut left = 0;
        for round in 0..=ROUNDS {
            left = 0;
            let mut failed = None;
            for (member, borrowed) in of {
                let sockets = match self.cluster.sockets(&member.machine).await {
                    Ok(sockets) => sockets,
                    // She may be gone. The strays of the others are reset all the same.
                    Err(error) => {
                        failed = Some(error);
                        continue;
                    }
                };
                let programs = self.programs();
                for socket in sockets {
                    let flow = Flow::from(socket);
                    if family.is_stray(member.tap, &socket, programs.owner(&flow), borrowed) {
                        left += 1;
                        self.wire.provoke(member.tap, programs::hardware(member.address), &flow, round)?;
                    }
                }
            }
            if left == 0 {
                return failed.map_or(Ok((round, 0)), Err);
            }
            tokio::time::sleep(BETWEEN_ROUNDS).await;
        }
        Ok((ROUNDS, left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asks::Asks;
    use crate::groups::Group;

    #[test]
    fn a_slow_disk_is_known_early_but_not_at_once() {
        let (second, limit) = (Duration::from_secs(1), Duration::from_secs(10));
        let judged = |seconds, so_far| whole(second * seconds, so_far, 3000, limit).map(|whole| whole.as_secs());
        assert_eq!(judged(1, 0), None, "it has only begun");
        assert_eq!(judged(3, 600), None, "15 s may still turn out less");
        assert_eq!(judged(3, 300), Some(30));
        assert!(judged(3, 0).is_some(), "nothing at all was written");
        assert_eq!(judged(8, 9000), None, "somebody else's bytes are among them");
    }

    #[test]
    fn the_disk_is_not_judged_before_virtax_has_begun() {
        let (start, limit) = (Instant::now(), Duration::from_secs(10));
        let at = |ms| start + Duration::from_millis(ms);
        let mut ahead = Ahead::new(limit, Some(5 * MB), start, Some(0));
        for ms in (250..2800).step_by(250) {
            assert!(
                ahead.look(at(ms), false, Some(700 * MB)).is_ok(),
                "it waits, and what it writes is somebody else's"
            );
        }
        assert!(ahead.look(at(3000), true, Some(700 * MB)).is_ok(), "it has only begun");
        assert!(ahead.look(at(5000), true, Some(705 * MB)).is_ok());
        assert!(ahead.look(at(13000), true, Some(705 * MB)).is_err(), "10 s after it began at the latest");
        let mut ahead = Ahead::new(limit, Some(3000 * MB), start, Some(0));
        assert!(ahead.look(at(250), true, Some(0)).is_ok());
        assert!(ahead.look(at(3000), true, Some(300 * MB)).unwrap_err().to_string().contains("300 of her 3000 MB"));
        let mut ahead = Ahead::new(limit, None, start, None);
        assert!(ahead.look(at(119_000), false, None).is_ok() && ahead.look(at(121_000), false, None).is_err());
    }

    const DOOR: u32 = 3;
    const HERE: Ipv4Addr = Ipv4Addr::new(10, 64, 0, 3);

    fn family(ports: &[u16], groups: &[u16]) -> Family {
        let member = Member {
            machine: "mch_a".into(),
            address: HERE,
            tap: DOOR,
            generation: 0,
            mother: None,
            leaving: false,
            isolated: false,
            division: 0,
            asleep: false,
        };
        Family {
            address: HERE,
            net: "eth0".into(),
            ports: ports.iter().chain(groups).copied().collect(),
            groups: groups.iter().map(|port| Group { ports: [*port].into(), home: DOOR, pinned: false }).collect(),
            asks: None,
            members: vec![member],
            watch: None,
            divisions: 0,
            gone: vec![],
            stateful: false,
            written_within: 10,
        }
    }
    fn socket(port: u16, there_port: u16) -> Socket {
        Socket { here: HERE, port, there: Ipv4Addr::new(10, 64, 0, 4), there_port }
    }
    fn live(ports: &[(u16, u16)]) -> Seen {
        let live = ports.iter().enumerate();
        let live =
            live.flat_map(|(at, (port, many))| (0..*many).map(move |it| socket(*port, 40000 + at as u16 * 1000 + it)));
        Seen { live: live.collect(), ..Default::default() }
    }

    #[test]
    fn a_daughter_whose_programs_may_draw_as_her_mothers_do_has_no_callers() {
        let good =
            ReportAnswer { family: HERE.to_string(), generation: 2, processes: 9, fresh: true, ..Default::default() };
        assert!(may_have_callers(&good, HERE, 2, false).is_ok());
        assert!(
            may_have_callers(&good, HERE, 3, false).is_err() && may_have_callers(&good, DOOR.into(), 2, false).is_err()
        );
        assert!(may_have_callers(&good, HERE, 2, true).is_err(), "the command for afterwards had run in her");
        assert!(may_have_callers(&ReportAnswer { prepared: true, ..good.clone() }, HERE, 2, true).is_ok());
        let stale = vec!["node (41): its generator at 7f00: Input/output error".to_owned()];
        let why = may_have_callers(&ReportAnswer { stale, fresh: false, ..good.clone() }, HERE, 2, false).unwrap_err();
        assert!(why.to_string().contains("node (41)"), "{why}");
        assert!(
            may_have_callers(&ReportAnswer { fresh: false, ..good.clone() }, HERE, 2, false).is_err(),
            "an old service"
        );
        assert!(may_have_callers(&ReportAnswer { processes: 0, ..good }, HERE, 2, false).is_err());
    }

    #[test]
    fn who_says_nothing_of_groups_is_halved_as_ever() {
        let seen = live(&[(7000, 101)]);
        let chosen = choose(&family(&[7000], &[]), DOOR, &Who::Half, &seen, &[], &BTreeMap::new());
        assert_eq!((chosen.movable, chosen.callers.len(), chosen.groups.len()), (101, 50, 0));
        assert_eq!(chosen.gated, half(seen.live.iter().map(|it| Flow::from(*it)).collect()));
    }

    #[test]
    fn a_group_moves_whole_or_not_at_all() {
        let seen = live(&[(7000, 30), (7001, 5), (7002, 25), (80, 11)]);
        let chosen = choose(&family(&[80], &[7000, 7001, 7002]), DOOR, &Who::Half, &seen, &[], &BTreeMap::new());
        let moving = |port| chosen.callers.iter().filter(|flow| flow.port() == port).count();
        assert_eq!([7000, 7001, 7002, 80].map(moving), [0, 5, 25, 5]);
        assert_eq!((chosen.movable, chosen.groups), (71, vec![1, 2]));
    }

    #[test]
    fn a_pinned_group_stays_however_large_it_is() {
        let mut family = family(&[], &[7000, 7001, 7002]);
        family.groups[0].pinned = true;
        let chosen =
            |callers: &[(u16, u16)]| choose(&family, DOOR, &Who::Half, &live(callers), &[], &BTreeMap::new()).groups;
        assert_eq!(chosen(&[(7000, 90), (7001, 5), (7002, 25)]), [1, 2]);
        assert_eq!(chosen(&[(7000, 1), (7001, 5), (7002, 25)]), [2]);
        assert_eq!(chosen(&[(7000, 0), (7001, 5), (7002, 25)]), [2]);
    }

    #[test]
    fn what_was_asked_for_moves_whole_and_who_is_unknown_stays() {
        let by = "GET /room/([^ /?]+)".parse().unwrap();
        let asks = Asks { ports: [8080].into(), by, pinned: [].into() };
        let family = Family { asks: Some(asks), ..family(&[8080], &[]) };
        // Three rooms of 30, 20 and 5, and 7 who were there before.
        let seen = live(&[(8080, 62)]);
        let room =
            |at: usize| [(30, 11), (50, 12), (55, 13)].into_iter().find(|(end, _)| at < *end).map_or(0, |it| it.1);
        let entry = |(at, socket): (usize, &Socket)| (Flow::from(*socket), Owner::live(DOOR).asking(room(at)));
        let owned: BTreeMap<Flow, Owner> = seen.live.iter().enumerate().map(entry).collect();
        let chosen = choose(&family, DOOR, &Who::Half, &seen, &[11, 12, 13, 14], &owned);
        let gone: BTreeSet<u64> = chosen.callers.iter().map(|flow| owned[flow].group).collect();
        assert_eq!((chosen.movable, chosen.callers.len()), (62, 30), "7 and 25 stay");
        assert_eq!(gone, [11].into());
        assert!(chosen.asked.contains(&11) && !chosen.asked.contains(&12) && !chosen.asked.contains(&13));
        let one_room = owned.iter().map(|(flow, owner)| (*flow, owner.asking(11))).collect();
        assert!(choose(&family, DOOR, &Who::Half, &seen, &[11], &one_room).callers.is_empty(), "never split");
    }

    #[test]
    fn who_is_just_coming_goes_with_the_group() {
        let mut seen = live(&[(7000, 3), (7001, 2)]);
        let (dialing, staying) = (socket(7001, 50000), socket(7000, 50001));
        seen.passing = [dialing, staying].into();
        // The mother has not heard of this one: the packet is on its way to her.
        let unheard = Flow::from(socket(7001, 50002));
        let owned = [(unheard, Owner::live(DOOR)), (Flow::from(socket(7001, 50003)), Owner::live(9))].into();
        let chosen = choose(&family(&[], &[7000, 7001]), DOOR, &Who::Half, &seen, &[], &owned);
        assert_eq!((chosen.callers.len(), chosen.gated.len()), (2, 4), "two callers, and two who are coming");
        assert!(chosen.gated.contains(&Flow::from(dialing)) && chosen.gated.contains(&unheard));
    }

    #[test]
    fn one_caller_is_taken_out_of_a_group() {
        let who = Who::One(SocketAddrV4::new(Ipv4Addr::new(10, 64, 0, 4), 40001), Vec::new());
        let chosen = choose(&family(&[], &[7000]), DOOR, &who, &live(&[(7000, 3)]), &[], &BTreeMap::new());
        assert_eq!((chosen.callers.len(), chosen.gated.len(), chosen.groups.len()), (1, 1, 0));
    }
}
