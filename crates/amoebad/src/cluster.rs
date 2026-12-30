// SPDX-License-Identifier: Apache-2.0
//! Requests to virtax, and to the guest service in a machine.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::time::Duration;

use crate::disk;
use crate::family::Member;
use anyhow::{Context, Result, bail, ensure};
use newborn::hooks::LONGEST;
use newborn::proto::amoeba::{
    AfterAnswer, AfterRequest, BeforeAnswer, BeforeRequest, CapturedAnswer, CapturedRequest, CookiesAnswer,
    CookiesRequest, GoneAnswer, GoneRequest, MovedAnswer, MovedRequest, PrepareAnswer, PrepareRequest, ReleaseAnswer,
    ReleaseRequest, ReportAnswer, ReportRequest, SettledAnswer, SettledRequest, SocketsAnswer, SocketsRequest,
    SwapAnswer, SwapRequest,
};
use newborn::sockets::{self, Clock, Seen, Socket};
use newborn::swap::{Pair, Swapped};
use prost::Message;
use tokio_stream::StreamExt;
use virtax::{Block, Client, Device, Egress, EnvValue, Machine, Member as Server, Net, Node, Overcommit, Phase, Point};

/// Label on every machine, disk, point and network the daemon makes. Its value is the first machine's id.
pub const FAMILY: &str = "amoeba.family";
const MOTHER: &str = "amoeba.mother";
const SERVICE: &str = "amoeba";
/// How long a guest service may take to answer.
const ANSWER: Duration = Duration::from_secs(5);
/// How long a guest service may search its machine's memory. Only the daemon waits for that.
const SEARCH: Duration = Duration::from_secs(300);
/// How long the daemon waits for one of the operator's commands: the longest it may run, and the time to answer.
const HOOK: Duration = LONGEST.saturating_add(ANSWER);
/// From these rules of the cluster on, virtax counts the memory under a machine as memory it has promised.
const COUNTS_UNDER: u32 = 13;
/// How long a guest service may take to replace secrets, in all files and all memory.
pub const SWAP: Duration = Duration::from_secs(60);

/// A division that is about to start: its family, its number and the generation of the daughter.
#[derive(Clone, Copy)]
pub struct Which {
    pub family: Ipv4Addr,
    pub generation: u32,
    pub division: u64,
}

/// What a virtax server has left for machines, in bytes.
struct Room {
    total: u64,
    /// The part of its memory that nothing uses.
    free: u64,
    /// How much it may promise, how much it has promised to machines, and how much memory is under them.
    may: u64,
    given: u64,
    under: u64,
}

impl Room {
    fn takes(&self, daughter: u64) -> Result<()> {
        let gib = |bytes: u64| bytes as f64 / f64::from(1 << 30);
        ensure!(
            daughter <= self.free,
            "the server has no room for a daughter: she needs {:.1} GiB, and {:.1} of its {:.1} GiB are free",
            gib(daughter),
            gib(self.free),
            gib(self.total)
        );
        let promised = self.given + self.under;
        ensure!(
            promised + daughter <= self.may,
            "the server has no room for a daughter: virtax may promise {:.1} GiB there and has promised {:.1}, \
             {:.1} of them for memory that points have left under its machines, and she needs {:.1}",
            gib(self.may),
            gib(promised),
            gib(self.under),
            gib(daughter)
        );
        Ok(())
    }
}

#[derive(Clone)]
pub struct Cluster(Client);

impl Cluster {
    pub async fn connect() -> Result<Self> {
        Ok(Self(Client::from_env().await.context("virtax's API, from VIRTAX_API and VIRTAX_API_KEY")?))
    }

    pub async fn machine(&self, id: &str) -> Result<Machine> {
        Ok(self.0.machines().get(id).await?)
    }

