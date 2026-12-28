// SPDX-License-Identifier: Apache-2.0
//! The daemon: what it knows, what it does on start, and the orders it takes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{fs, io};

use anyhow::{Context, Result, bail, ensure};
use newborn::sockets::Socket;
use newborn::swap::{Pair, SHORTEST};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::task::JoinSet;
use virtax::{Net, Phase};

use crate::asks::{Asks, Coming, Pattern};
use crate::cluster::{self, Alone, Cluster};
use crate::dish::Dish;
use crate::divide::{Division, Who};
use crate::family::{self, Belongs, Family, Member, Watch};
use crate::groups::{Group, Named};
use crate::held::{self, Held};
use crate::programs::{self, ANYBODY, Home, MOST_HOMES, Programs, WAIT, tap_of};
use crate::record;
use crate::strays;
use crate::tend::Tended;
use crate::wire::Wire;

#[derive(Clone, Debug, clap::Args)]
pub struct Places {
    /// Where the programs and maps are pinned
    #[arg(long, default_value = "/sys/fs/bpf/amoeba")]
    pub pins: PathBuf,
    /// Where the families are written down. Give no place on a disk: callers at a gate wait for it, and a disk can stand
    /// still. Like the pinned maps they are good until the server starts anew
    #[arg(long, default_value = "/run/amoeba/families.json")]
    pub families: PathBuf,
    /// Where recordings are kept
    #[arg(long, default_value = "/var/lib/amoeba")]
    pub state: PathBuf,
    /// Serve the dish here, a page that shows the families to whoever can reach it. ADDRESS:PORT
    #[arg(long, env = "AMOEBA_DISH")]
    pub dish: Option<SocketAddr>,
}

#[derive(Debug, Serialize, Deserialize, clap::Subcommand)]
#[serde(rename_all = "kebab-case")]
pub enum Order {
    /// Makes a running machine the first of a family
    Adopt {
        machine: String,
        /// A port whose connections may move, each by itself; give it once for each
        #[arg(long = "port", value_name = "PORT", required_unless_present = "groups")]
        ports: Vec<u16>,
        /// A port whose connections belong together: they move all at once or not at all, and newcomers go to where the
        /// others are. PORT,PORT is one group at several ports, FIRST-LAST a group at each of them; give it once for each
        #[arg(long = "group", value_name = "PORTS")]
        #[serde(default)]
        groups: Vec<Named>,
        /// Connections at the ports given with --port belong together when their callers ask for the same: a regular
        /// expression for the first thing a caller says, from its first byte on, with the name of the group in the one
        /// pair of parentheses. 'GET /room/([^ /?]+)' makes a group of each room. The caller has to speak first, and
        /// unencrypted. Callers who say something else stay with the first machine
        #[arg(long = "group-by", value_name = "PATTERN", requires = "ports")]
        #[serde(default)]
        by: Option<Pattern>,
        /// A group, as with --group, that stays with the first machine whatever divides
        #[arg(long = "pin", value_name = "PORTS")]
        #[serde(default)]
        pins: Vec<Named>,
        /// The name of a group that callers ask for, and that stays with the first machine
        #[arg(long = "pin-name", value_name = "NAME", requires = "by")]
        #[serde(default)]
        pin_names: Vec<String>,
        /// The net its callers come by, when it has several
        #[arg(long)]
        net: Option<String>,
        /// It keeps something that has to last. No daughter is retired then unless whoever orders it says --lose-state,
        /// and the watch retires none: what a daughter's groups changed since her division is only with her
        #[arg(long)]
        #[serde(default)]
        stateful: bool,
        /// No member is divided when virtax would take longer than this to write her memory down, at the speed the disk
        /// has right then. Her program can stand nearly still for that long, and about half a minute more
        #[arg(long, value_name = "SECONDS", value_parser = a_while, default_value = "10s")]
        #[serde(default = "family::ten")]
        written_within: u64,
    },
    /// Divides a member in two
    Divide {
        machine: String,
        /// Only this time, in place of what the family was adopted with
        #[arg(long, value_name = "SECONDS", value_parser = a_while)]
        #[serde(default)]
        written_within: Option<u64>,
    },
    /// Moves one caller to a daughter of their own, who can reach nobody else, and records what is said there
    Isolate {
        machine: String,
        /// The caller, as the machine sees them. IP:PORT
        #[arg(long)]
        caller: SocketAddrV4,
        /// Put fakes where secrets are, before the caller hears from her: a file with a secret and a fake of the same
        /// length on each line
        #[arg(long)]
        #[serde(skip)]
        swap: Option<PathBuf>,
        #[arg(skip)]
        pairs: Vec<Pair>,
    },
    /// Shows the families, or the one a machine belongs to
    Family { machine: Option<String> },
    /// Removes a daughter without callers, or lets go of a first machine without daughters
    Retire {
        machine: String,
        /// Send her no newcomers and wait until her last caller has left
        #[arg(long)]
        drain: bool,
        /// Remove her although her family keeps something that has to last. What her groups changed since her division is
        /// lost, and her disks are deleted
        #[arg(long)]
        #[serde(default)]
        lose_state: bool,
    },
    /// Has a family divide by itself when it is busy, and shrink when there is little to do
    Watch {
        /// Any member
        machine: String,
        /// Divide a member who uses more than this of her processors
        #[arg(long, value_parser = percent, default_value = "85%")]
        above: u32,
        /// Retire a daughter when the others could do all the work and stay below this
        #[arg(long, value_parser = percent, default_value = "30%")]
        below: u32,
        /// How long it has to be so
        #[arg(long = "for", value_parser = seconds, default_value = "5s")]
        seconds: u64,
        /// The most members there may be
        #[arg(long, default_value_t = 8)]
        at_most: usize,
        /// From now on, in place of what the family was adopted with
        #[arg(long, value_name = "SECONDS", value_parser = a_while)]
        #[serde(default)]
        written_within: Option<u64>,
        /// Stop watching
        #[arg(long)]
        off: bool,
    },
    /// Shows on the dish what the callers say of themselves: a line of JSON, as `swarm` prints them, or `-` for all lines
    /// that come in
    Heard {
        #[arg(allow_hyphen_values = true)]
        line: String,
    },
}

