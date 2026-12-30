// SPDX-License-Identifier: Apache-2.0
//! The dish: one page that shows the families as they are, to everyone who can reach it. It takes no orders and shows
//! no addresses: a connection is a number there, made with a key that is never sent.

use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasher, RandomState};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, broadcast};

use crate::daemon::Daemon;
use crate::family::Family;
use crate::programs::Flow;
use crate::tend::Tended;

const PAGE: &str = include_str!("../../../demo/dish/index.html");
/// How often every viewer is sent everything. The steps of a division are sent as they happen.
const LOOK: Duration = Duration::from_millis(500);
const MOST_WATCHERS: usize = 200;
/// A request is one line and a few headers.
const LONGEST_REQUEST: usize = 4096;
/// A viewer that takes longer than this to ask, or to take what is sent, is disconnected.
const SLOW: Duration = Duration::from_secs(10);

pub struct Dish {
    news: broadcast::Sender<Arc<str>>,
    key: RandomState,
    /// What the callers reported last, and when.
    heard: Mutex<Option<(Instant, Value)>>,
}

impl Default for Dish {
    fn default() -> Self {
        Self { news: broadcast::channel(256).0, key: RandomState::new(), heard: Mutex::default() }
    }
}

impl Dish {
    /// The number a connection has on the page.
    fn number(&self, flow: &Flow) -> u32 {
        self.key.hash_one(flow) as u32
    }

    /// The numbers of the connections that `me` may have to the families. A viewer can ask for no more than a number.
    fn who(&self, families: &[Family], me: SocketAddr) -> Vec<u32> {
        let SocketAddr::V4(me) = me else { return Vec::new() };
        let flow = |family: &Family, port: &u16| Flow {
            at: family.address.octets(),
            caller: me.ip().octets(),
            caller_port: me.port().to_be_bytes(),
            port: port.to_be_bytes(),
        };
        families
            .iter()
            .flat_map(|family| family.ports.iter().map(move |port| self.number(&flow(family, port))))
            .collect()
    }

    /// Shows a step of a division, or another event, at once.
    pub fn tell(&self, what: &str, mother: &str, more: Value) {
        // Without viewers this fails, and nothing is lost.
        let _ = self.news.send(json!({ "step": what, "mother": mother, "more": more }).to_string().into());
    }

    pub fn numbers(&self, flows: &[Flow]) -> Vec<u32> {
        flows.iter().map(|flow| self.number(flow)).collect()
    }

    /// Takes the callers' own report of how they fare.
    pub fn hear(&self, said: Value) {
        *self.heard.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), said));
    }
}

impl Daemon {
    /// Everything the page shows, except for the division under way.
    fn shown(&self, tended: &HashMap<String, Tended>) -> Value {
        let family = |family: &Family| {
            let of = tended.get(family.id());
            // A daughter whose gate has not opened has no entry in `callers`, not even an empty one.
            let members = family.members.iter().filter_map(|member| {
                let of = of?;
                let mut callers = of.callers.get(&member.tap)?.clone();
                // The callers of a group are next to each other, and those without one at the end. The number of a
                // group that was asked for has more bits than a page can count in.
                let asked = |flow: &Flow| of.asked.get(flow).map(|group| (*group & 0xffff_ffff) as usize);
                let group = |flow: &Flow| family.group_of(flow).or_else(|| asked(flow));
                callers.sort_by_key(|flow| group(flow).unwrap_or(usize::MAX));
                let mut groups: BTreeMap<usize, usize> = BTreeMap::new();
                callers.iter().filter_map(group).for_each(|at| *groups.entry(at).or_default() += 1);
                Some(json!({
                    "machine": member.machine,
                    "generation": member.generation,
                    "mother": member.mother,
                    "leaving": member.leaving,
                    "load": of.loads.get(&member.tap).map(|load| load.round()),
                    "callers": self.dish.numbers(&callers),
                    // The groups the member has callers of, and how many: the callers above, in this order.
                    "groups": groups.into_iter().collect::<Vec<_>>(),
                }))
            });
            json!({ "id": family.id(), "members": members.collect::<Vec<_>>() })
        };
        let families: Vec<Value> = self.families().iter().map(family).collect();
        let heard = self.dish.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let heard = heard.as_ref().map(|(at, said)| json!({ "ago": at.elapsed().as_secs(), "said": said }));
        json!({ "families": families, "callers_say": heard })
    }

