// SPDX-License-Identifier: Apache-2.0
//! Thousands of simulated players for the arena, which report everything that goes wrong. A player that loses its
//! connection does not come back: every loss stays counted. With rooms, players also notice when a player of their room
//! is missing because the room was split. Prints one line of JSON a second, and one at the end.

mod socket;
mod watch;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde::{Deserialize, Serialize};
use socket::{Said, Way};
use tokio::task::JoinSet;
use watch::{Watch, Watched};

#[derive(Parser)]
struct Words {
    /// The arena, ADDRESS:PORT. If it has several rooms, the address of the first.
    arena: String,
    #[arg(long, default_value_t = 1000)]
    players: usize,
    /// How many new players join in a second.
    #[arg(long, default_value_t = 200.0)]
    ramp: f64,
    /// How many seconds to play once all players are there.
    #[arg(long, default_value_t = 60)]
    seconds: u64,
    /// The arena has this many rooms, one at each port from the given one on. Players are spread evenly
    #[arg(long)]
    rooms: Option<u16>,
    /// The rooms are all at the first port, and players ask for them by name. Every second player asks in two packets
    #[arg(long, requires = "rooms")]
    by_name: bool,
    /// The number in the name of the first room
    #[arg(long, default_value_t = 0)]
    first: usize,
    /// How many players are in each room once all are there, if others than these play too.
    #[arg(long, requires = "rooms")]
    seats: Option<u32>,
    /// This many watchers only watch the first room, at --watch-at. They come when all players are there
    #[arg(long, requires = "watch_at", conflicts_with = "rooms")]
    watchers: Option<u64>,
    #[arg(long)]
    watch_at: Option<u16>,
    /// The arena is `one-world.js`: players paint too, and all that receive the same tick must receive the same world
    #[arg(long, conflicts_with_all = ["rooms", "watchers"])]
    world: bool,
}

/// Milliseconds. A world that makes a tick every 33 ms is not silent for this long without a reason.
const LONG: u32 = 200;
/// How many tiles can be painted.
const TILES: u16 = 128 * 128;

/// The first message of the arena.
#[derive(Deserialize)]
struct Hello {
    you: String,
    /// How many ticks a second the arena wants to make.
    ticks: u32,
}

/// The message when players have left the room.
#[derive(Deserialize)]
struct Left {
    gone: Vec<String>,
}

/// What one player received. Times are milliseconds since the start.
#[derive(Default)]
struct Player {
    /// The first tick they got, and the last in which a player of their room was missing. Both plus one: 0 is none.
    first: AtomicU64,
    short: AtomicU64,
    heard: AtomicU64,
    /// The longest silence, and the longest since the last report.
    silence: AtomicU32,
    lately: AtomicU32,
    /// The heading they send next.
    heading: AtomicU16,
    /// The port they call from.
    port: AtomicU16,
}

#[derive(Default)]
struct Seen {
    ticks: AtomicU64,
    /// How many ticks a second the arena wants to make.
    wants: AtomicU32,
    lost: AtomicU64,
    /// How many of the lost were never let in.
    outside: AtomicU64,
    /// Ticks that did not follow the one before. In one world ticks may be left out, and one may be repeated.
    wrong: AtomicU64,
    /// The hash of the world in each tick, and how often a player received a different one.
    worlds: Mutex<HashMap<u32, u32>>,
    disagree: AtomicU64,
    /// How many were announced as gone, to the player that was told of the most.
    gone: AtomicU32,
    /// The longest it took to be let in, in milliseconds.
    dial: AtomicU32,
    why: Mutex<Vec<String>>,
}

/// One second of the swarm, or its whole run.
#[derive(Serialize)]
struct Report {
    second: u64,
    players: usize,
    lost: u64,
    wrong: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    rooms: Option<u16>,
    /// How many players got a tick in which a player of their room was missing, after all had come.
    #[serde(skip_serializing_if = "Option::is_none")]
    apart: Option<u64>,
    /// How often a player received a different world than another player in the same tick.
    #[serde(skip_serializing_if = "Option::is_none")]
    disagree: Option<u64>,
    /// How many players of a room were announced as gone.
    gone: u32,
    /// The longest a player waited to be let in, in milliseconds.
    dial: u32,
    /// Ticks a second that a player gets, on average.
    rate: f64,
    /// How many ticks a second the arena says it wants to make.
    wants: u32,
    /// The longest time any player received nothing, in milliseconds. In one world: no new tick.
    silence: u32,
    /// The players that got no new tick for more than `LONG`: the port they call from, and for how long.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    waited: Vec<(u16, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    watchers: Option<Watched>,
    #[serde(skip_serializing_if = "Option::is_none")]
    all: Option<Whole>,
}