    /// Whether virtax would start one more machine as large as this one on the same worker. This repeats virtax's own
    /// check: how much memory is free there, and how much it has promised. We ask before any caller has to wait,
    /// because virtax only says so when the daughter is to start. If its answers are not enough for the calculation, we
    /// find out at that moment. `points` is how many points are still to be captured of this machine.
    pub async fn has_room(&self, mother: &Machine, unwritten: Option<u64>, points: u64) -> Result<()> {
        let Some(at) = &mother.on else { return Ok(()) };
        let Node::Member(Server::Worker(worker)) = self.0.node(at.clone()).get().await? else { return Ok(()) };
        let (Some(total), Some(given)) = (worker.memory_total, worker.memory_given) else { return Ok(()) };
        let rules = self.0.version().await?.rules;
        // From these rules on virtax also counts the memory under its machines, unless it can put memory away.
        let under = if rules >= COUNTS_UNDER && worker.put_away_room.is_none() {
            disk::under_machines(unwritten.unwrap_or(0), points).unwrap_or(0)
        } else {
            0
        };
        let may = match worker.overcommit {
            Some(Overcommit::Times(times)) => (total.get() as f64 * times) as u64,
            Some(_) => u64::MAX,
            None => 2 * total.get(),
        };
        let room = Room {
            total: total.get(),
            free: total.get().saturating_sub(worker.memory_in_use.map_or(0, |it| it.get())),
            may,
            given: given.get(),
            under,
        };
        room.takes(mother.shape.memory.get())
    }

    /// Like `machine`, but `None` when there is no such machine.
    pub async fn look_up(&self, id: &str) -> Result<Option<Machine>> {
        match self.0.machines().get(id).await {
            Err(virtax::Error::Missing(_)) => Ok(None),
            other => Ok(Some(other?)),
        }
    }

    pub async fn capture(&self, mother: &str, family: &str) -> Result<Point> {
        Ok(self.0.machine(mother).capture().name("amoeba").label(FAMILY, family).label(MOTHER, mother).await?)
    }

    pub async fn ready(&self, point: &Point) -> Result<Point> {
        Ok(self.0.point(&point.id).ready().await?)
    }

    /// Copies each of the point's disks. The copies keep the names under which the machine has them.
    pub async fn copy_disks(&self, point: &Point, family: &str) -> Result<Vec<Block>> {
        let mut copies = Vec::new();
        for device in point.shape.blocks() {
            let frozen = point.disk(&device.name).with_context(|| format!("the point has no disk {}", device.name))?;
            let copy = self.0.disk(frozen).copy().label(FAMILY, family).wait().await?;
            let block = Block::new(&device.name, &copy.id);
            copies.push(match &device.mount_at {
                Some(path) if !device.is_boot() => block.mount_at(path),
                _ => block,
            });
        }
        Ok(copies)
    }

    /// Starts a daughter from the point, on its mother's networks. Its address is known at once. An isolated daughter
    /// is alone on a network with no way to the outside: it can start before our programs are at its tap, and run on
    /// after they are gone.
    pub async fn birth(
        &self,
        mother: &Machine,
        point: &Point,
        disks: Vec<Block>,
        family: &str,
        isolated: bool,
    ) -> Result<Machine> {
        let (boot, others): (Vec<_>, Vec<_>) = disks.into_iter().partition(Block::is_boot);
        let boot = &boot.first().context("the point has no boot disk")?.disk;
        let mut daughter = self
            .0
            .machines()
            .create_from_point(&point.id, boot)
            .label(FAMILY, family)
            .label(MOTHER, mother.id.to_string());
        for net in mother.shape.nets() {
            daughter = daughter.net(if isolated {
                let alone = self.0.networks().create().name("amoeba").label(FAMILY, family);
                let alone = alone.label(MOTHER, mother.id.to_string()).await.context("a network of her own")?;
                Net::new(&net.name, &alone.id).egress(Egress::Nothing)
            } else {
                Net::new(&net.name, &net.network).egress(net.egress.clone())
            });
        }
        for block in others {
            daughter = daughter.block(block);
        }
        Ok(daughter.await?)
    }

    /// Waits until the daughter runs. virtax has run its hook by then, unless the guest service was too slow for it.
    pub async fn running(&self, daughter: &Machine) -> Result<Machine> {
        let mut changes = self.0.machine(&daughter.id).watch();
        while let Some(now) = changes.next().await {
            let now = now?;
            match &now.called_off {
                Some(off) => bail!("the daughter did not start: {}", off.why),
                None if now.wanted != Phase::Running => bail!("somebody wants the daughter {:?}", now.wanted),
                None if now.phase == Phase::Running => return Ok(now),
                None => {}
            }
        }
        bail!("the daughter is gone")
    }

    pub async fn remove_point(&self, point: &Point) -> Result<()> {
        self.0.point(&point.id).remove().await?;
        Ok(())
    }

