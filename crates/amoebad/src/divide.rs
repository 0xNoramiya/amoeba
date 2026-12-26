// SPDX-License-Identifier: Apache-2.0
//! One division, in the order of PLAN.md section 3. Before the gate opens everything can be taken back; after it,
//! nothing.

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use newborn::sockets::Socket;
use newborn::swap::{Pair, Swapped};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use virtax::{Machine, Point};

use crate::cluster;
use crate::daemon::Daemon;
use crate::family::{Family, Member, half};
use crate::programs::{self, Flow, MOST_HOMES, name_of, tap_of};

/// How long the gate may stay shut. Four families that divide at once take 1.5 seconds at p99: what takes longer than
/// this is stuck, and the callers are better off with the mother.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long the mother's memory may take to be written before the gate shuts. Nobody waits for it.
const WRITING: Duration = Duration::from_secs(120);
/// A point that took longer than this had much to write, and meanwhile much may have changed again.
const QUICK: Duration = Duration::from_millis(500);
const WRITTEN_AT_MOST: u32 = 3;
/// A socket answers a provocation at most every half second.
const BETWEEN_ROUNDS: Duration = Duration::from_millis(600);
const ROUNDS: u32 = 20;

/// Whose connections move to the daughter.
pub enum Who {
    Half,
    /// One caller, to a daughter who can reach nobody else and has fakes in place of these secrets.
    One(SocketAddrV4, Vec<Pair>),
}

impl Who {
    fn of(&self, movable: Vec<Flow>) -> Vec<Flow> {
        match self {
            Self::Half => half(movable),
            Self::One(caller, _) => movable.into_iter().filter(|flow| flow.is_from(*caller)).collect(),
        }
    }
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
    remarks: Vec<String>,
    swapped: Option<Swapped>,
    recording: Option<PathBuf>,
}