/// The longest silence of each player over the whole run.
#[derive(Serialize)]
struct Whole {
    p50: u32,
    p99: u32,
    worst: u32,
    why: Vec<String>,
}

/// Where a player goes, and how many players are to be there.
struct Room {
    arena: String,
    path: String,
    way: Way,
    seats: Option<u32>,
    watch: Option<Arc<Watch>>,
    world: bool,
}

/// How many play: those that were let in, except those lost since.
fn at_play(here: u64, lost: u64, outside: u64) -> usize {
    // The three counters are read one after the other, so they may not fit together.
    here.saturating_sub(lost.saturating_sub(outside)) as usize
}

/// How many players got a tick in which a player of their room was missing, though all had come. This goes by the
/// number of the tick and not by when it came: on a bad network an earlier tick arrives seconds later. The first tick
/// with all players in it is the first one that the last player got.
fn apart(players: &[Arc<Player>], rooms: usize) -> u64 {
    let of = |room: usize| players.iter().skip(room).step_by(rooms);
    let missed = |room: usize| {
        // If a player has come and got no tick yet, it is not known.
        let known = of(room).all(|one| one.first.load(Relaxed) > 0 || one.heard.load(Relaxed) == 0);
        let whole = of(room).map(|one| one.first.load(Relaxed)).max().unwrap_or(0);
        if known { of(room).filter(|one| one.short.load(Relaxed) >= whole.max(1)).count() as u64 } else { 0 }
    };
    (0..rooms).map(missed).sum()
}

async fn play(room: Room, me: Arc<Player>, seen: Arc<Seen>, start: Instant, here: Arc<AtomicU64>) -> Result<()> {
    let dialed = Instant::now();
    let (mut read, mut write) = socket::open(&room.arena, &room.path, room.way).await?;
    let hello: Hello = match socket::next(&mut read).await? {
        Said::Text(first) => serde_json::from_str(&first).context("the arena's first words")?,
        Said::Bytes(_) => anyhow::bail!("the arena did not say who I am"),
    };
    ensure!(!hello.you.is_empty(), "the arena did not say who I am");
    seen.wants.store(hello.ticks, Relaxed);
    let port = hello.you.rsplit_once(':').and_then(|(_, port)| port.parse().ok()).unwrap_or(0);
    me.port.store(port, Relaxed);
    let now = || start.elapsed().as_millis() as u64;
    me.heard.store(now(), Relaxed);
    seen.dial.fetch_max(dialed.elapsed().as_millis() as u32, Relaxed);
    here.fetch_add(1, Relaxed);
    let hear = async {
        let (mut before, mut gone) = (None, 0);
        loop {
            let news = match socket::next(&mut read).await? {
                Said::Bytes(news) => news,
                Said::Text(bad) => {
                    let left: Left = serde_json::from_str(&bad).context("who left")?;
                    gone += left.gone.len() as u32;
                    seen.gone.fetch_max(gone, Relaxed);
                    continue;
                }
            };
            ensure!(news.len() == if room.world { 18 } else { 14 }, "news of {} bytes", news.len());
            let tick = u32::from_be_bytes([news[0], news[1], news[2], news[3]]);
            let step = before.map(|before: u32| tick.wrapping_sub(before));
            before = Some(tick);
            if step.is_some_and(|step| if room.world { step > u32::MAX / 2 } else { step != 1 }) {
                seen.wrong.fetch_add(1, Relaxed);
            }
            if room.world {
                let hash = u32::from_be_bytes([news[14], news[15], news[16], news[17]]);
                let mut worlds = seen.worlds.lock().unwrap_or_else(|poison| poison.into_inner());
                if *worlds.entry(tick).or_insert(hash) != hash {
                    seen.disagree.fetch_add(1, Relaxed);
                }
            }
            let present = u32::from_be_bytes([news[4], news[5], news[6], news[7]]);
            let _ = me.first.compare_exchange(0, u64::from(tick) + 1, Relaxed, Relaxed);
            if room.seats.is_some_and(|seats| present < seats) {
                me.short.store(u64::from(tick) + 1, Relaxed);
            }
            // A repeated tick is no progress of the world.
            seen.ticks.fetch_add(u64::from(step != Some(0)), Relaxed);
            if let Some(watch) = &room.watch {
                watch.played(tick, [news[8], news[9], news[10], news[11]]);
            }
            // In one world a half that may not continue alone repeats the last tick.
            if !(room.world && step == Some(0)) {
                let now = now();
                let silence = (now - me.heard.swap(now, Relaxed)) as u32;
                me.silence.fetch_max(silence, Relaxed);
                me.lately.fetch_max(silence, Relaxed);
            }
            let heading = u16::from_be_bytes([news[12], news[13]]);
            me.heading.store(heading.wrapping_add(u16::from_be_bytes([news[9], news[11]])), Relaxed);
        }
    };
    // Once a second a player turns, depending on where they are: two copies of a player would soon turn differently.
    // They also do so when they receive nothing: a player that only listens never learns that the machine is gone.
    let steer = async {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let heading = me.heading.load(Relaxed);
            socket::say(&mut write, &heading.to_be_bytes()).await?;
            if room.world {
                let [high, low] = (heading % TILES).to_be_bytes();
                socket::say(&mut write, &[1, high, low]).await?;
            }
        }
    };
    // Neither ends without an error.
    tokio::select! { end = hear => end, end = steer => end }
}