    /// Stops and removes a machine the daemon made, with the disks and the network it made for it. A disk that
    /// something else gave the machine stays.
    pub async fn destroy(&self, machine: &str) -> Result<()> {
        let machine = self.0.machines().get(machine).await?;
        let family = machine.labels.get(FAMILY).with_context(|| format!("{} was not made by Amoeba", machine.id))?;
        // A machine that is still being started counts as stopped, and cannot be removed.
        if machine.phase != Phase::Stopped || machine.wanted != Phase::Stopped {
            self.0.machine(&machine.id).stop().force().wait().await?;
        }
        for disk in self.0.machine(&machine.id).remove().await?.left {
            if self.0.disks().get(&disk).await?.labels.get(FAMILY) == Some(family) {
                self.0.disk(&disk).remove().await?;
            }
        }
        for net in machine.shape.nets() {
            if self.0.networks().get(&net.network).await?.labels.get(FAMILY) == Some(family) {
                self.0.network(&net.network).remove().await?;
            }
        }
        Ok(())
    }

    /// The machines that have the family's label: daughters, also those from before the server has booted.
    pub async fn labelled(&self, family: &str) -> Result<BTreeSet<String>> {
        let all = self.0.machines().list().label(FAMILY, family).await?;
        Ok(all.iter().map(|machine| machine.id.to_string()).collect())
    }

    /// Removes what a division that was called off left behind: everything that has the family's label and belongs to
    /// none of `members`. Returns what it removed.
    pub async fn sweep(&self, family: &str, members: &BTreeSet<String>) -> Result<Vec<String>> {
        let mut removed = Vec::new();
        for machine in self.0.machines().list().label(FAMILY, family).await? {
            if !members.contains(machine.id.as_str()) {
                self.destroy(machine.id.as_str()).await?;
                removed.push(machine.id.to_string());
            }
        }
        for point in self.0.points().list().label(FAMILY, family).await? {
            self.remove_point(&point).await?;
            removed.push(point.id.to_string());
        }
        for disk in self.0.disks().list().label(FAMILY, family).unused().await? {
            self.0.disk(&disk.id).remove().await?;
            removed.push(disk.id.to_string());
        }
        for network in self.0.networks().list().label(FAMILY, family).await? {
            if self.0.machines().list().network(&network.id).await?.is_empty() {
                self.0.network(&network.id).remove().await?;
                removed.push(network.id.to_string());
            }
        }
        Ok(removed)
    }

    async fn ask<Q: Message, A: Message + Default>(&self, machine: &str, method: &str, question: Q) -> Result<A> {
        self.ask_for(ANSWER, machine, method, question).await
    }

    async fn ask_for<Q: Message, A: Message + Default>(
        &self,
        patience: Duration,
        machine: &str,
        method: &str,
        question: Q,
    ) -> Result<A> {
        let said = tokio_stream::once(question.encode_to_vec());
        let answer = async {
            let mut answers =
                self.0.machine(machine).call(SERVICE, format!("/amoeba.v1.Newborn/{method}"), said).await?;
            let answer = answers.next().await.context("no answer")??;
            Ok::<_, anyhow::Error>(A::decode(answer.as_slice())?)
        };
        tokio::time::timeout(patience, answer)
            .await
            .unwrap_or_else(|_| bail!("no answer within {patience:?}"))
            .with_context(|| format!("asking the guest service of {machine} to {method}"))
    }

    pub async fn prepare(
        &self,
        mother: &str,
        Which { family, generation, division }: Which,
        good_for: Duration,
    ) -> Result<PrepareAnswer> {
        let seconds = good_for.as_secs() as u32;
        let request = PrepareRequest { family: family.to_string(), generation, seconds, division };
        self.ask_for(SEARCH, mother, "Prepare", request).await
    }

    /// Runs the operator's command for before a division. False if the machine has none for before it, after the
    /// capture or after the division. The guest service runs the last one by itself if not asked to within `patience`.
    pub async fn before(&self, mother: &str, which: Which, patience: Duration) -> Result<bool> {
        let Which { family, generation, division } = which;
        let seconds = patience.as_secs() as u32;
        let request = BeforeRequest { family: family.to_string(), generation, seconds, division };
        Ok(unless_older(self.ask_for::<_, BeforeAnswer>(HOOK, mother, "Before", request).await)?.ran)
    }