impl Order {
    /// What has to be done where the order is given, not in the daemon: the secrets are hidden before they are sent.
    pub fn complete(&mut self) -> Result<()> {
        if let Self::Isolate { swap: Some(path), pairs, .. } = self {
            *pairs = secrets(&fs::read(&*path).with_context(|| format!("reading {}", path.display()))?)?;
        }
        Ok(())
    }
}

/// The secrets of a file, hidden. What is wrong with a line is said without saying the line.
fn secrets(text: &[u8]) -> Result<Vec<Pair>> {
    let mut pairs = Vec::new();
    for (at, line) in text.split(|byte| *byte == b'\n').enumerate() {
        let words: Vec<&[u8]> = line.split(u8::is_ascii_whitespace).filter(|word| !word.is_empty()).collect();
        match words[..] {
            [] => {}
            [secret, fake] => pairs.push(Pair::hide(secret, fake)?.with_context(|| {
                format!("line {}: the fake has to differ, and both have one length of {SHORTEST} bytes or more", at + 1)
            })?),
            _ => bail!("line {}: a secret and its fake, with a space between them", at + 1),
        }
    }
    ensure!(!pairs.is_empty(), "the file names no secret");
    Ok(pairs)
}

fn percent(text: &str) -> Result<u32, String> {
    let number = text.strip_suffix('%').unwrap_or(text).parse().ok();
    number.filter(|number| (1..=100).contains(number)).ok_or("a percentage from 1% to 100%".into())
}

fn seconds(text: &str) -> Result<u64, String> {
    text.strip_suffix('s').unwrap_or(text).parse().map_err(|_| "whole seconds, like 5s".into())
}