    /// Serves the page at `address`, for ever.
    pub async fn serve_dish(self: Arc<Self>, address: SocketAddr) -> Result<()> {
        let listener = TcpListener::bind(address).await.with_context(|| format!("the dish at {address}"))?;
        println!("the dish is at http://{address}/");
        let daemon = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(LOOK).await;
                if daemon.dish.news.receiver_count() > 0 {
                    // Sent under the lock that the opening of a gate takes too, or an older look could overtake it.
                    let tended = daemon.tended();
                    let _ = daemon.dish.news.send(daemon.shown(&tended).to_string().into());
                }
            }
        });
        let places = Arc::new(Semaphore::new(MOST_WATCHERS));
        loop {
            let (stream, _) = listener.accept().await?;
            let Ok(place) = places.clone().try_acquire_owned() else { continue };
            let daemon = self.clone();
            tokio::spawn(async move {
                // A viewer that disconnects needs no log.
                let _ = daemon.show_to(stream).await;
                drop(place);
            });
        }
    }

    async fn show_to(&self, mut stream: TcpStream) -> Result<()> {
        let request = tokio::time::timeout(SLOW, request(&mut stream)).await??;
        let (path, asked) = request.split_once('?').unwrap_or((&request, ""));
        match path {
            "/" => answer(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE).await,
            "/events" => {
                let mut news = self.dish.news.subscribe();
                let me = asked.strip_prefix("me=").and_then(|me| me.replace("%3A", ":").parse().ok());
                stream.set_nodelay(true)?;
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n";
                stream.write_all(format!("{head}retry: 1000\n\n").as_bytes()).await?;
                let mut known = Vec::new();
                loop {
                    let news = match news.recv().await {
                        Ok(news) => news,
                        // The viewer was too slow for some of it. The next look shows everything again.
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => return Ok(()),
                    };
                    let mut said = format!("data: {news}\n\n");
                    // A caller that connected before there was a family gets its numbers once there is one.
                    let numbers = me.map(|me| self.dish.who(&self.families(), me)).unwrap_or_default();
                    if numbers != known {
                        said.insert_str(0, &format!("data: {}\n\n", json!({ "you": numbers })));
                        known = numbers;
                    }
                    tokio::time::timeout(SLOW, stream.write_all(said.as_bytes())).await??;
                }
            }
            _ => answer(&mut stream, "404 Not Found", "text/plain", "Only the dish is here, at /\n").await,
        }
    }
}

/// The path and query of a GET request. Its headers are read and ignored.
async fn request(stream: &mut TcpStream) -> Result<String> {
    let mut read = Vec::new();
    while !read.windows(4).any(|end| end == b"\r\n\r\n") {
        ensure!(read.len() < LONGEST_REQUEST, "too long");
        let mut some = [0; 1024];
        let got = stream.read(&mut some).await?;
        ensure!(got > 0, "it ended early");
        read.extend_from_slice(&some[..got]);
    }
    asked_for(&read).context("no GET request")
}

fn asked_for(request: &[u8]) -> Option<String> {
    let line = std::str::from_utf8(request.split(|byte| *byte == b'\r').next()?).ok()?;
    let mut words = line.split(' ');
    (words.next()? == "GET").then_some(())?;
    words.next().map(str::to_owned)
}

async fn answer(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> Result<()> {
    // The page is one file. It connects only to this server and, by WebSocket, to the arena.
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; \
         connect-src 'self' ws:; img-src data:\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    tokio::time::timeout(SLOW, stream.write_all(answer.as_bytes())).await??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn only_a_get_request_asks_for_something() {
        assert_eq!(
            asked_for(b"GET /events?me=1.2.3.4%3A5 HTTP/1.1\r\n\r\n").as_deref(),
            Some("/events?me=1.2.3.4%3A5")
        );
        assert_eq!(asked_for(b"POST / HTTP/1.1\r\n\r\n"), None);
        assert_eq!(asked_for(b"\xff\xfe\r\n\r\n"), None);
        assert_eq!(asked_for(b"GET\r\n\r\n"), None);
    }

    #[test]
    fn a_connection_keeps_its_number_and_another_daemon_gives_another() {
        let (one, other) = (Dish::default(), Dish::default());
        let flow = |port: u16| Flow {
            at: Ipv4Addr::new(10, 64, 0, 3).octets(),
            caller: [192, 0, 2, 1],
            caller_port: port.to_be_bytes(),
            port: 7000_u16.to_be_bytes(),
        };
        let numbers = |dish: &Dish| dish.numbers(&[flow(1), flow(2), flow(3), flow(4)]);
        assert_eq!(numbers(&one), numbers(&one));
        assert_ne!(numbers(&one), numbers(&other));
    }
}
