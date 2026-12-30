// SPDX-License-Identifier: Apache-2.0
//! The guest service. virtax's init tells it that the machine was started from a point, and `amoebad` tells it for
//! which family.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, io};

use serde::Deserialize;
use tokio::net::UnixListener;
use tokio_stream::wrappers::UnixListenerStream;
use tonic::{Request, Response, Status};

use crate::hooks::{self, Hook};
use crate::proto::amoeba::newborn_server::{Newborn, NewbornServer};
use crate::proto::amoeba::{
    AfterAnswer, AfterRequest, BeforeAnswer, BeforeRequest, CapturedAnswer, CapturedRequest, CookiesAnswer,
    CookiesRequest, GoneAnswer, GoneRequest, MovedAnswer, MovedRequest, PrepareAnswer, PrepareRequest, ReleaseAnswer,
    ReleaseRequest, ReportAnswer, ReportRequest, SettledAnswer, SettledRequest, Socket, SocketsAnswer, SocketsRequest,
    SwapAnswer, SwapRequest,
};
use crate::proto::init::guest_server::{Guest, GuestServer};
use crate::proto::init::{ConfigureAnswer, ConfigureRequest, HookAnswer, HookRequest, Moment};
use crate::{cookies, fresh, links, program, sockets, swap};

/// How long a note is valid if `amoebad` does not say.
const NOTE: Duration = Duration::from_secs(60);
/// How long a birth waits for the `on_born` command. virtax waits five seconds for the whole hook.
const ON_BORN: Duration = Duration::from_secs(2);
const PROC: &str = "/proc";
/// The outcome of a division if no daemon has reported how it ended.
const UNKNOWN: &str = "unknown";

/// The configuration of this service in a machine, as JSON.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Config {
    /// A command to run in the namespaces of the program once a daughter is born.
    #[serde(default)]
    on_born: Vec<String>,
    /// A command to run there once the daughter can call its mother.
    #[serde(default)]
    on_settled: Option<Hook>,
    /// A command to run in the mother before a division. If it fails or takes too long, there is no division.
    #[serde(default)]
    before_division: Option<Hook>,
    /// A command to run in the mother as soon as it is captured: the daughter has nothing of what it does.
    #[serde(default)]
    after_capture: Option<Hook>,
    /// A command to run in the mother when the division is over or was called off, also if `before_division` failed.
    #[serde(default)]
    after_division: Option<Hook>,
    /// A command to run in the mother when one of its daughters is gone.
    #[serde(default)]
    on_gone: Option<Hook>,
}

impl Config {
    fn check(self) -> Result<Self, String> {
        let hooks = [&self.before_division, &self.after_capture, &self.after_division, &self.on_settled, &self.on_gone];
        hooks.into_iter().flatten().try_for_each(Hook::check)?;
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Division {
    family: Ipv4Addr,
    /// The daughter's generation.
    generation: u32,
    /// No other division of the family has this number.
    number: u64,
}

impl Division {
    /// The environment variables that each of the operator's commands gets.
    fn told(&self) -> Vec<(&'static str, String)> {
        vec![
            ("AMOEBA_FAMILY", self.family.to_string()),
            ("AMOEBA_GENERATION", self.generation.to_string()),
            ("AMOEBA_DIVISION", self.number.to_string()),
        ]
    }
}

/// How the division with this number ended.
#[derive(Clone, Copy, Debug)]
struct After<'a> {
    number: u64,
    outcome: &'a str,
    daughter: &'a str,
    address: &'a str,
}

/// A division whose `after_division` command has not run yet, or has run only with the outcome `unknown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Under {
    division: Division,
    /// The `after_capture` command has run, or has started to.
    captured: bool,
    given_up: bool,
}

/// What `amoebad` told the mother. The daughter knows it too, because it is a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Note {
    division: Division,
    good_until: SystemTime,
}

#[derive(Debug, Default)]
struct State {
    config: Config,
    note: Option<Note>,
    /// Where the mother's programs keep their generators, found before its callers had to wait.
    found: Option<fresh::Found>,
    born: Option<ReportAnswer>,
    /// What a daughter knows about itself, from its birth until it has settled.
    unsettled: Option<Note>,
    under: Option<Under>,
    /// The settings for SYN cookies before we changed them, by network namespace.
    before: BTreeMap<PathBuf, cookies::Before>,
}