impl Daemon {
    /// Divides `mother`. One division of a family at a time.
    pub async fn divide(self: &Arc<Self>, mother: &str, who: &Who) -> Result<Division> {
        let turn = self.turn_of(mother)?;
        let _turn = turn.lock().await;
        let family = self.family_of(mother)?;
        let mother = family.member(mother).context("she is no member any more")?.clone();
        ensure!(family.members.len() < MOST_HOMES, "a family has at most {MOST_HOMES} members");
        ensure!(!mother.leaving, "{} is leaving the family", mother.machine);
        ensure!(!mother.isolated, "{} is isolated, with one caller", mother.machine);
        println!("dividing {}, generation {}, of the family {}", mother.machine, mother.generation, family.id());

        let mut steps = Steps(Instant::now(), Vec::new());
        // What an earlier division left behind when it was called off.
        self.cluster.sweep(family.id(), &family.machines()).await?;
        let machine = self.cluster.machine(&mother.machine).await?;
        let nets = machine.shape.nets().count();
        ensure!(!who.is_one() || nets == 1, "{} has {nets} nets, and we watch only the family's", mother.machine);
        // The search of her memory first: after a capture it is many times slower.
        let good_for = 2 * (WRITING + PATIENCE);
        self.cluster.prepare(&mother.machine, family.address, mother.generation + 1, good_for).await?;
        steps.done("searched");
        let earlier = self.write_ahead(&mother.machine, family.id()).await?;
        steps.done("written ahead");
        let sockets = self.cluster.sockets(&mother.machine).await?;
        let (movable, moving) = {
            let programs = self.programs();
            let is_caller =
                |socket: &&Socket| family.is_caller(mother.tap, socket, programs.owner(&Flow::from(**socket)));
            let movable: Vec<Flow> = sockets.iter().filter(is_caller).map(|socket| Flow::from(*socket)).collect();
            (movable.len(), who.of(movable))
        };
        if let Who::One(caller, _) = who {
            ensure!(!moving.is_empty(), "{caller} is no caller of {}", mother.machine);
        }
        steps.done("listed");

        let (shut, mut tap) = (Instant::now(), None);
        let born = {
            let gated = self.programs().gate(&moving, mother.tap);
            steps.done("gate");
            self.dish.tell("gate", &mother.machine, json!(self.dish.numbers(&moving)));
            let birth = async {
                gated?;
                let mut born = self.birth(&family, &mother, &machine, who.is_one(), &mut steps, &mut tap).await?;
                if let Who::One(_, pairs) = who {
                    self.isolate(&mut born, pairs, &mut steps).await?;
                }
                Ok(born)
            };
            let patience = PATIENCE + if who.is_one() { cluster::SWAP } else { Duration::ZERO };
            let admitted = match tokio::time::timeout(patience, birth).await {
                Ok(Ok(born)) => self.admit(&family, &born).map(|()| born),
                Ok(Err(error)) => Err(error),
                Err(_) => Err(anyhow::anyhow!("not ready after {patience:?}")),
            };
            match admitted {
                Ok(born) => born,
                Err(error) => return Err(self.call_off(&family, &mother, &moving, tap, error).await),
            }
        };
        steps.done("admit");
        // The point of no return, for each connection by itself.
        if let Err(error) = self.programs().open_gate(&moving, born.member.tap) {
            // Some are hers and some still wait. A daemon that starts gives those back to the mother, and ends the rest.
            println!("the gate opened only in part, starting anew: {error:#}");
            std::process::exit(1);
        }
        let gate_shut_ms = shut.elapsed().as_secs_f64() * 1e3;
        self.play(&moving);
        self.show_opened(&family, &mother, &born.member, &moving, gate_shut_ms);
        steps.done("open");

        let mut division = Division {
            mother: mother.machine.clone(),
            daughter: born.machine.id.to_string(),
            moved: moving.len(),
            stayed: movable - moving.len(),
            gate_shut_ms,
            remarks: born.remarks.clone(),
            swapped: born.swapped,
            recording: born.recording.clone(),
            ..Default::default()
        };
        let family = self.family_of(&mother.machine)?;
        let mut remark = |what: &str, result: Result<()>| {
            if let Err(error) = result {
                division.remarks.push(format!("{what}: {error:#}"));
            }
        };
        let left = self.reap(&family, &[(&mother, &BTreeSet::new()), (&born.member, &born.borrowed)]).await;
        steps.done("reap");
        remark("the daughter's release", self.cluster.release(&born.member.machine).await.map(drop));
        remark("the mother's release", self.cluster.release(&mother.machine).await.map(drop));
        remark("removing the point", self.cluster.remove_point(&born.point).await);
        remark("removing the point before it", self.cluster.remove_point(&earlier).await);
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

    /// Has virtax write the mother's memory while her callers still talk to her. Of the next point it writes only what
    /// has changed since this one. If the division ends early, the point goes with the next one's sweep.
    async fn write_ahead(&self, mother: &str, family: &str) -> Result<Point> {
        let written = async {
            let mut earlier: Option<Point> = None;
            for time in 1.. {
                let start = Instant::now();
                let point = self.cluster.capture(mother, family).await?;
                let point = self.cluster.ready(&point).await?;
                if let Some(earlier) = earlier.replace(point) {
                    self.cluster.remove_point(&earlier).await?;
                }
                if start.elapsed() < QUICK || time == WRITTEN_AT_MOST {
                    break;
                }
            }
            earlier.context("no point")
        };
        let late = || anyhow::anyhow!("not written within {WRITING:?}");
        tokio::time::timeout(WRITING, written).await.unwrap_or_else(|_| Err(late())).context("a first point of her")
    }

    /// From the capture until the daughter is born and says so herself.
    /// `tap` is hers as soon as she has one, also when she is never born.
    async fn birth(
        self: &Arc<Self>,
        family: &Family,
        mother: &Member,
        machine: &Machine,
        isolated: bool,
        steps: &mut Steps,
        tap: &mut Option<u32>,
    ) -> Result<Born> {
        let point = self.cluster.capture(&mother.machine, family.id()).await.context("the capture")?;
        steps.done("capture");
        let point = self.cluster.ready(&point).await.context("the point")?;
        steps.done("point ready");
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
        };
        // Her tap is there long before she runs, and the programs can wait at it for her. Whatever she says before the
        // gate opens is stopped by them then, as virtax's own program would.
        let admitted = async {
            let member = member(tapped(address).await);
            *tap = Some(member.tap);
            let (daemon, family, she) = (self.clone(), family.clone(), member.clone());
            tokio::task::spawn_blocking(move || daemon.bring_in(&family, &she)).await?.context("her programs")?;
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
        ensure!(
            report.family == family.address.to_string() && report.generation == member.generation,
            "the daughter does not hold the family address: {:?}",
            report.failed
        );
        ensure!(report.processes > 0, "her programs still draw what her mother's do: {:?}", report.failed);
        let borrowed = report.borrowed.iter().filter_map(|address| address.parse().ok()).collect();
        let remarks = report.failed;
        Ok(Born { machine: daughter, point, member, borrowed, remarks, swapped: None, recording: None })
    }

    /// What has to be done before the caller of an isolated daughter hears from her. Whatever of it fails calls the
    /// division off: a caller who is moved here is one the owner does not trust.
    async fn isolate(&self, born: &mut Born, pairs: &[Pair], steps: &mut Steps) -> Result<()> {
        // Before the swap, and after her start, when virtax has written the files it had for her.
        self.cluster.without_secrets(&born.machine).await.context("taking virtax's secrets off her")?;
        if !pairs.is_empty() {
            let swapped = self.cluster.swap(&born.member.machine, pairs).await?;
            let Swapped { left, passes, .. } = swapped;
            ensure!(left == 0, "secrets are left in {left} places after {passes} passes");
            born.swapped = Some(swapped);
            steps.done("swap");
        }
        born.recording = Some(self.record(&born.member)?);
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
    fn admit(&self, family: &Family, born: &Born) -> Result<()> {
        self.change(family.id(), |family| family.members.push(born.member.clone()))
    }

    /// The daughter is not to be. The gate is lifted first: nothing was said on those connections since it shut, so
    /// the mother carries on with all of them.
    async fn call_off(
        &self,
        family: &Family,
        mother: &Member,
        moving: &[Flow],
        tap: Option<u32>,
        why: anyhow::Error,
    ) -> anyhow::Error {
        let lifted = self.programs().lift(moving, family.door());
        self.play(moving);
        self.dish.tell("called off", &mother.machine, Value::Null);
        println!("called off: {why:#}; {lifted:?} connections are {}'s as before", mother.machine);
        let mut why = why.context("the division was called off, and nobody lost a connection");
        if let Err(error) = lifted {
            why = why.context(format!("the gate could not be lifted, restart the daemon: {error:#}"));
        }
        // Whoever was written down and never opened to is taken out again.
        let known = family.machines();
        let _ = self.change(family.id(), |family| family.members.retain(|member| known.contains(&member.machine)));
        let _ = self.cluster.release(&mother.machine).await;
        match self.cluster.sweep(family.id(), &known).await {
            Ok(removed) => println!("  removed {removed:?}"),
            Err(error) => println!("  what is left of it goes before the next division: {error:#}"),
        }
        // After her tap is gone, so that nothing is attached to it any more.
        if let Some(tap) = tap
            && let Err(error) = self.programs().dismiss(tap)
        {
            println!("  her programs stay at tap {tap}: {error:#}");
        }
        why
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
