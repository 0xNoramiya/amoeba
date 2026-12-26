// SPDX-License-Identifier: Apache-2.0
//! The guest service: virtax's init tells it that the machine started from a point, `amoebad` tells it which family.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, io};

use serde::Deserialize;
use tokio::net::UnixListener;
use tokio_stream::wrappers::UnixListenerStream;
use tonic::{Request, Response, Status};

use crate::proto::amoeba::newborn_server::{Newborn, NewbornServer};
use crate::proto::amoeba::{
    CookiesAnswer, CookiesRequest, PrepareAnswer, PrepareRequest, ReleaseAnswer, ReleaseRequest, ReportAnswer,
    ReportRequest, Socket, SocketsAnswer, SocketsRequest, SwapAnswer, SwapRequest,
};
use crate::proto::init::guest_server::{Guest, GuestServer};
use crate::proto::init::{ConfigureAnswer, ConfigureRequest, HookAnswer, HookRequest, Moment};
use crate::{cookies, fresh, links, program, sockets, swap};

/// How long a note is good for when `amoebad` does not say.
const NOTE: Duration = Duration::from_secs(60);
/// How long a birth waits for the program's own command. virtax waits five seconds for all of the hook.
const ON_BORN: Duration = Duration::from_secs(2);
const PROC: &str = "/proc";

/// What a machine may set for itself, as JSON.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Config {
    /// A command to run where the program runs, once a daughter is born.
    #[serde(default)]
    on_born: Vec<String>,
}

/// What the mother was told. Her daughter wakes up knowing it, being a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Note {
    family: Ipv4Addr,
    generation: u32,
    good_until: SystemTime,
}

#[derive(Debug, Default)]
struct State {
    config: Config,
    note: Option<Note>,
    /// Where the mother's programs keep their generators, found before her callers had to wait.
    found: Option<fresh::Found>,
    born: Option<ReportAnswer>,
    /// What was set for SYN cookies before we set it, by network namespace.
    before: BTreeMap<PathBuf, cookies::Before>,
}

impl State {
    /// Takes the note, if there is one and it is still good: what is left without one is a copy somebody else made.
    fn wake(&mut self, now: SystemTime) -> Option<Note> {
        self.born = None;
        self.note.take().filter(|note| now <= note.good_until)
    }

    /// How the birth went. A daughter whose hook has not run yet still has her mother's report, and her mother's note
    /// too: with a note there is no report.
    fn report(&self) -> ReportAnswer {
        match (&self.note, &self.born) {
            (None, Some(born)) => born.clone(),
            _ => ReportAnswer::default(),
        }
    }
}

#[derive(Clone, Default)]
pub struct Service(Arc<Mutex<State>>);

impl Service {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn birth(&self) {
        let (note, config, found) = {
            let mut state = self.state();
            (state.wake(SystemTime::now()), state.config.clone(), std::mem::take(&mut state.found))
        };
        // Without a note they can be from long ago.
        let found = found.filter(|_| note.is_some());
        let search_again = found.is_some();
        let family = note.clone();
        let mut report = tokio::task::spawn_blocking(move || first_things(family.as_ref(), found.as_ref()))
            .await
            .unwrap_or_else(|error| ReportAnswer { failed: vec![error.to_string()], ..Default::default() });
        if let Some(note) = note {
            let program = program::find(Path::new(PROC));
            if let Err(error) = leave_word(program, &note) {
                report.failed.push(format!("writing /run/amoeba/born: {error}"));
            }
            if !config.on_born.is_empty()
                && let Err(error) = on_born(program, &config.on_born, &note).await
            {
                report.failed.push(format!("on_born: {error}"));
            }
        }
        report.born = true;
        println!("born: {report:?}");
        self.state().born = Some(report);
        if search_again {
            // For what was made between the search and the capture.
            aside(SOME_TIME, || println!("searched again: {:?}", fresh::fresh(Path::new(PROC))));
        }
    }
}

/// How much the program goes first. With 5 it keeps three quarters of a processor both want, with 19 nearly all of it:
/// then something long never ends while the program is busy, which is just when machines divide.
const SOON: i32 = 5;
const SOME_TIME: i32 = 19;

fn aside(nice: i32, work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        // SAFETY: a call without pointers. 0 is the thread that calls.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) };
        work();
    });
}