    /// Runs the operator's command for after the capture. The point has to be ready: virtax answers a capture before
    /// the point is taken, and what the command does until then would be in the daughter too.
    pub async fn captured(&self, mother: &str, division: u64) -> Result<()> {
        let request = CapturedRequest { division };
        unless_older(self.ask_for::<_, CapturedAnswer>(HOOK, mother, "Captured", request).await).map(drop)
    }

    /// Runs the operator's command for after a division: with a `daughter`, or without one if it was called off. Does
    /// nothing if that was not the machine's last division.
    pub async fn after(&self, mother: &str, division: u64, daughter: Option<&Member>) -> Result<()> {
        let request = match daughter {
            Some(she) => AfterRequest {
                outcome: "divided".into(),
                daughter: she.machine.clone(),
                address: she.address.to_string(),
                division,
            },
            None => AfterRequest { outcome: "called-off".into(), division, ..Default::default() },
        };
        unless_older(self.ask_for::<_, AfterAnswer>(HOOK, mother, "After", request).await).map(drop)
    }

    /// Tells a daughter where it can call its mother and the first machine, and runs the operator's command for that.
    pub async fn settled(&self, daughter: &str, mother: Option<Alone>, first: Option<Alone>) -> Result<bool> {
        let text = |it: &Option<Alone>| it.as_ref().map(|it| it.address.to_string()).unwrap_or_default();
        let (mother, at) = (text(&mother), text(&first));
        let request = SettledRequest { mother, first: at, net: first.and_then(|it| it.net).unwrap_or_default() };
        Ok(unless_older(self.ask_for::<_, SettledAnswer>(HOOK, daughter, "Settled", request).await)?.ran)
    }

    /// Tells a mother, or the first machine for it, that a daughter is gone. Runs the operator's command for that.
    pub async fn gone(&self, mother: &str, family: Ipv4Addr, she: &Member) -> Result<bool> {
        let (family, daughter) = (family.to_string(), she.machine.clone());
        let request = GoneRequest { family, generation: she.generation, division: she.division, daughter };
        Ok(unless_older(self.ask_for::<_, GoneAnswer>(HOOK, mother, "Gone", request).await)?.ran)
    }

    /// Leaves a note for the program: which half of a division it is in, and which `callers` the other half has.
    pub async fn moved(
        &self,
        machine: &str,
        family: Ipv4Addr,
        generation: u32,
        daughter: bool,
        callers: &[Socket],
    ) -> Result<()> {
        let socket = |it: &Socket| newborn::proto::amoeba::Socket {
            here: it.here.to_bits(),
            port: it.port.into(),
            there: it.there.to_bits(),
            there_port: it.there_port.into(),
        };
        let callers = callers.iter().map(socket).collect();
        let request = MovedRequest { family: family.to_string(), generation, daughter, callers };
        unless_older(self.ask::<_, MovedAnswer>(machine, "Moved", request).await).map(drop)
    }

    pub async fn report(&self, daughter: &str) -> Result<ReportAnswer> {
        self.ask(daughter, "Report", ReportRequest {}).await
    }

    /// Makes the kernel of a first machine answer with SYN cookies, or restores its earlier settings.
    pub async fn cookies(&self, machine: &str, ports: &BTreeSet<u16>, off: bool) -> Result<CookiesAnswer> {
        let request = CookiesRequest { ports: ports.iter().map(|port| (*port).into()).collect(), off };
        self.ask(machine, "Cookies", request).await
    }

    pub async fn release(&self, machine: &str) -> Result<ReleaseAnswer> {
        self.ask(machine, "Release", ReleaseRequest {}).await
    }

    /// Replaces every secret in the daughter's files and in the memory of its processes.
    pub async fn swap(&self, daughter: &str, pairs: &[Pair]) -> Result<Swapped> {
        let pair = |it: &Pair| newborn::proto::amoeba::Pair {
            mask: it.mask.clone(),
            masked: it.masked.clone(),
            fake: it.fake.clone(),
        };
        let request = SwapRequest { pairs: pairs.iter().map(pair).collect() };
        let SwapAnswer { in_files, in_memory, passes, left } = self.ask_for(SWAP, daughter, "Swap", request).await?;
        Ok(Swapped { in_files, in_memory, passes, left })
    }

