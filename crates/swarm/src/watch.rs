// SPDX-License-Identifier: Apache-2.0
//! Watchers of the arena's first room. In each tick they are told where every player is, and that has to be what the
//! players were told in the same tick. A daughter that continued the game on its own would show them another game.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use serde::Serialize;

use crate::at_play;
use crate::socket::{self, Said, Way};

/// After this time every player has got a tick, or never will.
const SETTLED: Duration = Duration::from_secs(3);
/// How many milliseconds a watcher may be behind the players and still be counted exactly.
const LONGEST: usize = 10_000;

/// What was received of one tick.
struct Tick {
    /// When the first player got it.
    came: Option<Instant>,
    first: Instant,
    /// How many players have got it, and the sum of their places.
    players: u32,
    places: u64,
    /// What the watchers were told, as a number of players and the sum of their places, and how many watchers were told
    /// so.
    told: Vec<((u32, u64), u32)>,
}

impl Tick {
    fn new(now: Instant) -> Self {
        Self { came: None, first: now, players: 0, places: 0, told: vec![] }
    }

    /// How many watchers were told something else than the players. `None` if not all of the players have got the tick.
    fn wrong(&self) -> Option<u32> {
        let right = |(count, places)| self.players == count && self.places == places;
        let whole = self.told.iter().any(|(it, _)| self.players >= it.0) && self.players > 0;
        whole.then(|| self.told.iter().filter(|(it, _)| !right(*it)).map(|(_, many)| many).sum())
    }
}