/// The four things, in their order: the ARP rule, the family address, the borrowed ones, fresh randomness.
fn first_things(note: Option<&Note>, found: Option<&fresh::Found>) -> ReportAnswer {
    let mut report = ReportAnswer::default();
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
    if let Some(note) = note {
        let start = Instant::now();
        match links::hold(note.family) {
            Ok(held) => {
                report.family = note.family.to_string();
                report.generation = note.generation;
                report.borrowed = held.borrowed.iter().map(ToString::to_string).collect();
                report.failed = held.failed;
            }
            Err(error) => report.failed.push(format!("holding {}: {error}", note.family)),
        }
        report.hold_ms = ms(start);
    }
    let start = Instant::now();
    let proc = Path::new(PROC);
    match found.map_or_else(|| fresh::fresh(proc), |found| Ok(fresh::freshen(proc, found))) {
        Ok(done) => {
            (report.processes, report.wiped, report.generators) = (done.processes, done.wiped, done.generators);
            report.stale = done.stale;
        }
        Err(error) => report.stale.push(format!("all of them: {error}")),
    }
    report.fresh = report.stale.is_empty();
    report.fresh_ms = ms(start);
    report
}

/// Leaves `/run/amoeba/born` for the program, whole at once.
fn leave_word(program: Option<i32>, note: &Note) -> io::Result<()> {
    let place = program::sees(program, "/run/amoeba");
    fs::create_dir_all(&place)?;
    let text = serde_json::json!({ "family": note.family, "generation": note.generation });
    fs::write(place.join(".born"), format!("{text}\n"))?;
    fs::rename(place.join(".born"), place.join("born"))
}

async fn on_born(program: Option<i32>, words: &[String], note: &Note) -> io::Result<()> {
    let mut command = match program {
        Some(pid) => {
            let mut command = tokio::process::Command::new("/proc/self/exe");
            command.arg("within").arg(pid.to_string()).args(words);
            command
        }
        None => {
            let mut command = tokio::process::Command::new(&words[0]);
            command.args(&words[1..]);
            command
        }
    };
    command
        .env("AMOEBA_FAMILY", note.family.to_string())
        .env("AMOEBA_GENERATION", note.generation.to_string())
        .stdin(Stdio::null());
    let mut child = command.spawn()?;
    match tokio::time::timeout(ON_BORN, child.wait()).await {
        Ok(status) => match status? {
            status if status.success() => Ok(()),
            status => Err(io::Error::other(status.to_string())),
        },
        Err(_) => Err(io::Error::other(format!("still running after {ON_BORN:?}, left to it"))),
    }
}

fn family(text: &str) -> Result<Ipv4Addr, Status> {
    text.parse().map_err(|_| Status::invalid_argument(format!("{text:?} is no IPv4 address")))
}

#[tonic::async_trait]
impl Guest for Service {
    async fn configure(&self, request: Request<ConfigureRequest>) -> Result<Response<ConfigureAnswer>, Status> {
        let text = request.into_inner().config;
        let config: Option<Config> = serde_json::from_str(if text.is_empty() { "null" } else { &text })
            .map_err(|error| Status::invalid_argument(format!("newborn's config: {error}")))?;
        self.state().config = config.unwrap_or_default();
        Ok(Response::new(ConfigureAnswer { configured: true }))
    }

    async fn hook(&self, request: Request<HookRequest>) -> Result<Response<HookAnswer>, Status> {
        if request.into_inner().moment() == Moment::HookAfterStartFromPoint {
            self.birth().await;
        }
        Ok(Response::new(HookAnswer { done: true }))
    }
}

#[tonic::async_trait]
impl Newborn for Service {
    async fn prepare(&self, request: Request<PrepareRequest>) -> Result<Response<PrepareAnswer>, Status> {
        let request = request.into_inner();
        let (tell, found) = tokio::sync::oneshot::channel();
        aside(SOON, || {
            let found = fresh::find(Path::new(PROC), || !tell.is_closed());
            drop(tell.send(found));
        });
        let found = found.await.map_err(|_| Status::internal("the search ended early"))??;
        if !found.unsearched.is_empty() {
            let why = found.unsearched.join("; ");
            return Err(Status::failed_precondition(format!("a daughter would draw the same random numbers: {why}")));
        }
        let processes = found.places.len() as u32;
        let good_for = if request.seconds == 0 { NOTE } else { Duration::from_secs(request.seconds.into()) };
        let note = Note {
            family: family(&request.family)?,
            generation: request.generation,
            good_until: SystemTime::now() + good_for,
        };
        {
            let mut state = self.state();
            (state.note, state.found) = (Some(note), Some(found));
        }
        Ok(Response::new(PrepareAnswer { processes }))
    }

    async fn report(&self, _: Request<ReportRequest>) -> Result<Response<ReportAnswer>, Status> {
        Ok(Response::new(self.state().report()))
    }

    async fn sockets(&self, _: Request<SocketsRequest>) -> Result<Response<SocketsAnswer>, Status> {
        let seen = sockets::all(Path::new(PROC))?;
        let list = |sockets: BTreeSet<sockets::Socket>| {
            let socket = |socket: sockets::Socket| Socket {
                here: socket.here.to_bits(),
                port: socket.port.into(),
                there: socket.there.to_bits(),
                there_port: socket.there_port.into(),
            };
            sockets.into_iter().map(socket).collect()
        };
        Ok(Response::new(SocketsAnswer {
            sockets: list(seen.live),
            passing: list(seen.passing),
            clock: sockets::clock(),
        }))
    }