#[tokio::main]
async fn main() -> Result<()> {
    let words = Words::parse();
    let (seen, start, here) = (Arc::new(Seen::default()), Instant::now(), Arc::new(AtomicU64::new(0)));
    let (host, port) = words.arena.rsplit_once(':').context("the arena is ADDRESS:PORT")?;
    let port: u16 = port.parse()?;
    let watch = words.watchers.map(|_| Arc::new(Watch::new(start)));
    // The room of a player, by the order in which they come.
    let room = |at: usize| {
        let rooms = usize::from(words.rooms.unwrap_or(1));
        let evenly = (words.players / rooms + usize::from(at % rooms < words.players % rooms)) as u32;
        let (name, by_name) = (at % rooms, words.by_name);
        Room {
            arena: format!("{host}:{}", if by_name { port } else { port + name as u16 }),
            path: if by_name { format!("/room/{}", words.first + name) } else { "/".into() },
            way: if by_name && at / rooms % 2 == 1 { Way::InPieces } else { Way::AtOnce },
            seats: words.rooms.map(|_| words.seats.unwrap_or(evenly)),
            watch: watch.clone(),
            world: words.world,
        }
    };
    let (mut players, mut playing): (Vec<Arc<Player>>, _) = (Vec::new(), JoinSet::new());
    let (mut second, mut ticks, mut looked, mut full) = (0, 0, Instant::now(), None);
    let (mut watching, mut players_came, mut watched) = (0, None, None);
    let mut step = tokio::time::interval(Duration::from_millis(100));
    let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    loop {
        tokio::select! {
            _ = step.tick() => {}
            _ = stop.recv() => break,
            _ = tokio::signal::ctrl_c() => break,
        }
        let due = (start.elapsed().as_secs_f64() * words.ramp) as usize;
        while players.len() < words.players.min(due) {
            let me = Arc::new(Player::default());
            let (room, seen, here) = (room(players.len()), seen.clone(), here.clone());
            let who = players.len();
            players.push(me.clone());
            playing.spawn(async move {
                let came = start.elapsed().as_secs_f64();
                let end = play(room, me.clone(), seen.clone(), start, here).await.err();
                if me.heard.swap(0, Relaxed) == 0 {
                    seen.outside.fetch_add(1, Relaxed);
                }
                seen.lost.fetch_add(1, Relaxed);
                let mut why = seen.why.lock().unwrap_or_else(|poison| poison.into_inner());
                if why.len() < 40 {
                    let after = start.elapsed().as_secs_f64() - came;
                    why.extend(
                        end.map(|end| format!("player {who}, came at {came:.1} s, after {after:.1} s: {end:#}")),
                    );
                }
            });
        }
        // Players that were turned away are not waited for.
        let came = (here.load(Relaxed) + seen.outside.load(Relaxed)) as usize >= words.players;
        if came && let (Some(watch), Some(all), Some(at)) = (&watch, words.watchers, words.watch_at) {
            let since = players_came.get_or_insert_with(Instant::now).elapsed();
            while watching < all.min((since.as_secs_f64() * words.ramp) as u64) {
                watching += 1;
                playing.spawn(watch.clone().watch(format!("{host}:{at}")));
            }
        }
        if full.is_none() && came && watch.as_ref().is_none_or(|it| Some(it.came()) >= words.watchers) {
            full = Some(Instant::now());
        }
        if start.elapsed().as_secs() == second {
            continue;
        }
        second = start.elapsed().as_secs();
        let (now, all) = (start.elapsed().as_millis() as u64, seen.ticks.load(Relaxed));
        let lost = seen.lost.load(Relaxed);
        let playing = at_play(here.load(Relaxed), lost, seen.outside.load(Relaxed));
        // A silence that is not over yet counts too.
        let quiet = |player: &Arc<Player>| match player.heard.load(Relaxed) {
            0 => 0,
            heard => player.lately.swap(0, Relaxed).max(now.saturating_sub(heard) as u32),
        };
        let silent: Vec<(u16, u32)> = players.iter().map(|it| (it.port.load(Relaxed), quiet(it))).collect();
        let report = Report {
            second,
            players: playing,
            lost,
            wrong: seen.wrong.load(Relaxed),
            rooms: words.rooms,
            apart: words.rooms.map(|rooms| if full.is_some() { apart(&players, rooms.into()) } else { 0 }),
            disagree: words.world.then(|| seen.disagree.load(Relaxed)),
            gone: seen.gone.load(Relaxed),
            dial: seen.dial.load(Relaxed),
            rate: (all - ticks) as f64 / looked.elapsed().as_secs_f64() / playing.max(1) as f64,
            wants: seen.wants.load(Relaxed),
            silence: silent.iter().map(|(_, ms)| *ms).max().unwrap_or(0),
            waited: silent.into_iter().filter(|(_, ms)| words.world && *ms > LONG).collect(),
            watchers: watch.as_ref().map(|it| it.report(looked.elapsed().as_secs_f64())),
            all: None,
        };
        println!("{}", serde_json::to_string(&report)?);
        watched = report.watchers;
        (ticks, looked) = (all, Instant::now());
        if full.is_some_and(|full: Instant| full.elapsed().as_secs() >= words.seconds) {
            break;
        }
    }
    let now = start.elapsed().as_millis() as u64;
    let whole = |player: &Arc<Player>| match player.heard.load(Relaxed) {
        0 => player.silence.load(Relaxed),
        heard => player.silence.load(Relaxed).max((now - heard) as u32),
    };
    let mut silences: Vec<u32> = players.iter().map(whole).collect();
    silences.sort_unstable();
    let at =
        |share: f64| silences.get((share * silences.len() as f64) as usize).or(silences.last()).copied().unwrap_or(0);
    let lost = seen.lost.load(Relaxed);
    let report = Report {
        second,
        players: here.load(Relaxed) as usize,
        lost,
        wrong: seen.wrong.load(Relaxed),
        rooms: words.rooms,
        apart: words.rooms.map(|rooms| if full.is_some() { apart(&players, rooms.into()) } else { 0 }),
        disagree: words.world.then(|| seen.disagree.load(Relaxed)),
        gone: seen.gone.load(Relaxed),
        dial: seen.dial.load(Relaxed),
        rate: seen.ticks.load(Relaxed) as f64 / start.elapsed().as_secs_f64() / players.len().max(1) as f64,
        wants: seen.wants.load(Relaxed),
        silence: at(1.0),
        waited: Vec::new(),
        watchers: watched,
        all: Some(Whole {
            p50: at(0.5),
            p99: at(0.99),
            worst: at(1.0),
            why: std::mem::take(&mut *seen.why.lock().unwrap_or_else(|poison| poison.into_inner())),
        }),
    };
    println!("{}", serde_json::to_string(&report).context("the last report")?);
    let unwell = report.watchers.is_some_and(|it| it.unwell());
    std::process::exit(i32::from(
        lost > 0
            || report.wrong > 0
            || unwell
            || [report.apart, report.disagree].iter().any(|it| it.is_some_and(|it| it > 0)),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_was_never_let_in_is_not_missing_among_those_who_play() {
        assert_eq!(at_play(480, 0, 0), 480);
        assert_eq!(at_play(479, 1, 1), 479, "one was turned away, and everybody else plays");
        assert_eq!(at_play(480, 3, 1), 478, "and two hung up");
    }

    fn player(first: u64, short: u64) -> Arc<Player> {
        Arc::new(Player { first: first.into(), short: short.into(), heard: 1.into(), ..Player::default() })
    }

    #[test]
    fn a_tick_from_before_the_last_one_came_is_no_split() {
        // Rooms 0 and 1 alternate. The last player of room 0 came with tick 90, that of room 1 with tick 50.
        assert_eq!(apart(&[player(10, 89), player(50, 0), player(90, 0), player(40, 49)], 2), 0);
    }

    #[test]
    fn a_tick_without_somebody_who_had_come_is_one() {
        assert_eq!(apart(&[player(10, 90), player(50, 0), player(90, 0), player(40, 70)], 2), 2);
    }

    #[test]
    fn nothing_is_known_until_all_have_got_a_tick() {
        assert_eq!(apart(&[player(10, 40), player(0, 0)], 1), 0);
    }
}
