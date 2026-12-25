// SPDX-License-Identifier: Apache-2.0
//! One division, in the order of PLAN.md section 3. Before the gate opens everything can be taken back; after it,
//! nothing.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use newborn::sockets::Socket;
use serde::{Deserialize, Serialize};
use virtax::{Machine, Point};

use crate::cluster;
use crate::daemon::Daemon;
use crate::family::{Family, Member, half};
use crate::programs::{self, Flow, MOST_HOMES, tap_of};

/// How long the gate may stay shut. A caller's TCP outlives this easily; what fails later than this has failed.
const PATIENCE: Duration = Duration::from_secs(10);
/// A socket answers a provocation at most every half second.
const BETWEEN_ROUNDS: Duration = Duration::from_millis(600);
const ROUNDS: u32 = 20;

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
    /// What did not go as it should and was not worth calling the division off.
    pub remarks: Vec<String>,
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
}

impl Daemon {
    /// Divides `mother`. One division of a family at a time.
    pub async fn divide(&self, mother: &str) -> Result<Division> {
        let turn = self.turn_of(mother)?;
        let _turn = turn.lock().await;
        let family = self.family_of(mother)?;
        let mother = family.member(mother).context("she is no member any more")?.clone();
        ensure!(family.members.len() < MOST_HOMES, "a family has at most {MOST_HOMES} members");
        ensure!(!mother.leaving, "{} is leaving the family", mother.machine);
        println!("dividing {}, generation {}, of the family {}", mother.machine, mother.generation, family.id());

        let mut steps = Steps(Instant::now(), Vec::new());
        // What an earlier division left behind when it was called off.
        self.cluster.sweep(family.id(), &family.machines()).await?;
        let machine = self.cluster.machine(&mother.machine).await?;
        self.cluster.prepare(&mother.machine, family.address, mother.generation + 1).await?;
        let sockets = self.cluster.sockets(&mother.machine).await?;
        let (movable, moving) = {
            let programs = self.programs();
            let is_caller =
                |socket: &&Socket| family.is_caller(mother.tap, socket, programs.owner(&Flow::from(**socket)));
            let movable: Vec<Flow> = sockets.iter().filter(is_caller).map(|socket| Flow::from(*socket)).collect();
            (movable.len(), half(movable))
        };
        steps.done("prepare");

        let shut = Instant::now();
        let born = {
            let gated = self.programs().gate(&moving, mother.tap);
            steps.done("gate");
            let birth = async {
                gated?;
                self.birth(&family, &mother, &machine, &mut steps).await
            };
            let admitted = match tokio::time::timeout(PATIENCE, birth).await {
                Ok(Ok(born)) => self.admit(&family, &born).map(|()| born),
                Ok(Err(error)) => Err(error),
                Err(_) => Err(anyhow::anyhow!("not ready after {PATIENCE:?}")),
            };
            match admitted {
                Ok(born) => born,
                Err(error) => return Err(self.call_off(&family, &mother, &moving, error).await),
            }
        };
        steps.done("admit");
        // The point of no return, for each connection by itself.
        self.programs().open_gate(&moving, born.member.tap)?;
        let gate_shut_ms = shut.elapsed().as_secs_f64() * 1e3;
        steps.done("open");

        let mut division = Division {
            mother: mother.machine.clone(),
            daughter: born.machine.id.to_string(),
            moved: moving.len(),
            stayed: movable - moving.len(),
            gate_shut_ms,
            remarks: born.remarks.clone(),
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

    /// From the capture until the daughter is born and says so herself.
    async fn birth(&self, family: &Family, mother: &Member, machine: &Machine, steps: &mut Steps) -> Result<Born> {
        let point = self.cluster.capture(&mother.machine, family.id()).await.context("the capture")?;
        steps.done("capture");
        let point = self.cluster.ready(&point).await.context("the point")?;
        steps.done("point ready");
        let disks = self.cluster.copy_disks(&point, family.id()).await.context("her disks")?;
        steps.done("disks");
        let daughter = self.cluster.birth(machine, &point, disks, family.id()).await.context("her start")?;
        steps.done("running");
        let report = loop {
            // virtax goes on without a guest service that takes long. We do not.
            let report = self.cluster.report(daughter.id.as_str()).await?;
            if report.born {
                break report;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        steps.done("born");
        let generation = mother.generation + 1;
        ensure!(
            report.family == family.address.to_string() && report.generation == generation,
            "the daughter does not hold the family address: {:?}",
            report.failed
        );
        ensure!(report.processes > 0, "her programs still draw what her mother's do: {:?}", report.failed);
        let (_, address) = cluster::net_of(&daughter, Some(&family.net))?;
        let member = Member {
            machine: daughter.id.to_string(),
            address,
            tap: tap_of(address)?,
            generation,
            mother: Some(mother.machine.clone()),
            leaving: false,
        };
        let borrowed = report.borrowed.iter().filter_map(|address| address.parse().ok()).collect();
        Ok(Born { machine: daughter, point, member, borrowed, remarks: report.failed })
    }

    /// Makes her a member. She is written down before the gate opens: a daemon that dies in between must not take a
    /// machine with callers for one that was left behind.
    fn admit(&self, family: &Family, born: &Born) -> Result<()> {
        self.bring_in(family, &born.member)?;
        self.change(family.id(), |family| family.members.push(born.member.clone()))
    }

    /// The daughter is not to be. The gate is lifted first: nothing was said on those connections since it shut, so
    /// the mother carries on with all of them.
    async fn call_off(&self, family: &Family, mother: &Member, moving: &[Flow], why: anyhow::Error) -> anyhow::Error {
        let lifted = self.programs().lift(moving, family.door());
        println!("called off: {why:#}; {lifted:?} connections are {}'s as before", mother.machine);
        let mut why = why.context("the division was called off, and nobody lost a connection");
        if let Err(error) = lifted {
            why = why.context(format!("the gate could not be lifted, restart the daemon: {error:#}"));
        }
        // Whoever was admitted and never opened to is taken out again.
        let known = family.machines();
        if let Ok(now) = self.family_of(&mother.machine) {
            for member in now.members.iter().filter(|member| !known.contains(&member.machine)) {
                let _ = self.programs().dismiss(member.tap);
            }
            let _ = self.change(family.id(), |family| family.members.retain(|member| known.contains(&member.machine)));
        }
        let _ = self.cluster.release(&mother.machine).await;
        match self.cluster.sweep(family.id(), &known).await {
            Ok(removed) => println!("  removed {removed:?}"),
            Err(error) => println!("  what is left of it goes before the next division: {error:#}"),
        }
        why
    }

    /// Has every stray of these members speak and be reset, in rounds, until none is left. Returns the rounds and
    /// how many strays are left.
    pub async fn reap(&self, family: &Family, of: &[(&Member, &BTreeSet<Ipv4Addr>)]) -> Result<(u32, usize)> {
        let mut left = 0;
        for round in 0..=ROUNDS {
            left = 0;
            for (member, borrowed) in of {
                let sockets = self.cluster.sockets(&member.machine).await?;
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
                return Ok((round, 0));
            }
            tokio::time::sleep(BETWEEN_ROUNDS).await;
        }
        Ok((ROUNDS, left))
    }
}