impl State {
    /// Whether a copy made now is made between the commands before and after the division.
    fn is_under(&self) -> bool {
        self.under.is_some_and(|under| !under.given_up)
    }

    /// Takes the note, if there is one and it is still valid. A copy without one was not made by Amoeba. The
    /// `after_division` command is left to the mother.
    fn wake(&mut self, now: SystemTime) -> Option<Note> {
        (self.born, self.under, self.unsettled) = (None, None, None);
        self.note.take().filter(|note| now <= note.good_until)
    }

    /// How the birth went. Before its hook has run, a daughter still has the mother's report, and the mother's note
    /// too. So as long as there is a note, there is no report.
    fn report(&self) -> ReportAnswer {
        match (&self.note, &self.born) {
            (None, Some(born)) => born.clone(),
            _ => ReportAnswer::default(),
        }
    }
}

#[derive(Clone)]
pub struct Service {
    state: Arc<Mutex<State>>,
    /// Held while one of the commands around a division runs, so that each ends before the next one starts.
    commands: Arc<tokio::sync::Mutex<()>>,
    /// The `/proc` in which the machine's program is searched for.
    proc: PathBuf,
    /// The directory for the files we leave for the program, as the program sees it.
    words: String,
}

impl Default for Service {
    fn default() -> Self {
        Self { state: Arc::default(), commands: Arc::default(), proc: PROC.into(), words: "/run/amoeba".into() }
    }
}

impl Service {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn birth(&self) {
        let (prepared, note, config, found) = {
            let mut state = self.state();
            let prepared = state.is_under();
            (prepared, state.wake(SystemTime::now()), state.config.clone(), std::mem::take(&mut state.found))
        };
        // Without a note these places can be from long ago.
        let found = found.filter(|_| note.is_some());
        let search_again = found.is_some();
        let family = note.clone();
        let mut report = tokio::task::spawn_blocking(move || first_things(family.as_ref(), found.as_ref()))
            .await
            .unwrap_or_else(|error| ReportAnswer { failed: vec![error.to_string()], ..Default::default() });
        if let Some(note) = note {
            let program = program::find(&self.proc);
            let word = serde_json::json!({ "family": note.division.family, "generation": note.division.generation });
            self.state().unsettled = Some(note.clone());
            if let Err(error) = self.leave_word("born", &word) {
                report.failed.push(format!("writing /run/amoeba/born: {error}"));
            }
            if !config.on_born.is_empty()
                && let Err(error) = on_born(program, &config.on_born, &note).await
            {
                report.failed.push(format!("on_born: {error}"));
            }
        }
        (report.born, report.prepared) = (true, prepared);
        println!("born: {report:?}");
        self.state().born = Some(report);
        if search_again {
            // For generators made between the search and the capture.
            aside(SOME_TIME, || println!("searched again: {:?}", fresh::fresh(Path::new(PROC))));
        }
    }

