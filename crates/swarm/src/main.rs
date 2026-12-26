// SPDX-License-Identifier: Apache-2.0
//! Thousands of players for the arena, who notice everything that goes wrong. A player who loses the connection does not
//! come back: every loss stays counted. Prints one line of JSON a second, and one at the end.

mod socket;

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde::Serialize;
use socket::Said;
use tokio::task::JoinSet;

#[derive(Parser)]
struct Words {
    /// The arena, ADDRESS:PORT.
    arena: String,
    #[arg(long, default_value_t = 1000)]
    players: usize,
    /// New players a second.
    #[arg(long, default_value_t = 200)]
    ramp: usize,
    /// How long to play once all are there.
    #[arg(long, default_value_t = 60)]
    seconds: u64,
}

/// What a player saw. Times are milliseconds since the start.
struct Player {
    heard: AtomicU64,
    /// The longest silence, and the longest since the last report.
    silence: AtomicU32,
    lately: AtomicU32,
}

#[derive(Default)]
struct Seen {
    ticks: AtomicU64,
    lost: AtomicU64,
    /// Ticks that did not follow the one before.
    wrong: AtomicU64,
    why: Mutex<Vec<String>>,
}

/// One second of the swarm, or all of it.
#[derive(Serialize)]
struct Report {
    second: u64,
    players: usize,
    lost: u64,
    wrong: u64,
    /// Ticks a second, as a player gets them on average.
    rate: f64,
    /// The longest any player heard nothing, in milliseconds.
    silence: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    all: Option<Whole>,
}

/// The longest silence of each player, over the whole time.
#[derive(Serialize)]
struct Whole {
    p50: u32,
    p99: u32,
    worst: u32,
    why: Vec<String>,
}

async fn play(arena: Arc<str>, me: Arc<Player>, seen: Arc<Seen>, start: Instant, here: Arc<AtomicU64>) -> Result<()> {
    let (mut read, mut write) = socket::open(&arena).await?;
    match socket::next(&mut read).await? {
        Said::Text(first) if first.contains("you") => {}
        _ => anyhow::bail!("the arena did not say who I am"),
    }
    let now = || start.elapsed().as_millis() as u64;
    me.heard.store(now(), Relaxed);
    here.fetch_add(1, Relaxed);
    let (mut before, mut steered) = (None, now());
    loop {
        let Said::Bytes(news) = socket::next(&mut read).await? else { continue };
        ensure!(news.len() == 14, "news of {} bytes", news.len());
        let tick = u32::from_be_bytes([news[0], news[1], news[2], news[3]]);
        if before.is_some_and(|before: u32| tick != before.wrapping_add(1)) {
            seen.wrong.fetch_add(1, Relaxed);
        }
        before = Some(tick);
        seen.ticks.fetch_add(1, Relaxed);
        let now = now();
        let silence = (now - me.heard.swap(now, Relaxed)) as u32;
        me.silence.fetch_max(silence, Relaxed);
        me.lately.fetch_max(silence, Relaxed);
        // Once in a while a player turns, by where they are: two copies of a player would not turn alike for long.
        if now - steered > 1000 {
            steered = now;
            let heading =
                u16::from_be_bytes([news[12], news[13]]).wrapping_add(u16::from_be_bytes([news[9], news[11]]));
            socket::say(&mut write, &heading.to_be_bytes()).await?;
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let words = Words::parse();
    let (seen, start, here) = (Arc::new(Seen::default()), Instant::now(), Arc::new(AtomicU64::new(0)));
    let arena: Arc<str> = words.arena.into();
    let (mut players, mut playing): (Vec<Arc<Player>>, _) = (Vec::new(), JoinSet::new());
    let (mut second, mut ticks, mut looked, mut full) = (0, 0, Instant::now(), None);
    let mut step = tokio::time::interval(Duration::from_millis(100));
    let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    loop {
        tokio::select! {
            _ = step.tick() => {}
            _ = stop.recv() => break,
            _ = tokio::signal::ctrl_c() => break,
        }
        let due = (start.elapsed().as_secs_f64() * words.ramp as f64) as usize;
        while players.len() < words.players.min(due) {
            let me = Arc::new(Player { heard: 0.into(), silence: 0.into(), lately: 0.into() });
            players.push(me.clone());
            let (arena, seen, here) = (arena.clone(), seen.clone(), here.clone());
            playing.spawn(async move {
                let end = play(arena, me.clone(), seen.clone(), start, here).await.err();
                me.heard.store(0, Relaxed);
                seen.lost.fetch_add(1, Relaxed);
                let mut why = seen.why.lock().unwrap_or_else(|poison| poison.into_inner());
                if why.len() < 10 {
                    why.extend(end.map(|end| format!("{end:#}")));
                }
            });
        }
        if full.is_none() && here.load(Relaxed) as usize >= words.players {
            full = Some(Instant::now());
        }
        if start.elapsed().as_secs() == second {
            continue;
        }
        second = start.elapsed().as_secs();
        let (now, all) = (start.elapsed().as_millis() as u64, seen.ticks.load(Relaxed));
        let lost = seen.lost.load(Relaxed);
        let playing = (here.load(Relaxed) - lost.min(here.load(Relaxed))) as usize;
        // One who hears nothing right now counts too.
        let quiet = |player: &Arc<Player>| match player.heard.load(Relaxed) {
            0 => 0,
            heard => player.lately.swap(0, Relaxed).max(now.saturating_sub(heard) as u32),
        };
        let report = Report {
            second,
            players: playing,
            lost,
            wrong: seen.wrong.load(Relaxed),
            rate: (all - ticks) as f64 / looked.elapsed().as_secs_f64() / playing.max(1) as f64,
            silence: players.iter().map(quiet).max().unwrap_or(0),
            all: None,
        };
        println!("{}", serde_json::to_string(&report)?);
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
        rate: seen.ticks.load(Relaxed) as f64 / start.elapsed().as_secs_f64() / players.len().max(1) as f64,
        silence: at(1.0),
        all: Some(Whole {
            p50: at(0.5),
            p99: at(0.99),
            worst: at(1.0),
            why: std::mem::take(&mut *seen.why.lock().unwrap_or_else(|poison| poison.into_inner())),
        }),
    };
    println!("{}", serde_json::to_string(&report).context("the last report")?);
    std::process::exit(i32::from(lost > 0 || report.wrong > 0));
}