/// One place as a number. The sum of these numbers is the same in any order, and another when any place is.
fn place(x_and_y: [u8; 4]) -> u64 {
    // The last steps of splitmix64. After a multiplication alone, 1 and 4 would have the same sum as 2 and 3.
    let it = (u64::from(u32::from_be_bytes(x_and_y)) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let it = (it ^ (it >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let it = (it ^ (it >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    it ^ (it >> 31)
}

#[derive(Default)]
struct Watcher {
    heard: AtomicU64,
    silence: AtomicU32,
    lately: AtomicU32,
}

pub struct Watch {
    start: Instant,
    ticks: Mutex<BTreeMap<u32, Tick>>,
    watchers: Mutex<Vec<Arc<Watcher>>>,
    here: AtomicU64,
    lost: AtomicU64,
    /// How many of the lost were never let in.
    outside: AtomicU64,
    news: AtomicU64,
    back: AtomicU64,
    wrong_news: AtomicU64,
    wrong_ticks: AtomicU64,
    compared: AtomicU64,
    /// How many messages came how many milliseconds after the first player had the same tick, since the last report.
    behind: Mutex<Vec<u32>>,
    why: Mutex<Vec<String>>,
}

#[derive(Serialize)]
pub struct Watched {
    /// How many were let in, with those lost since, and how many were lost or never let in.
    here: u64,
    lost: u64,
    /// Ticks a second that a watcher who is left got since the last report, on average.
    rate: f64,
    /// The longest time any watcher received nothing, in milliseconds: since the last report, and ever.
    silence: u32,
    worst: u32,
    /// Ticks that came after a later one, or twice.
    back: u64,
    /// In how many ticks a watcher was told something else than the players, how many ticks were compared, and how many
    /// messages were wrong.
    wrong_ticks: u64,
    compared: u64,
    wrong_news: u64,
    /// How many milliseconds after the first player the watchers had the same tick, since the last report.
    behind_p50: u32,
    behind_p99: u32,
    why: Vec<String>,
}

impl Watched {
    pub fn unwell(&self) -> bool {
        self.lost > 0 || self.back > 0
    }
}

impl Watch {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            ticks: Mutex::default(),
            watchers: Mutex::default(),
            here: 0.into(),
            lost: 0.into(),
            outside: 0.into(),
            news: 0.into(),
            back: 0.into(),
            wrong_news: 0.into(),
            wrong_ticks: 0.into(),
            compared: 0.into(),
            behind: Mutex::new(vec![0; LONGEST + 1]),
            why: Mutex::default(),
        }
    }

    /// Records that a player was told in this tick that they are at this place.
    pub fn played(&self, tick: u32, x_and_y: [u8; 4]) {
        let now = Instant::now();
        let mut ticks = self.ticks.lock().expect("nobody panics with it");
        let it = ticks.entry(tick).or_insert_with(|| Tick::new(now));
        it.came.get_or_insert(now);
        (it.players, it.places) = (it.players + 1, it.places.wrapping_add(place(x_and_y)));
    }

    fn told(&self, tick: u32, count: u32, places: u64) {
        let now = Instant::now();
        let came = {
            let mut ticks = self.ticks.lock().expect("nobody panics with it");
            let it = ticks.entry(tick).or_insert_with(|| Tick::new(now));
            match it.told.iter_mut().find(|(what, _)| *what == (count, places)) {
                Some((_, many)) => *many += 1,
                None => it.told.push(((count, places), 1)),
            }
            it.came
        };
        let behind = came.map_or(0, |came| (now - came).as_millis() as usize);
        self.behind.lock().expect("nobody panics with it")[behind.min(LONGEST)] += 1;
    }

    async fn hear(&self, address: &str, me: &Watcher) -> Result<()> {
        let open = socket::open(address, "/", Way::AtOnce).await;
        let counted = if open.is_ok() { &self.here } else { &self.outside };
        counted.fetch_add(1, Relaxed);
        let (mut read, _write) = open?;
        let now = || self.start.elapsed().as_millis() as u64;
        me.heard.store(now(), Relaxed);
        let mut before = None;
        loop {
            let Said::Bytes(news) = socket::next(&mut read).await? else { continue };
            let (head, places) = news.as_chunks::<4>().0.split_at(2.min(news.len() / 4));
            ensure!(head.len() == 2, "news of {} bytes", news.len());
            let [tick, count] = [u32::from_be_bytes(head[0]), u32::from_be_bytes(head[1])];
            ensure!(places.len() == count as usize, "{count} players at {} places", places.len());
            if before.is_some_and(|before| tick <= before) {
                self.back.fetch_add(1, Relaxed);
            }
            before = Some(tick);
            self.told(tick, count, places.iter().fold(0, |sum, it| sum.wrapping_add(place(*it))));
            self.news.fetch_add(1, Relaxed);
            let now = now();
            let silence = (now - me.heard.swap(now, Relaxed)) as u32;
            me.silence.fetch_max(silence, Relaxed);
            me.lately.fetch_max(silence, Relaxed);
        }
    }

    /// Runs one more watcher. If it loses the connection, it does not come back.
    pub async fn watch(self: Arc<Self>, address: String) {
        let me = Arc::new(Watcher::default());
        self.watchers.lock().expect("nobody panics with it").push(me.clone());
        let end = self.hear(&address, &me).await;
        me.heard.store(0, Relaxed);
        self.lost.fetch_add(1, Relaxed);
        let mut why = self.why.lock().expect("nobody panics with it");
        if let Err(end) = end
            && why.len() < 20
        {
            why.push(format!("after {:.1} s: {end:#}", self.start.elapsed().as_secs_f64()));
        }
    }

    /// How many watchers were let in or turned away. One that was let in and lost later is counted once.
    pub fn came(&self) -> u64 {
        self.here.load(Relaxed) + self.outside.load(Relaxed)
    }

    /// What happened since the last report, which was `seconds` ago.
    pub fn report(&self, seconds: f64) -> Watched {
        {
            let mut ticks = self.ticks.lock().expect("nobody panics with it");
            while let Some(oldest) = ticks.first_entry().filter(|it| it.get().first.elapsed() > SETTLED) {
                if let Some(wrong) = oldest.remove().wrong() {
                    self.compared.fetch_add(1, Relaxed);
                    self.wrong_ticks.fetch_add((wrong > 0).into(), Relaxed);
                    self.wrong_news.fetch_add(wrong.into(), Relaxed);
                }
            }
        }
        let now = self.start.elapsed().as_millis() as u64;
        let quiet = |it: &Arc<Watcher>| match it.heard.load(Relaxed) {
            0 => 0,
            heard => it.lately.swap(0, Relaxed).max(now.saturating_sub(heard) as u32),
        };
        let watchers = self.watchers.lock().expect("nobody panics with it");
        let silence = watchers.iter().map(quiet).max().unwrap_or(0);
        let behind = std::mem::replace(&mut *self.behind.lock().expect("nobody panics with it"), vec![0; LONGEST + 1]);
        let all: u32 = behind.iter().sum();
        let at = |share: f64| {
            let (wanted, mut sum) = ((f64::from(all) * share) as u32, 0);
            behind
                .iter()
                .position(|many| {
                    sum += many;
                    sum > wanted
                })
                .unwrap_or(0) as u32
        };
        let (here, lost) = (self.here.load(Relaxed), self.lost.load(Relaxed));
        let watching = at_play(here, lost, self.outside.load(Relaxed));
        Watched {
            here,
            lost,
            rate: self.news.swap(0, Relaxed) as f64 / seconds / watching.max(1) as f64,
            silence,
            worst: watchers.iter().map(|it| it.silence.load(Relaxed)).max().unwrap_or(0).max(silence),
            back: self.back.load(Relaxed),
            wrong_ticks: self.wrong_ticks.load(Relaxed),
            compared: self.compared.load(Relaxed),
            wrong_news: self.wrong_news.load(Relaxed),
            behind_p50: at(0.5),
            behind_p99: at(0.99),
            why: self.why.lock().expect("nobody panics with it").clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn the_order_of_the_players_does_not_matter_and_their_places_do() {
        let sum = |places: &[u32]| places.iter().fold(0u64, |sum, it| sum.wrapping_add(place(it.to_be_bytes())));
        assert_eq!(sum(&[1, 2, 3]), sum(&[3, 1, 2]));
        assert_ne!(sum(&[1, 2, 3]), sum(&[1, 2, 4]));
        assert_ne!(sum(&[1, 4]), sum(&[2, 3]));
    }

    #[test]
    fn who_was_told_of_another_game_is_counted() {
        let (watch, here) = (Watch::new(Instant::now()), [[0, 1, 0, 2], [0, 3, 0, 4]]);
        let sum = place(here[0]).wrapping_add(place(here[1]));
        watch.told(7, 2, sum);
        here.iter().for_each(|it| watch.played(7, *it));
        watch.told(7, 2, sum);
        watch.told(7, 2, sum + 1);
        watch.told(8, 2, sum);
        let ticks = watch.ticks.lock().unwrap();
        assert_eq!(ticks[&7].wrong(), Some(1));
        assert_eq!(ticks[&8].wrong(), None, "no player has got this one yet");
    }

    /// Watches a server that answers the request with `answer` and then hangs up.
    async fn watched(answer: &'static str) -> Arc<Watch> {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let watch = Arc::new(Watch::new(Instant::now()));
        let watching = tokio::spawn(watch.clone().watch(server.local_addr().unwrap().to_string()));
        let (mut caller, _) = server.accept().await.unwrap();
        let mut asked = vec![];
        while !asked.ends_with(b"\r\n\r\n") {
            asked.push(caller.read_u8().await.unwrap());
        }
        caller.write_all(answer.as_bytes()).await.unwrap();
        caller.shutdown().await.unwrap();
        watching.await.unwrap();
        watch
    }

    #[tokio::test]
    async fn a_watcher_is_counted_once_whether_it_was_let_in_or_not() {
        for (answer, here) in [("HTTP/1.1 101 Switching Protocols\r\n\r\n", 1), ("HTTP/1.1 503 Full\r\n\r\n", 0)] {
            let watch = watched(answer).await;
            let said = watch.report(1.0);
            assert_eq!((said.here, said.lost, watch.came()), (here, 1, 1), "{answer:?}: {:?}", said.why);
        }
    }

    #[test]
    fn the_rate_is_that_of_the_watchers_who_are_left() {
        let watch = Watch::new(Instant::now());
        for (count, many) in [(&watch.here, 3), (&watch.lost, 2), (&watch.outside, 1), (&watch.news, 60)] {
            count.store(many, Relaxed);
        }
        assert_eq!(watch.report(1.0).rate, 30.0, "one of three was lost, and another never got in");
    }
}