    /// Runs the `before_division` command. From here on the `after_division` command runs once, whatever happens:
    /// `patience` after this one has ended, if nothing asks for it earlier.
    async fn before(&self, division: Division, patience: Duration) -> io::Result<bool> {
        let alone = self.commands.lock().await;
        let before = {
            let mut state = self.state();
            let Config { before_division: before, after_capture: captured, after_division: after, .. } = &state.config;
            if before.is_none() && captured.is_none() && after.is_none() {
                return Ok(false);
            }
            state.under = Some(Under { division, captured: false, given_up: false });
            state.config.before_division.clone()
        };
        let done = match before {
            Some(hook) => hook.run(program::find(&self.proc), &division.told()).await,
            None => Ok(()),
        };
        drop(alone);
        println!("before a division: {done:?}");
        let service = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(patience).await;
            service.after(After { number: division.number, outcome: UNKNOWN, daughter: "", address: "" }).await
        });
        done.map(|()| true)
    }

    /// Runs the `after_capture` command of this division, unless the division is over already.
    async fn captured(&self, number: u64) -> io::Result<bool> {
        // The `after_division` command waits for this one.
        let _alone = self.commands.lock().await;
        let (hook, division) = {
            let mut state = self.state();
            let is_it = |under: &&mut Under| under.division.number == number && !under.captured && !under.given_up;
            let Some(under) = state.under.as_mut().filter(is_it) else { return Ok(false) };
            under.captured = true;
            let division = under.division;
            (state.config.after_capture.clone(), division)
        };
        let Some(hook) = hook else { return Ok(false) };
        let done = hook.run(program::find(&self.proc), &division.told()).await;
        println!("after the capture: {done:?}");
        done.map(|()| true)
    }

    /// Runs the `after_division` command of this division: once, and once more if the outcome was unknown the first
    /// time.
    async fn after(&self, After { number, outcome, daughter, address }: After<'_>) -> io::Result<bool> {
        // A daemon that has just started may ask while the `before_division` command still runs.
        let _alone = self.commands.lock().await;
        let (hook, division) = {
            let mut state = self.state();
            let gives_up = outcome == UNKNOWN;
            let is_it = |under: &mut Under| under.division.number == number && !(gives_up && under.given_up);
            let Some(under) = state.under.take_if(is_it) else { return Ok(false) };
            if gives_up {
                state.under = Some(Under { given_up: true, ..under });
            }
            (state.config.after_division.clone(), under.division)
        };
        let Some(hook) = hook else { return Ok(false) };
        let mut told = division.told();
        told.extend([
            ("AMOEBA_OUTCOME", outcome.to_owned()),
            ("AMOEBA_DAUGHTER", daughter.to_owned()),
            ("AMOEBA_DAUGHTER_ADDRESS", address.to_owned()),
        ]);
        let done = hook.run(program::find(&self.proc), &told).await;
        println!("after a division that is {outcome}: {done:?}");
        done.map(|()| true)
    }

    /// Runs the `on_gone` command.
    async fn gone(&self, division: Division, daughter: &str) -> io::Result<bool> {
        let Some(hook) = self.state().config.on_gone.clone() else { return Ok(false) };
        let mut told = division.told();
        told.push(("AMOEBA_DAUGHTER", daughter.to_owned()));
        let done = hook.run(program::find(&self.proc), &told).await;
        println!("{daughter} is gone: {done:?}");
        done.map(|()| true)
    }

    /// Writes `/run/amoeba/NAME` for the program, all at once.
    fn leave_word(&self, name: &str, word: &serde_json::Value) -> io::Result<()> {
        let place = program::sees(program::find(&self.proc), &self.words);
        let unfinished = place.join(format!(".{name}"));
        fs::create_dir_all(&place)?;
        fs::write(&unfinished, format!("{word}\n"))?;
        fs::rename(unfinished, place.join(name))
    }

    async fn settled(&self, mother: &str, first: &str, net: &str) -> io::Result<bool> {
        let (note, hook) = {
            let mut state = self.state();
            let Some(note) = state.unsettled.take() else { return Ok(false) };
            (note, state.config.on_settled.clone())
        };
        if !net.is_empty() {
            links::route(first.parse().map_err(io::Error::other)?, net)?;
        }
        let word = serde_json::json!({
            "family": note.division.family, "generation": note.division.generation, "mother": mother, "first": first
        });
        self.leave_word("born", &word)?;
        let Some(hook) = hook else { return Ok(false) };
        let mut told = note.division.told();
        told.extend([("AMOEBA_MOTHER", mother.to_owned()), ("AMOEBA_FIRST", first.to_owned())]);
        let done = hook.run(program::find(&self.proc), &told).await;
        println!("settled: {done:?}");
        done.map(|()| true)
    }
}

/// Nice values that let the program go first. With 5 it keeps three quarters of a processor that both want, and with 19
/// nearly all of it. With 19 a long job never ends while the program is busy, and that is just when machines divide.
const SOON: i32 = 5;
const SOME_TIME: i32 = 19;

fn aside(nice: i32, work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        // SAFETY: a call without pointers. 0 is the calling thread.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) };
        work();
    });
}