fn a_while(text: &str) -> Result<u64, String> {
    seconds(text).and_then(|seconds| if seconds > 0 { Ok(seconds) } else { Err("at least 1s".into()) })
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Answer {
    Divided(Division),
    Families(Vec<Shown>),
    Said(String),
    Failed(String),
}

/// A family as `amoeba family` shows it.
#[derive(Debug, Serialize, Deserialize)]
pub struct Shown {
    pub family: Family,
    // Of each member, in the order of the members.
    /// Live callers, if she says.
    pub connections: Vec<Option<usize>>,
    /// Groups she has that callers asked for.
    #[serde(default)]
    pub asked: Vec<usize>,
    /// Percent of her processors in use.
    pub loads: Vec<Option<f64>>,
    /// Packets the programs judged, on this server, and resets the daemon sent since it started.
    pub counts: BTreeMap<String, u64>,
}

/// Which connections belong together, as the owner names them.
struct Together {
    ports: Vec<u16>,
    groups: Vec<Named>,
    pins: Vec<Named>,
    by: Option<Pattern>,
    pin_names: Vec<String>,
    stateful: bool,
    written_within: u64,
}

/// The programs have room for four such families.
const MOST_PORTS: usize = 1024;

/// How often the daemon tends its families.
pub const UPKEEP: Duration = Duration::from_millis(500);

/// How long after a mother could not be told that a daughter is gone she is told again.
const TELL_AGAIN: Duration = Duration::from_secs(5);
/// How often a daemon that has just started tries to finish at once what the one before it left. Then it does so rarely.
const FINISHING: u32 = 5;
/// How long whoever lets go of the first machine waits for that.
const TELLING: Duration = Duration::from_secs(10);

type Turn = Arc<tokio::sync::Mutex<()>>;

pub struct Daemon {
    pub cluster: Cluster,
    pub wire: Arc<Wire>,
    programs: Mutex<Programs>,
    families: Mutex<Vec<Family>>,
    written: PathBuf,
    recorded: PathBuf,
    /// One adoption at a time, or a machine could become the first of two families.
    adopting: tokio::sync::Mutex<()>,
    /// One division or retirement of a family at a time, by the first machine.
    turns: Mutex<HashMap<String, Turn>>,
    resets: Arc<AtomicU64>,
    tended: Mutex<HashMap<String, Tended>>,
    held: Mutex<Held>,
    coming: Mutex<Coming>,
    /// Taps whose machines have not been told yet who moved: until then the copies in them are not reset, or a program
    /// would take half its callers for gone.
    untold: Mutex<BTreeSet<u32>>,
    /// Daughters who are gone, for as long as somebody is busy telling their mothers.
    telling: Mutex<BTreeSet<String>>,
    /// Newcomers who asked for a group when there was no room for another connection. They ask again.
    pub turned_away: AtomicU64,
    /// Packets that did not arrive as they were sent.
    pub damaged: AtomicU64,
    pub dish: Dish,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Daemon {
    pub fn programs(&self) -> MutexGuard<'_, Programs> {
        lock(&self.programs)
    }

    /// What is known of the families from the last look at them.
    pub fn tended(&self) -> MutexGuard<'_, HashMap<String, Tended>> {
        lock(&self.tended)
    }

    /// What was said behind a gate. Never locked before the programs by the same hand.
    pub fn held(&self) -> MutexGuard<'_, Held> {
        lock(&self.held)
    }

    /// Newcomers who have not been given to anybody. Never locked before the programs by the same hand.
    pub fn coming(&self) -> MutexGuard<'_, Coming> {
        lock(&self.coming)
    }

    /// Lets the copies in these machines be until their programs know who moved.
    pub fn spare(&self, taps: impl IntoIterator<Item = u32>) {
        lock(&self.untold).extend(taps);
    }

    /// From here on copies in these machines are reset.
    pub fn spare_no_more(&self, taps: impl IntoIterator<Item = u32>) {
        let taps: BTreeSet<u32> = taps.into_iter().collect();
        lock(&self.untold).retain(|tap| !taps.contains(tap));
    }

    /// Something of the family at this address.
    pub fn family_at<T>(&self, address: Ipv4Addr, what: impl FnOnce(&Family) -> T) -> Option<T> {
        lock(&self.families).iter().find(|family| family.address == address).map(what)
    }

    pub fn families(&self) -> Vec<Family> {
        lock(&self.families).clone()
    }

    /// The tap callers of this address come in by.
    pub fn door_at(&self, address: Ipv4Addr) -> Option<u32> {
        self.family_at(address, Family::door)
    }

    pub fn ids(&self) -> Vec<String> {
        lock(&self.families).iter().map(|family| family.id().to_owned()).collect()
    }

    /// The family as it is now.
    pub fn family_of(&self, machine: &str) -> Result<Family> {
        let families = lock(&self.families);
        let found = families.iter().find(|family| family.member(machine).is_some());
        found.cloned().with_context(|| format!("{machine} belongs to no family: amoeba adopt {machine} --port PORT"))
    }

    pub fn turn_of(&self, machine: &str) -> Result<Turn> {
        let family = self.family_of(machine)?;
        Ok(lock(&self.turns).entry(family.id().to_owned()).or_default().clone())
    }

    /// Changes a family, and writes it down before anybody acts on it.
    pub fn change(&self, id: &str, how: impl FnOnce(&mut Family)) -> Result<()> {
        let mut families = lock(&self.families);
        let mut changed = families.clone();
        how(changed.iter_mut().find(|family| family.id() == id).context("the family is gone")?);
        family::save(&self.written, &changed).context("writing the families down")?;
        *families = changed;
        Ok(())
    }

    fn replace(&self, how: impl FnOnce(&mut Vec<Family>)) -> Result<()> {
        let mut families = lock(&self.families);
        let mut changed = families.clone();
        how(&mut changed);
        family::save(&self.written, &changed).context("writing the families down")?;
        *families = changed;
        Ok(())
    }

    /// Takes up what an earlier daemon left: connections kept flowing meanwhile, by the pinned programs.
    async fn start(places: &Places) -> Result<Arc<Self>> {
        fs::create_dir_all(&places.state)?;
        let written = places.families.clone();
        fs::create_dir_all(written.parent().context("the families need a directory")?)?;
        let programs = Programs::open(&places.pins, &places.state.join("programs.o"))?;
        let families = family::load(&written).with_context(|| format!("reading {}", written.display()))?;
        // A division may have been under way: `finish` tells them.
        let untold = families.iter().flat_map(|family| family.members.iter().map(|member| member.tap)).collect();
        let daemon = Arc::new(Self {
            cluster: Cluster::connect().await?,
            wire: Arc::new(Wire::new().context("a raw socket: is this root?")?),
            programs: Mutex::new(programs),
            families: Mutex::new(families),
            written,
            recorded: places.state.join("recorded"),
            adopting: tokio::sync::Mutex::default(),
            turns: Mutex::default(),
            resets: Arc::default(),
            tended: Mutex::default(),
            held: Mutex::default(),
            coming: Mutex::default(),
            untold: Mutex::new(untold),
            telling: Mutex::default(),
            turned_away: AtomicU64::default(),
            damaged: AtomicU64::default(),
            dish: Dish::default(),
        });
        let reports = daemon.programs().reports("STRAYS")?;
        let behind = daemon.clone();
        let resetting = strays::reset(reports, daemon.wire.clone(), daemon.resets.clone(), move |tap| {
            if lock(&behind.untold).contains(&tap) { None } else { behind.programs().member(tap) }
        });
        tokio::spawn(async move {
            // Without it strays stay, and a division never ends well: better to start again.
            println!("resetting strays has ended: {:?}", resetting.await);
            std::process::exit(1);
        });
        let holding = held::listen(daemon.programs().reports("HELD")?, daemon.clone());
        tokio::spawn(async move {
            // Without it callers wait longer, and nothing is lost.
            println!("holding packets at the gate has ended: {:?}", holding.await);
        });
        daemon.take_up().await?;
        Ok(daemon)
    }

    async fn take_up(self: &Arc<Self>) -> Result<()> {
        // A division was under way. Whoever was behind the gate goes back to the mother: see `Programs::open_gate`.
        let gated: Vec<_> = {
            let owned = self.programs().owned()?;
            owned.into_iter().filter(|(_, owner)| owner.is_gated()).map(|(flow, _)| flow).collect()
        };
        for family in lock(&self.families).iter() {
            let here = family.address.octets();
            let mut programs = self.programs();
            // But where a group is written down for the daughter already, some of it may be hers: then all of it is.
            for flow in gated.iter().filter(|flow| flow.at == here) {
                let home = match family.belongs(flow, programs.owner(flow)) {
                    Belongs::Port(at) => Some(family.groups[at].home),
                    Belongs::Asked(group) => programs.home_of(family.door(), group),
                    Belongs::Alone | Belongs::First => None,
                };
                if let Some(home) = home.filter(|home| programs.owner(flow).is_some_and(|it| it.member != *home)) {
                    programs.open_gate(&[*flow], home)?;
                }
            }
            let lifted = programs.lift(gated.iter().filter(|flow| flow.at == here), family.door())?;
            if lifted > 0 {
                println!("{lifted} connections of {} were behind a gate: they are the mother's again", family.id());
            }
        }
        let families = lock(&self.families).clone();
        for family in families {
            // virtax may still be starting itself, and then the upkeep has to find out who is gone.
            if let Err(error) = self.look_after(&family).await {
                println!("taking up the family {}: {error:#}", family.id());
            }
            // Newcomers may have been waiting for a group.
            if let Ok(family) = self.family_of(family.id()) {
                self.settle(&family, 0..family.groups.len())?;
            }
            for member in
                family.members.iter().filter(|member| member.isolated && programs::name_of(member.tap).is_some())
            {
                self.record(member)?;
            }
            let (daemon, id) = (self.clone(), family.id().to_owned());
            tokio::spawn(async move {
                let mut tries = 0;
                while let Err(error) = daemon.finish(&id).await {
                    if daemon.family_of(&id).is_err() {
                        break;
                    }
                    tries += 1;
                    // At first virtax may still be starting itself. Later on it is one who does not answer.
                    if tries <= FINISHING {
                        println!("finishing what was under way in {id}: {error:#}");
                    }
                    if tries == FINISHING {
                        daemon.spare_no_more(family.members.iter().map(|member| member.tap));
                    }
                    let pause = if tries < FINISHING { 2 } else { 60 };
                    tokio::time::sleep(Duration::from_secs(pause)).await;
                }
                daemon.spare_no_more(family.members.iter().map(|member| member.tap));
            });
        }
        // One who is isolated is left to the upkeep: she may still run.
        let isolated = |tap| self.programs().member(tap).is_some_and(|it| it.is_isolated());
        self.forget_taps(|tap| programs::name_of(tap).is_none() || !isolated(tap))
    }

    /// Takes our programs from those taps nobody is written down for that `may` go. While a division is under way there
    /// is one such tap that may not.
    pub fn forget_taps(&self, may: impl Fn(u32) -> bool) -> Result<()> {
        let taps = self.programs().taps()?;
        let known: BTreeSet<u32> =
            lock(&self.families).iter().flat_map(|family| family.members.iter().map(|member| member.tap)).collect();
        for tap in taps.into_iter().filter(|tap| !known.contains(tap) && may(*tap)) {
            println!("tap {tap} belongs to nobody any more");
            self.programs().dismiss(tap)?;
        }
        Ok(())
    }

    /// Takes out members that are gone. Whoever has her tap still has her connections, whatever virtax is busy with. Of
    /// one without it virtax says whether she hibernates: then she comes back with all of them.
    pub async fn look_after(self: &Arc<Self>, family: &Family) -> Result<()> {
        let there = |member: &Member| {
            // Pins do not outlive a boot, and after one the same number is another machine's.
            programs::name_of(member.tap).is_some()
                && (self.programs().is_member(member.tap) || tap_of(member.address).is_ok_and(|tap| tap == member.tap))
        };
        let (mut away, mut unclear) = (BTreeSet::new(), Ok(()));
        for member in family.members.iter().filter(|member| !there(member)) {
            let sleeps = self.sleeps(family, member).await;
            if *sleeps.as_ref().unwrap_or(&true) {
                away.insert(member.tap);
            }
            unclear = unclear.and(sleeps.map(|_| ()));
        }
        // Whoever was woken in this moment is written down with another tap now, and is looked after the next time.
        if away.contains(&family.door()) {
            return unclear;
        }
        if !there(family.first()) {
            println!("{} is gone, and with her the door of the family", family.id());
            for member in &family.members {
                let runs = member != family.first() && there(member);
                if runs {
                    println!("  {} still runs, and no caller can reach her", member.machine);
                }
                // One who is isolated stays so for as long as she runs.
                if !(runs && member.isolated) {
                    self.programs().dismiss(member.tap)?;
                }
            }
            return self.replace(|families| families.retain(|other| other.id() != family.id()));
        }
        for member in family.members.iter().filter(|member| !away.contains(&member.tap)) {
            if !there(member) {
                let but = if family.stateful { " and what was changed in her since her division" } else { "" };
                println!("{} is gone, and with her the connections she had{but}", member.machine);
                self.programs().dismiss(member.tap)?;
                self.change(family.id(), |family| family.take_out(&member.machine))?;
            } else if !self.programs().is_member(member.tap) {
                println!("{} is a member again", member.machine);
                self.bring_in(family, member)?;
            }
        }
        unclear
    }

    /// Whether a member without a tap is only asleep, or was and has just been woken. Her callers wait all the while: what
    /// they say goes to a tap that is not there.
    async fn sleeps(self: &Arc<Self>, family: &Family, member: &Member) -> Result<bool> {
        let she = self.cluster.look_up(&member.machine).await;
        let she = she.with_context(|| format!("{} has no tap, and virtax does not say why", member.machine))?;
        // Of one who is removed there is nothing left, and one who was stopped has lost her connections.
        let Some(she) = she.filter(|she| she.phase != Phase::Stopped) else { return Ok(false) };
        if !member.asleep {
            if she.phase != Phase::Hibernated && she.wanted != Phase::Hibernated {
                return Ok(false);
            }
            println!("{} hibernates, and her callers wait until she is woken", member.machine);
            self.change(family.id(), |family| {
                if let Some(she) = family.member_mut(&member.machine) {
                    she.asleep = true;
                }
            })?;
            self.take_back(member.tap);
        }
        if let Some(tap) = tap_of(member.address).ok().filter(|tap| *tap != member.tap) {
            self.wake(family, member, tap).await?;
        }
        Ok(true)
    }

    /// Gives a member who was woken what she had, at the tap she has now.
    async fn wake(self: &Arc<Self>, family: &Family, member: &Member, tap: u32) -> Result<()> {
        let door = if member.tap == family.door() { tap } else { family.door() };
        let she = programs::Member::new(door, family.address, member.address, member.isolated);
        self.halt_for_the_woken(family, tap, door);
        let attach = self.programs().wake(member.tap, tap, she)?;
        attach()?;
        if member.tap == family.door() {
            self.coming().moves(member.tap, tap);
        }
        // Until here all of it is done again when it fails.
        self.change(family.id(), |family| family.wake(&member.machine, tap))?;
        println!("{} was woken, and has her callers back", member.machine);
        if let Some(tended) = self.tended().get_mut(family.id())
            && let Some(callers) = tended.callers.remove(&member.tap)
        {
            tended.callers.insert(tap, callers);
        }
        let family = self.family_of(family.id())?;
        // Her clock has stood still.
        let taken = self.take_newcomers(&family, [tap; 2]).await;
        self.halt_nobody(&family);
        if member.isolated {
            self.record(&Member { tap, ..member.clone() })?;
        }
        taken
    }

    /// Attaches the programs to a member's tap. From here she can answer in the family's name.
    pub fn bring_in(&self, family: &Family, member: &Member) -> Result<()> {
        let attach = {
            let mut programs = self.programs();
            if member.tap == family.door() {
                programs.send_newcomers(member.tap, family.alone(), ANYBODY)?;
                // Not before those are written down who are there already.
                programs.send_newcomers(member.tap, family.asks.iter().flat_map(|asks| &asks.ports), WAIT)?;
                for group in &family.groups {
                    programs.send_newcomers(member.tap, &group.ports, group.home)?;
                }
                programs.set_homes(member.tap, [Home { tap: member.tap, callers: 0 }])?;
            }
            let she = programs::Member::new(family.door(), family.address, member.address, member.isolated);
            programs.admit(member.tap, she)?
        };
        attach()
    }

    /// Records all that passes at a member's tap, for as long as she is there.
    pub fn record(&self, member: &Member) -> Result<PathBuf> {
        let path = self.recorded.join(format!("{}.pcap", member.machine));
        record::record(member.tap, &path).with_context(|| format!("recording to {}", path.display()))?;
        Ok(path)
    }

    /// Looks after every family, but for one that is dividing: a division looks after its own.
    async fn look_after_all(self: &Arc<Self>) {
        let families = lock(&self.families).clone();
        for family in families {
            let Ok(turn) = self.turn_of(family.id()) else { continue };
            let Ok(_turn) = turn.try_lock() else { continue };
            // As it is now that nobody else changes it.
            let Ok(family) = self.family_of(family.id()) else { continue };
            if let Err(error) = self.look_after(&family).await {
                println!("looking after {}: {error:#}", family.id());
            }
        }
    }

    /// Where others can call a member and mean her alone. The first machine's own address is the family's, and every
    /// daughter holds that herself: with one net only, she cannot be called by her daughters.
    async fn alone_at(&self, family: &Family, member: &str) -> Result<Option<Alone>> {
        let member = family.member(member).with_context(|| format!("{member} is no member any more"))?;
        if member.tap != family.door() {
            return Ok(Some(Alone { address: member.address, net: None }));
        }
        let first = self.cluster.machine(&member.machine).await?;
        let others = first.shape.nets().filter(|net| net.name != family.net);
        let at =
            |net: &Net| Some(Alone { address: net.address.as_deref()?.parse().ok()?, net: Some(net.name.clone()) });
        Ok(others.filter_map(at).next())
    }

    /// The last thing in a division: her daughter can call her now.
    pub async fn settled(&self, family: &Family, daughter: &Member) -> Result<()> {
        // Her mother may be gone by now, if the daemon died meanwhile.
        let mother = match &daughter.mother {
            Some(mother) if !daughter.isolated => self.alone_at(family, mother).await.ok().flatten(),
            _ => None,
        };
        let first = if daughter.isolated { None } else { self.alone_at(family, family.id()).await? };
        self.cluster.settled(&daughter.machine, mother, first).await.map(drop)
    }

    /// Has the owner's command run in the mothers of daughters who are gone. It is tried until it succeeds: what it
    /// clears away may cost her more the longer it stays.
    pub fn tell_of_the_gone(self: &Arc<Self>, family: &Family) {
        for she in family.gone.iter().filter(|she| lock(&self.telling).insert(she.machine.clone())) {
            let (daemon, she, id) = (self.clone(), she.clone(), family.id().to_owned());
            tokio::spawn(async move {
                let mut failed = false;
                while let Ok(family) = daemon.family_of(&id) {
                    let mother = family.mother_of(&she);
                    match daemon.cluster.gone(mother, family.address, &she).await {
                        Ok(_) => {
                            let told = daemon.change(&id, |family| family.gone.retain(|it| it.machine != she.machine));
                            if told.is_ok() {
                                break;
                            }
                        }
                        Err(error) if !failed => println!("telling {mother} that {} is gone: {error:#}", she.machine),
                        Err(_) => {}
                    }
                    failed = true;
                    tokio::time::sleep(TELL_AGAIN).await;
                }
                lock(&daemon.telling).remove(&she.machine);
            });
        }
    }

    /// What a division still had to do when the daemon died: tell, reap, release, sweep. Does nothing when there was
    /// none. Each member is asked by herself: one who does not answer holds up no other.
    async fn finish(self: &Arc<Self>, id: &str) -> Result<()> {
        let turn = self.turn_of(id)?;
        let _turn = turn.lock().await;
        let family = Arc::new(self.family_of(id)?);
        let mut finishing = JoinSet::new();
        for member in family.members.clone() {
            let (daemon, family) = (self.clone(), family.clone());
            finishing.spawn(async move {
                let done = daemon.finish_with(&family, &member).await;
                done.with_context(|| member.machine)
            });
        }
        let done = finishing.join_all().await;
        // Last: strays matter to callers, a machine too many does not.
        let removed = self.cluster.sweep(id, &family.machines()).await?;
        if !removed.is_empty() {
            println!("left behind and removed: {removed:?}");
        }
        done.into_iter().collect()
    }

    async fn finish_with(&self, family: &Family, member: &Member) -> Result<()> {
        // Whether she answers at all shows soon. The owner's command may take its time.
        let report = self.cluster.report(&member.machine).await?;
        let last = family.last_born();
        // Callers may be waiting for it. Nobody knows whose division was called off, and whoever had none does nothing.
        if family.divisions > 0 {
            let hers = last.filter(|last| last.mother.as_ref() == Some(&member.machine));
            if let Err(error) = self.cluster.after(&member.machine, family.divisions, hers).await {
                println!("{}, after a division: {error:#}", member.machine);
            }
        }
        // Whoever came last came by the division that was under way, if one was.
        if let Some(last) = family.members.last().filter(|last| last.mother.is_some())
            && let copies = self.copies(family, member).await?
            && !copies.is_empty()
            && let Err(error) = self.tell_who_moved(family, member, last, &copies).await
        {
            println!("{} does not hear who moved: {error:#}", member.machine);
        }
        self.spare_no_more([member.tap]);
        let borrowed = report.borrowed.iter().filter_map(|address| address.parse().ok()).collect();
        let (rounds, left) = self.reap(family, &[(member, &borrowed)]).await?;
        if rounds > 0 {
            println!("{} had strays: {left} left after {rounds} rounds", member.machine);
        }
        self.cluster.release(&member.machine).await?;
        // Whoever has settled already does nothing.
        if member.mother.is_some()
            && let Err(error) = self.settled(family, member).await
        {
            println!("{} cannot settle: {error:#}", member.machine);
        }
        Ok(())
    }

    async fn adopt(
        self: &Arc<Self>,
        machine: &str,
        Together { ports, groups, pins, by, pin_names, stateful, written_within }: Together,
        net: Option<&str>,
    ) -> Result<Answer> {
        let mut all = BTreeSet::new();
        let grouped = groups.iter().chain(&pins).flat_map(|named| named.0.iter().flatten());
        for port in ports.iter().chain(grouped) {
            ensure!(all.insert(*port), "port {port} is named twice: its connections belong to one group or to none");
        }
        ensure!(all.len() <= MOST_PORTS, "a family has at most {MOST_PORTS} ports");
        let _alone = self.adopting.lock().await;
        // One that is gone may have had the address this one has now.
        self.look_after_all().await;
        ensure!(self.family_of(machine).is_err(), "{machine} belongs to a family already");
        let it = self.cluster.machine(machine).await?;
        ensure!(
            cluster::has_service(&it),
            "{machine} does not have the guest service amoeba: give it with vx machine create --service amoeba"
        );
        let (net, address) = cluster::net_of(&it, net)?;
        // Asked before anything is changed: without an answer she could never divide.
        self.cluster.sockets(machine).await?;
        let tap = tap_of(address)?;
        let first = Member {
            machine: machine.into(),
            address,
            tap,
            generation: 0,
            mother: None,
            leaving: false,
            isolated: false,
            division: 0,
            asleep: false,
        };
        let group = |pinned| move |ports| Group { ports, home: tap, pinned };
        let each = |named: Vec<Named>| named.into_iter().flat_map(|named| named.0);
        let groups = each(groups).map(group(false)).chain(each(pins).map(group(true))).collect();
        let pinned = pin_names.into_iter().collect();
        let asks = by.map(|by| Asks { ports: ports.into_iter().collect(), by, pinned });
        if let Some(asks) = &asks {
            self.cluster.cookies(machine, &asks.ports, false).await.context("having her answer with SYN cookies")?;
        }
        let family = Family {
            address,
            net,
            ports: all,
            groups,
            asks,
            members: vec![first],
            watch: None,
            divisions: 0,
            gone: vec![],
            stateful,
            written_within,
        };
        self.bring_in(&family, family.first())?;
        self.replace(|families| families.push(family.clone()))?;
        let turn = self.turn_of(machine)?;
        let _turn = turn.lock().await;
        if let Err(error) = self.begin_to_ask(&family).await {
            self.let_go(&family).await?;
            return Err(error);
        }
        let alone: Vec<String> = family.alone().map(|port| port.to_string()).collect();
        let but = if stateful && !alone.is_empty() {
            format!(
                ". Callers at {} belong to no group: whoever comes back there may get to a member who does not know what \
                 they did before",
                alone.join(", ")
            )
        } else {
            String::new()
        };
        Ok(Answer::Said(format!("{machine} is the first of a family at {address}{but}")))
    }

    /// Waits for a while until the mothers of all who are gone have been told, and returns of whom they have not.
    async fn all_told(self: &Arc<Self>, family: &Family) -> Vec<String> {
        self.tell_of_the_gone(family);
        let start = Instant::now();
        loop {
            let left = self.family_of(family.id()).map(|family| family.gone).unwrap_or_default();
            if left.is_empty() || start.elapsed() > TELLING {
                return left.into_iter().map(|she| she.machine).collect();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// A family of one is none any more.
    async fn let_go(self: &Arc<Self>, family: &Family) -> Result<()> {
        self.hand_over(family).await?;
        self.programs().dismiss(family.door())?;
        self.replace(|families| families.retain(|other| other.id() != family.id()))?;
        match &family.asks {
            Some(asks) => self.cluster.cookies(family.id(), &asks.ports, true).await.map(drop),
            None => Ok(()),
        }
        .context("she is let go of, but her kernel still answers with SYN cookies")
    }

    /// The live callers of a member: connections to the family address that are hers.
    pub async fn callers(&self, family: &Family, member: &Member) -> Result<usize> {
        let sockets = self.cluster.sockets(&member.machine).await?;
        let programs = self.programs();
        let hers =
            sockets.iter().filter(|socket| family.is_caller(member.tap, socket, programs.owner(&(**socket).into())));
        Ok(hers.count())
    }

    async fn retire(self: &Arc<Self>, machine: &str, drain: bool, lose_state: bool) -> Result<Answer> {
        let turn = self.turn_of(machine)?;
        let turn = turn.lock().await;
        let family = self.family_of(machine)?;
        let member = family.member(machine).context("she is no member any more")?;
        if member == family.first() {
            ensure!(
                family.members.len() == 1,
                "{machine} is the first of her family, and has daughters: retire them first"
            );
            // Afterwards nobody could tell her any more.
            let untold = self.all_told(&family).await;
            self.let_go(&family).await?;
            let but = if untold.is_empty() { "" } else { ", and her command for these who are gone has failed: " };
            return Ok(Answer::Said(format!("{machine} is a machine like any other again{but}{}", untold.join(", "))));
        }
        ensure!(!family.stateful || lose_state, self.what_goes_with(&family, member));
        let callers = self.callers(&family, member).await?;
        ensure!(drain || callers == 0, "{machine} has {callers} callers: wait for them with --drain");
        self.leave(family.id(), machine, true)?;
        drop(turn);
        // The upkeep removes her, also when nobody waits for it.
        loop {
            tokio::time::sleep(Duration::from_millis(50)).await;
            match self.family_of(machine) {
                Err(_) => return Ok(Answer::Said(format!("{machine} is retired"))),
                Ok(family) if family.member(machine).is_some_and(|member| !member.leaving) => {
                    bail!("{machine} stays: the family is busy")
                }
                Ok(_) => {}
            }
        }
    }

    /// Why a daughter of a family that keeps something is not retired just like that.
    fn what_goes_with(&self, family: &Family, member: &Member) -> String {
        let asked = self.programs().groups_at(family.door()).iter().filter(|(_, home)| *home == member.tap).count();
        let ports = family.groups_of(member.tap).into_iter().map(|at| family.groups[at].to_string());
        let mut hers: Vec<String> = ports.map(|ports| format!("the group at {ports}")).collect();
        match asked {
            0 => {}
            1 => hers.push("1 group that was asked for".into()),
            _ => hers.push(format!("{asked} groups that were asked for")),
        }
        let hers = if hers.is_empty() { "no group".into() } else { hers.join(", ") };
        format!(
            "{} has {hers}, and her family keeps something that has to last. What was changed in her since her division is \
             only in her memory and on her disks, and goes with them: save it first. --lose-state retires her all the same",
            member.machine
        )
    }

    /// Has a daughter leave the family once nobody calls her, or stay after all.
    pub fn leave(&self, id: &str, machine: &str, leaving: bool) -> Result<()> {
        let member = self.family_of(id)?.member(machine).context("she is no member any more")?.clone();
        self.change(id, |family| {
            family.members.iter_mut().filter(|member| member.machine == machine).for_each(|it| it.leaving = leaving);
        })?;
        if leaving { self.programs().turn_away(member.tap) } else { Ok(()) }
    }

    fn watch(&self, machine: &str, watch: Option<Watch>, within: Option<u64>) -> Result<Answer> {
        let id = self.family_of(machine)?.id().to_owned();
        if let Some(watch) = &watch {
            ensure!(watch.at_most <= MOST_HOMES, "a family has at most {MOST_HOMES} members");
            ensure!(
                watch.below < watch.above,
                "--below has to be less than --above, or the family never comes to rest"
            );
        }
        let said = match &watch {
            Some(it) => format!(
                "the family of {id} divides above {}% and shrinks below {}%, after {} s, up to {} members",
                it.above, it.below, it.seconds, it.at_most
            ),
            None => format!("the family of {id} is not watched"),
        };
        self.change(&id, |family| {
            family.watch = watch;
            family.written_within = within.unwrap_or(family.written_within);
        })?;
        // Whoever says it anew does not wait for what went wrong before.
        self.tended().entry(id).or_default().begin_anew();
        Ok(Answer::Said(said))
    }

    async fn show(&self, machine: Option<&str>) -> Result<Answer> {
        let families = match machine {
            Some(machine) => vec![self.family_of(machine)?],
            None => lock(&self.families).clone(),
        };
        let mut shown = Vec::new();
        for family in families {
            let seen = self.seen(&family).await;
            let (connections, asked, counts) = {
                let programs = self.programs();
                let callers = |member: &Member| {
                    let live = &seen[&member.tap].as_ref().ok()?.live;
                    let owner = |socket: &Socket| programs.owner(&(*socket).into());
                    Some(live.iter().filter(|socket| family.is_caller(member.tap, socket, owner(socket))).count())
                };
                let connections = family.members.iter().map(callers).collect();
                let groups = programs.groups_at(family.door());
                let asked = |member: &Member| groups.iter().filter(|(_, home)| *home == member.tap).count();
                (connections, family.members.iter().map(asked).collect(), programs.counts()?)
            };
            let loads = {
                let tended = self.tended();
                let loads = tended.get(family.id()).map(|tended| &tended.loads);
                family.members.iter().map(|member| loads?.get(&member.tap).copied()).collect()
            };
            let mut counts: BTreeMap<String, u64> =
                counts.into_iter().map(|(name, count)| (name.to_owned(), count)).collect();
            counts.insert("resets".into(), self.resets.load(Ordering::Relaxed));
            counts.insert("turned_away".into(), self.turned_away.load(Ordering::Relaxed));
            counts.insert("damaged".into(), self.damaged.load(Ordering::Relaxed));
            shown.push(Shown { connections, asked, loads, counts, family });
        }
        Ok(Answer::Families(shown))
    }

    async fn obey(self: &Arc<Self>, order: Order) -> Answer {
        let done = match order {
            Order::Adopt { machine, ports, groups, pins, by, pin_names, net, stateful, written_within } => {
                let how = Together { ports, groups, pins, by, pin_names, stateful, written_within };
                self.adopt(&machine, how, net.as_deref()).await
            }
            Order::Divide { machine, written_within } => {
                self.divide(&machine, &Who::Half, written_within).await.map(Answer::Divided)
            }
            Order::Isolate { machine, caller, pairs, .. } => {
                self.divide(&machine, &Who::One(caller, pairs), None).await.map(Answer::Divided)
            }
            Order::Family { machine } => self.show(machine.as_deref()).await,
            Order::Retire { machine, drain, lose_state } => self.retire(&machine, drain, lose_state).await,
            Order::Heard { line } => serde_json::from_str(&line).context("the line is no JSON").map(|said| {
                self.dish.hear(said);
                Answer::Said("shown".into())
            }),
            Order::Watch { machine, off: true, .. } => self.watch(&machine, None, None),
            Order::Watch { machine, above, below, seconds, at_most, written_within, .. } => {
                self.watch(&machine, Some(Watch { above, below, seconds, at_most }), written_within)
            }
        };
        done.unwrap_or_else(|error| Answer::Failed(format!("{error:#}")))
    }

    /// One order a connection: a line of JSON each way. An order that was given is carried out, even when whoever gave
    /// it does not wait.
    async fn hear(self: Arc<Self>, stream: UnixStream) -> Result<()> {
        let (from, mut to) = stream.into_split();
        let mut line = String::new();
        BufReader::new(from).read_line(&mut line).await?;
        let order: Order = serde_json::from_str(&line)?;
        let answer = tokio::spawn(async move { self.obey(order).await }).await?;
        to.write_all(serde_json::to_string(&answer)?.as_bytes()).await?;
        Ok(to.write_all(b"\n").await?)
    }
}

pub async fn serve(places: Places, socket: PathBuf) -> Result<()> {
    let daemon = Daemon::start(&places).await?;
    fs::create_dir_all(socket.parent().context("the socket needs a directory")?)?;
    match fs::remove_file(&socket) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    // Whoever may write here can divide and remove machines.
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    let behind = daemon.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(UPKEEP).await;
            behind.tend_all();
        }
    });
    tokio::spawn(daemon.clone().wait_for_the_woken());
    if let Some(address) = places.dish {
        let serving = daemon.clone().serve_dish(address);
        tokio::spawn(async move {
            // The families do not need it.
            println!("the dish is not served: {:?}", serving.await);
        });
    }
    println!("amoeba {} takes orders at {}", env!("CARGO_PKG_VERSION"), socket.display());
    loop {
        let (stream, _) = listener.accept().await?;
        let daemon = daemon.clone();
        tokio::spawn(async move {
            if let Err(error) = daemon.hear(stream).await {
                println!("an order that could not be answered: {error:#}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_hidden_and_never_said() {
        let pairs = secrets(b"hunter2-hunter2 FAKE-FAKE-FAKE-\n\n  another-secret\tanother-faking\n").unwrap();
        assert_eq!(pairs.len(), 2);
        assert!(!serde_json::to_string(&pairs).unwrap().contains("hunter2"));
        let shown = |text: &[u8]| format!("{:#}", secrets(text).unwrap_err());
        for wrong in ["hunter2-hunter2 short", "hunter2-hunter2", "hunter2-hunter2 hunter2-hunter2", "a b c"] {
            assert!(shown(wrong.as_bytes()).starts_with("line 1: "));
            assert!(!shown(wrong.as_bytes()).contains("hunter2"));
        }
        assert!(secrets(b"\n").is_err());
    }
}