    async fn release(&self, _: Request<ReleaseRequest>) -> Result<Response<ReleaseAnswer>, Status> {
        // Only what was borrowed at her own birth: a machine may have addresses of its own on `lo`.
        let borrowed = {
            let mut state = self.state();
            (state.note, state.found) = (None, None);
            state.born.as_mut().map(|born| std::mem::take(&mut born.borrowed)).unwrap_or_default()
        };
        let borrowed: Vec<Ipv4Addr> = borrowed.iter().filter_map(|address| address.parse().ok()).collect();
        Ok(Response::new(ReleaseAnswer { released: links::release(&borrowed)? }))
    }

    async fn cookies(&self, request: Request<CookiesRequest>) -> Result<Response<CookiesAnswer>, Status> {
        let CookiesRequest { ports, off } = request.into_inner();
        let ports: Vec<u16> = ports.into_iter().filter_map(|port| port.try_into().ok()).collect();
        let mut state = self.state();
        if off {
            cookies::off(Path::new(PROC), &std::mem::take(&mut state.before))?;
        } else {
            // virtax passes on the words of this status. Of an unknown error it says that nobody answers.
            let refused = |error: std::io::Error| Status::failed_precondition(error.to_string());
            for (space, before) in cookies::on(Path::new(PROC), &ports).map_err(refused)? {
                // Asked twice, the second time finds what we set ourselves.
                state.before.entry(space).or_insert(before);
            }
        }
        Ok(Response::new(CookiesAnswer {}))
    }

    async fn swap(&self, request: Request<SwapRequest>) -> Result<Response<SwapAnswer>, Status> {
        let pairs = request.into_inner().pairs.into_iter();
        let pairs: Option<Vec<_>> = pairs.map(|it| swap::Pair::new(it.mask, it.masked, it.fake)).collect();
        let pairs = pairs.ok_or_else(|| {
            Status::invalid_argument("a secret and its fake have one length, and eight bytes or more")
        })?;
        let done = tokio::task::spawn_blocking(move || swap::swap(Path::new(PROC), &pairs))
            .await
            .map_err(|error| Status::internal(error.to_string()))??;
        println!("swapped: {done:?}");
        let swap::Swapped { in_files, in_memory, passes, left } = done;
        Ok(Response::new(SwapAnswer { in_files, in_memory, passes, left }))
    }
}

/// Serves on the socket init names.
pub async fn serve(socket: &Path) -> anyhow::Result<()> {
    match fs::remove_file(socket) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let listener = UnixListener::bind(socket)?;
    println!("newborn {} listens on {}", env!("CARGO_PKG_VERSION"), socket.display());
    let service = Service::default();
    tonic::transport::Server::builder()
        .add_service(GuestServer::new(service.clone()))
        .add_service(NewbornServer::new(service))
        .serve_with_incoming(UnixListenerStream::new(listener))
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: SystemTime = SystemTime::UNIX_EPOCH;

    fn mother() -> State {
        let family = Ipv4Addr::new(10, 64, 0, 3);
        State {
            note: Some(Note { family, generation: 2, good_until: NOW + NOTE }),
            born: Some(ReportAnswer { born: true, generation: 1, ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn a_daughter_wakes_up_knowing_her_family_once() {
        let mut daughter = mother();
        assert_eq!(daughter.wake(NOW).map(|note| note.generation), Some(2));
        assert_eq!(daughter.wake(NOW), None);
    }

    #[test]
    fn a_copy_made_long_after_belongs_to_nobody() {
        assert_eq!(mother().wake(NOW + NOTE + Duration::from_secs(1)), None);
    }

    #[test]
    fn a_daughter_does_not_pass_on_her_mothers_report_as_her_own() {
        let mut daughter = mother();
        assert!(!daughter.report().born, "before the hook");
        daughter.wake(NOW);
        assert!(!daughter.report().born, "while she is being born");
    }

    #[tokio::test]
    async fn a_config_is_none_or_ours() {
        let service = Service::default();
        let configure = async |config: &str| {
            service.configure(Request::new(ConfigureRequest { config: config.into(), machine: "mch_1".into() })).await
        };
        assert!(configure("null").await.is_ok());
        assert!(configure(r#"{"on_born": ["/bin/true"]}"#).await.is_ok());
        assert!(configure(r#"{"on_bron": ["/bin/true"]}"#).await.is_err());
        assert_eq!(service.state().config.on_born, ["/bin/true"]);
    }
}