    /// Takes from the daughter the secrets that virtax gives its mother. virtax rewrites a machine's secret files
    /// whenever something it passes to the machine has changed: over the fakes, and with the secrets' current values.
    pub async fn without_secrets(&self, daughter: &Machine) -> Result<()> {
        let Some(inside) = &daughter.inside else { return Ok(()) };
        let mut environment = inside.environment.clone();
        environment.env.retain(|_, value| matches!(value, EnvValue::Text(_)));
        environment.env_from.clear();
        environment.files.clear();
        if environment != inside.environment {
            self.0.machine(&daughter.id).set_environment(environment).await?;
        }
        Ok(())
    }

    /// The live connections of a machine.
    pub async fn sockets(&self, machine: &str) -> Result<Vec<Socket>> {
        Ok(self.seen(machine).await?.live.into_iter().collect())
    }

    pub async fn seen(&self, machine: &str) -> Result<Seen> {
        self.look(machine, false).await
    }

    /// The connections that the machine's programs have closed, and that its kernel still remembers.
    pub async fn closed(&self, machine: &str) -> Result<BTreeSet<Socket>> {
        Ok(self.look(machine, true).await?.closed)
    }

    async fn look(&self, machine: &str, closed: bool) -> Result<Seen> {
        let asked = sockets::clock();
        let answer: SocketsAnswer = self.ask(machine, "Sockets", SocketsRequest { closed }).await?;
        let took = (sockets::clock() - asked) as i64;
        // A guest service that is too old to have a clock answers 0. The clock was read at some moment while we waited.
        let clock = (answer.clock > 0)
            .then(|| Clock { behind: asked as i64 + took / 2 - answer.clock as i64, unsure: took / 2 });
        let socket = |it: newborn::proto::amoeba::Socket| Socket {
            here: Ipv4Addr::from_bits(it.here),
            port: it.port as u16,
            there: Ipv4Addr::from_bits(it.there),
            there_port: it.there_port as u16,
        };
        Ok(Seen {
            live: answer.sockets.into_iter().map(socket).collect(),
            passing: answer.passing.into_iter().map(socket).collect(),
            closed: answer.closed.into_iter().map(socket).collect(),
            clock,
        })
    }
}

/// An address that belongs to one machine only, and the net it is on when that is not the family's.
pub struct Alone {
    pub address: Ipv4Addr,
    pub net: Option<String>,
}

/// Takes the default answer where a guest service is too old to know the call. Such a service has no commands and
/// leaves no notes for programs, and its machine divides without them.
fn unless_older<A: Default>(answer: Result<A>) -> Result<A> {
    let older = |error: &anyhow::Error| {
        matches!(error.downcast_ref(), Some(virtax::Error::Unavailable(virtax::error::Unavailable::NotInApi)))
    };
    answer.or_else(|error| if older(&error) { Ok(A::default()) } else { Err(error) })
}

/// The net of `machine` that a family uses: the one named, or the only one. Returns its name and address.
pub fn net_of(machine: &Machine, named: Option<&str>) -> Result<(String, Ipv4Addr)> {
    let nets: Vec<&Net> = machine
        .shape
        .devices
        .iter()
        .filter_map(|device| match device {
            Device::Net(net) if named.is_none_or(|name| name == net.name) => Some(net),
            _ => None,
        })
        .collect();
    let [net] = nets[..] else {
        bail!("{} has {} such nets: name one with --net", machine.id, nets.len());
    };
    let address = net.address.as_deref().with_context(|| format!("{} has no address on {}", machine.id, net.name))?;
    Ok((net.name.clone(), address.parse()?))
}

/// Whether the machine is given our guest service.
pub fn has_service(machine: &Machine) -> bool {
    machine.inside.as_ref().is_some_and(|inside| inside.services.iter().any(|service| service.service == SERVICE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daughter_needs_room_of_two_kinds() {
        const GIB: u64 = 1 << 30;
        let room = |free, given, under| Room { total: 32 * GIB, free, may: 32 * GIB, given, under };
        assert!(room(20 * GIB, 16 * GIB, 0).takes(16 * GIB).is_ok());
        // What a machine has written is under it and under its daughter, and counts once.
        let said = room(20 * GIB, 16 * GIB, GIB).takes(16 * GIB).unwrap_err().to_string();
        assert!(said.contains("may promise 32.0 GiB there and has promised 17.0, 1.0 of them"), "{said}");
        let said = room(15 * GIB, 16 * GIB, 0).takes(16 * GIB).unwrap_err().to_string();
        assert!(said.contains("15.0 of its 32.0 GiB are free"), "{said}");
    }
}