/// The four things a daughter does first, in this order: the ARP rule, the family address, the borrowed addresses,
/// fresh randomness.
fn first_things(note: Option<&Note>, found: Option<&fresh::Found>) -> ReportAnswer {
    let mut report = ReportAnswer::default();
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
    if let Some(note) = note {
        let start = Instant::now();
        match links::hold(note.division.family) {
            Ok(held) => {
                report.family = note.division.family.to_string();
                report.generation = note.division.generation;
                report.borrowed = held.borrowed.iter().map(ToString::to_string).collect();
                report.failed = held.failed;
            }
            Err(error) => report.failed.push(format!("holding {}: {error}", note.division.family)),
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

/// The content of `/run/amoeba/moved`. Callers are ADDRESS:PORT.
fn moved(family: Ipv4Addr, request: &MovedRequest) -> serde_json::Value {
    let callers: Vec<String> =
        request.callers.iter().map(|it| format!("{}:{}", Ipv4Addr::from_bits(it.there), it.there_port)).collect();
    let half = if request.daughter { "daughter" } else { "mother" };
    serde_json::json!({ "half": half, "family": family, "generation": request.generation, "callers": callers })
}

async fn on_born(program: Option<i32>, words: &[String], note: &Note) -> io::Result<()> {
    let mut command = hooks::command(program, words);
    command.envs(note.division.told());
    let mut child = command.spawn()?;
    match tokio::time::timeout(ON_BORN, child.wait()).await {
        Ok(status) => match status? {
            status if status.success() => Ok(()),
            status => Err(io::Error::other(status.to_string())),
        },
        Err(_) => Err(io::Error::other(format!("still running after {ON_BORN:?}, left to it"))),
    }
}

/// virtax passes on the message of this status. An unknown error it reports as a service that does not answer.
fn ended(ran: Result<io::Result<bool>, tokio::task::JoinError>) -> Result<bool, Status> {
    ran.map_err(|error| Status::internal(error.to_string()))?
        .map_err(|error| Status::failed_precondition(error.to_string()))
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
        let config = config.unwrap_or_default().check();
        self.state().config = config.map_err(|why| Status::invalid_argument(format!("newborn's config: {why}")))?;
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
        let division =
            Division { family: family(&request.family)?, generation: request.generation, number: request.division };
        let note = Note { division, good_until: SystemTime::now() + good_for };
        {
            let mut state = self.state();
            (state.note, state.found) = (Some(note), Some(found));
        }
        Ok(Response::new(PrepareAnswer { processes }))
    }

    async fn report(&self, _: Request<ReportRequest>) -> Result<Response<ReportAnswer>, Status> {
        Ok(Response::new(self.state().report()))
    }

    async fn sockets(&self, request: Request<SocketsRequest>) -> Result<Response<SocketsAnswer>, Status> {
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
            closed: if request.into_inner().closed { list(seen.closed) } else { Vec::new() },
            clock: sockets::clock(),
        }))
    }

    async fn release(&self, _: Request<ReleaseRequest>) -> Result<Response<ReleaseAnswer>, Status> {
        // Only what was borrowed at this machine's birth: it may have addresses of its own on `lo`.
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
            // virtax passes on the message of this status. An unknown error it reports as a service that does not
            // answer.
            let refused = |error: std::io::Error| Status::failed_precondition(error.to_string());
            for (space, before) in cookies::on(Path::new(PROC), &ports).map_err(refused)? {
                // If this is asked twice, the second time finds what we set ourselves.
                state.before.entry(space).or_insert(before);
            }
        }
        Ok(Response::new(CookiesAnswer {}))
    }

    async fn before(&self, request: Request<BeforeRequest>) -> Result<Response<BeforeAnswer>, Status> {
        let BeforeRequest { family: of, generation, seconds, division: number } = request.into_inner();
        let (service, division) = (self.clone(), Division { family: family(&of)?, generation, number });
        // The command runs to its end, even if the daemon no longer waits.
        let ran = tokio::spawn(async move { service.before(division, Duration::from_secs(seconds.into())).await });
        Ok(Response::new(BeforeAnswer { ran: ended(ran.await)? }))
    }

    async fn moved(&self, request: Request<MovedRequest>) -> Result<Response<MovedAnswer>, Status> {
        let request = request.into_inner();
        let word = moved(family(&request.family)?, &request);
        self.leave_word("moved", &word)
            .map_err(|error| Status::failed_precondition(format!("writing /run/amoeba/moved: {error}")))?;
        Ok(Response::new(MovedAnswer {}))
    }

    async fn after(&self, request: Request<AfterRequest>) -> Result<Response<AfterAnswer>, Status> {
        let AfterRequest { outcome, daughter, address, division: number } = request.into_inner();
        let service = self.clone();
        let ran = tokio::spawn(async move {
            service.after(After { number, outcome: &outcome, daughter: &daughter, address: &address }).await
        });
        Ok(Response::new(AfterAnswer { ran: ended(ran.await)? }))
    }

    async fn captured(&self, request: Request<CapturedRequest>) -> Result<Response<CapturedAnswer>, Status> {
        let (service, number) = (self.clone(), request.into_inner().division);
        let ran = tokio::spawn(async move { service.captured(number).await });
        Ok(Response::new(CapturedAnswer { ran: ended(ran.await)? }))
    }

    async fn settled(&self, request: Request<SettledRequest>) -> Result<Response<SettledAnswer>, Status> {
        let SettledRequest { mother, first, net } = request.into_inner();
        let service = self.clone();
        let ran = tokio::spawn(async move { service.settled(&mother, &first, &net).await });
        Ok(Response::new(SettledAnswer { ran: ended(ran.await)? }))
    }

    async fn gone(&self, request: Request<GoneRequest>) -> Result<Response<GoneAnswer>, Status> {
        let GoneRequest { family: of, generation, division: number, daughter } = request.into_inner();
        let (service, division) = (self.clone(), Division { family: family(&of)?, generation, number });
        let ran = tokio::spawn(async move { service.gone(division, &daughter).await });
        Ok(Response::new(GoneAnswer { ran: ended(ran.await)? }))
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

/// Serves on the socket that init names.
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
            note: Some(Note { division: Division { family, generation: 2, number: 7 }, good_until: NOW + NOTE }),
            born: Some(ReportAnswer { born: true, generation: 1, ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn a_daughter_wakes_up_knowing_her_family_once() {
        let mut daughter = mother();
        assert_eq!(daughter.wake(NOW).map(|note| note.division.generation), Some(2));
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
        assert!(configure(r#"{"before_division": {"command": ["/bin/true"], "seconds": 9}}"#).await.is_ok());
        assert!(configure(r#"{"after_division": {"command": []}}"#).await.is_err());
        assert!(service.state().config.before_division.is_some(), "a config that is refused changes nothing");
        for name in ["before_division", "after_capture", "after_division", "on_settled", "on_gone"] {
            let with = |seconds| format!(r#"{{"{name}": {{"command": ["/bin/true"], "seconds": {seconds}}}}}"#);
            assert!(configure(&with(60)).await.is_ok(), "{name}");
            assert!(configure(&with(0)).await.is_err() && configure(&with(61)).await.is_err(), "{name}");
        }
    }

    fn division(number: u64) -> Division {
        Division { family: HOME, generation: 1, number }
    }
    fn over<'a>(number: u64, outcome: &'a str, daughter: &'a str) -> After<'a> {
        After { number, outcome, daughter, address: "" }
    }

    /// A service whose commands write down that they ran.
    fn noting(name: &str, before: &str) -> (Service, impl Fn() -> String + use<>) {
        let path = std::env::temp_dir().join(format!("amoeba-{name}-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        let hook = |script: String| Some(Hook { command: vec!["/bin/sh".into(), "-c".into(), script], seconds: 5 });
        let at = path.display();
        let service = Service { proc: "/no/such".into(), ..Default::default() };
        service.state().config = Config {
            before_division: hook(format!("echo $AMOEBA_DIVISION before >> {at}; {before}")),
            after_capture: hook(format!("echo $AMOEBA_DIVISION captured >> {at}")),
            after_division: hook(format!("echo $AMOEBA_DIVISION $AMOEBA_OUTCOME $AMOEBA_DAUGHTER >> {at}")),
            on_gone: hook(format!("echo $AMOEBA_DIVISION gone $AMOEBA_DAUGHTER >> {at}; [ ! -e {at}.not ]")),
            ..Default::default()
        };
        (service, move || fs::read_to_string(&path).unwrap_or_default().replace('\n', ","))
    }
    const HOME: Ipv4Addr = Ipv4Addr::new(10, 64, 0, 3);
    const LONG: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn a_daughter_settles_once() {
        let words = std::env::temp_dir().join(format!("newborn-settles-{}", std::process::id()));
        let place = words.display();
        let script = format!("echo $AMOEBA_DIVISION $AMOEBA_GENERATION $AMOEBA_MOTHER $AMOEBA_FIRST >> {place}/told");
        let service = Service { proc: "/no/such".into(), words: place.to_string(), ..Default::default() };
        service.state().config.on_settled =
            Some(Hook { command: vec!["/bin/sh".into(), "-c".into(), script], seconds: 5 });
        assert!(!service.settled("10.64.1.3", "10.64.1.3", "").await.unwrap(), "a mother is no daughter");
        service.state().unsettled = Some(Note { division: Division { generation: 2, ..division(7) }, good_until: NOW });
        assert!(service.settled("10.64.0.4", "10.64.1.3", "").await.unwrap());
        assert!(!service.settled("10.64.0.4", "10.64.1.3", "").await.unwrap());
        assert_eq!(fs::read_to_string(words.join("told")).unwrap(), "7 2 10.64.0.4 10.64.1.3\n");
        let word = r#"{"family":"10.64.0.3","first":"10.64.1.3","generation":2,"mother":"10.64.0.4"}"#;
        assert_eq!(fs::read_to_string(words.join("born")).unwrap().trim_end(), word);
        fs::remove_dir_all(words).unwrap();
    }

    #[test]
    fn the_program_reads_which_half_it_is_and_who_the_other_has() {
        let there = u32::from(Ipv4Addr::new(10, 64, 0, 4));
        let caller = Socket { here: HOME.into(), port: 7000, there, there_port: 41000 };
        let request = MovedRequest { family: HOME.to_string(), generation: 2, daughter: true, callers: vec![caller] };
        let word = r#"{"callers":["10.64.0.4:41000"],"family":"10.64.0.3","generation":2,"half":"daughter"}"#;
        assert_eq!(moved(HOME, &request).to_string(), word);
        assert_eq!(moved(HOME, &MovedRequest { daughter: false, ..request })["half"], "mother");
    }

    #[tokio::test]
    async fn the_command_for_afterwards_runs_once() {
        let (service, said) = noting("once", "true");
        assert!(!service.after(over(4, "divided", "")).await.unwrap(), "nothing is under way");
        assert!(service.before(division(5), LONG).await.unwrap());
        assert!(!service.after(over(4, "divided", "mch_a")).await.unwrap(), "that is another division");
        assert!(service.after(over(5, "divided", "mch_b")).await.unwrap());
        assert!(!service.after(over(5, "called-off", "")).await.unwrap());
        assert_eq!(said(), "5 before,5 divided mch_b,");
    }

    #[tokio::test]
    async fn the_command_for_afterwards_waits_for_the_one_before() {
        // The daemon dies while the first command runs, and the next daemon reports at once that there was no division.
        let (service, said) = noting("in-order", "sleep 0.5; echo paused >> $0");
        let path = std::env::temp_dir().join(format!("amoeba-in-order-{}", std::process::id()));
        service.state().config.before_division.as_mut().unwrap().command.push(path.display().to_string());
        let first = service.clone();
        let before = tokio::spawn(async move { first.before(division(5), LONG).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(service.after(over(5, "called-off", "")).await.unwrap());
        assert!(before.await.unwrap().unwrap());
        assert_eq!(said(), "5 before,paused,5 called-off,");
    }

    #[tokio::test]
    async fn the_command_for_afterwards_runs_also_when_nobody_comes_back_or_the_first_fails() {
        let (service, said) = noting("alone", "true");
        assert!(service.before(division(5), Duration::from_millis(100)).await.unwrap());
        assert!(service.state().is_under());
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(said(), "5 before,5 unknown,");
        assert!(!service.state().is_under(), "a copy that is made now was not made between the two");
        assert!(service.after(over(5, "divided", "mch_b")).await.unwrap(), "and again when somebody knows");
        assert!(!service.after(over(5, "divided", "mch_b")).await.unwrap());
        assert_eq!(said(), "5 before,5 unknown,5 divided mch_b,");
        let (service, said) = noting("fails", "exit 1");
        assert!(service.before(division(6), LONG).await.is_err());
        assert!(service.after(over(6, "called-off", "")).await.unwrap());
        assert_eq!(said(), "6 before,6 called-off,");
    }

    #[tokio::test]
    async fn a_daughter_leaves_the_command_for_afterwards_to_her_mother() {
        let (daughter, said) = noting("daughter", "true");
        assert!(daughter.before(division(5), Duration::from_millis(100)).await.unwrap());
        assert!(daughter.state().is_under(), "that is what she is copied with");
        daughter.state().wake(NOW);
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(said(), "5 before,");
    }

    #[tokio::test]
    async fn the_command_for_after_the_capture_runs_once_between_the_two() {
        let (service, said) = noting("captured", "true");
        assert!(!service.captured(5).await.unwrap(), "nothing is under way");
        assert!(service.before(division(5), LONG).await.unwrap());
        assert!(!service.captured(4).await.unwrap(), "that is another division");
        assert!(service.captured(5).await.unwrap());
        assert!(!service.captured(5).await.unwrap(), "a second time");
        assert!(service.state().is_under(), "the one for afterwards is still to come");
        assert!(service.after(over(5, "divided", "mch_b")).await.unwrap());
        assert_eq!(said(), "5 before,5 captured,5 divided mch_b,");
        assert!(service.before(division(6), LONG).await.unwrap());
        assert!(service.captured(6).await.unwrap(), "and once in the next one");
    }

    #[tokio::test]
    async fn after_the_capture_is_never_after_the_division() {
        // Called off while the message about the capture is on its way: the next division may have begun when it
        // arrives.
        let (service, said) = noting("late", "true");
        assert!(service.before(division(5), LONG).await.unwrap());
        assert!(service.after(over(5, "called-off", "")).await.unwrap());
        assert!(!service.captured(5).await.unwrap());
        assert!(service.before(division(6), LONG).await.unwrap());
        assert!(!service.captured(5).await.unwrap());
        assert_eq!(said(), "5 before,5 called-off,6 before,");
        // Called off while the command runs: the one for after the division waits for its end.
        let (service, said) = noting("overtaken", "true");
        let path = std::env::temp_dir().join(format!("amoeba-overtaken-{}", std::process::id()));
        let slow = format!("sleep 0.5; echo captured >> {}", path.display());
        service.state().config.after_capture.as_mut().unwrap().command[2] = slow;
        assert!(service.before(division(5), LONG).await.unwrap());
        let first = service.clone();
        let captured = tokio::spawn(async move { first.captured(5).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(service.after(over(5, "called-off", "")).await.unwrap());
        assert!(captured.await.unwrap().unwrap());
        assert_eq!(said(), "5 before,captured,5 called-off,");
    }

    #[tokio::test]
    async fn a_daughter_does_not_run_the_command_for_after_the_capture() {
        let (daughter, said) = noting("copied", "true");
        assert!(daughter.before(division(5), LONG).await.unwrap());
        daughter.state().wake(NOW);
        assert!(!daughter.captured(5).await.unwrap());
        assert_eq!(said(), "5 before,");
    }

    #[tokio::test]
    async fn a_mother_hears_that_a_daughter_is_gone() {
        let (service, said) = noting("gone", "true");
        assert!(service.gone(division(5), "mch_b").await.unwrap());
        assert_eq!(said(), "5 gone mch_b,");
        let not = std::env::temp_dir().join(format!("amoeba-gone-{}.not", std::process::id()));
        fs::write(&not, "").unwrap();
        assert!(service.gone(division(5), "mch_b").await.is_err(), "whoever asked has to know that it failed");
        fs::remove_file(not).unwrap();
        assert!(!Service::default().gone(division(5), "mch_b").await.unwrap(), "there is no such command");
    }
}
