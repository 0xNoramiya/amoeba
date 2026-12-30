// SPDX-License-Identifier: Apache-2.0
//! The live TCP connections of a machine, from `/proc`.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::{fs, io, iter};

/// One end of a connection, as the machine sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Socket {
    pub here: Ipv4Addr,
    pub port: u16,
    pub there: Ipv4Addr,
    pub there_port: u16,
}

/// Established, or closing while one side may still send. A connection in any other state has nothing left to move.
const LIVE: [u8; 4] = [0x01, 0x04, 0x05, 0x08];
/// Being opened, or waiting for the last ACK of the other end: not live, and not gone.
const PASSING: [u8; 3] = [0x03, 0x09, 0x0b];
/// The timer of a connection that the program has closed. Only the kernel still remembers it, for a minute at most.
const CLOSED: &str = "03";
/// `::ffff:0:0`, which stands before an IPv4 address in `tcp6`, as `/proc` prints it. A server on `::` has its IPv4
/// callers there.
const MAPPED: &str = "0000000000000000FFFF0000";
/// How often we list the processes before we give up, when all those known in a namespace have ended.
const TRIES: u32 = 3;

/// The connections of a machine at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub live: BTreeSet<Socket>,
    pub passing: BTreeSet<Socket>,
    /// Those the program has closed. One that the caller has yet to close is in `live` too.
    pub closed: BTreeSet<Socket>,
    /// Set if another machine asked.
    pub clock: Option<Clock>,
}

/// How far the clock that TCP uses in one machine is behind that of the machine that asked, and by how much that may be
/// wrong. In microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub behind: i64,
    pub unsure: i64,
}

/// The clock that TCP uses in this machine, in microseconds.
pub fn clock() -> u64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: writes the time to `now` and nothing else.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut now) };
    now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1_000
}

impl Seen {
    /// Adds the connections in the text of a `/proc/net/tcp` or `/proc/net/tcp6`, except those over loopback.
    pub fn add(&mut self, text: &str) {
        for (socket, state, timer) in parse(text) {
            if timer == CLOSED {
                self.closed.insert(socket);
            }
            if LIVE.contains(&state) {
                self.live.insert(socket);
            } else if PASSING.contains(&state) {
                self.passing.insert(socket);
            }
        }
    }

    /// Adds the connections of one network namespace: `net` is a `/proc/PID/net`. False if the process has ended. A
    /// table that cannot be read must not be taken for an empty one: every connection in it would be cut off.
    fn look(&mut self, net: &Path) -> io::Result<bool> {
        let (v4, v6) = (net.join("tcp"), net.join("tcp6"));
        let Some(text) = unless_gone(fs::read_to_string(&v4))? else { return Ok(false) };
        self.add(&text);
        match unless_gone(fs::read_to_string(v6))? {
            Some(text) => self.add(&text),
            // A kernel can be without IPv6. Or the process has just ended.
            None => return Ok(unless_gone(fs::metadata(v4))?.is_some()),
        }
        Ok(true)
    }
}

/// `None` if it does not exist.
fn unless_gone<T>(asked: io::Result<T>) -> io::Result<Option<T>> {
    match asked {
        Ok(it) => Ok(Some(it)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Each socket with its state and its timer.
fn parse(text: &str) -> impl Iterator<Item = (Socket, u8, &str)> + '_ {
    text.lines().skip(1).filter_map(|line| {
        let mut words = line.split_ascii_whitespace().skip(1);
        let (here, there) = (end(words.next()?)?, end(words.next()?)?);
        let state = u8::from_str_radix(words.next()?, 16).ok()?;
        let timer = words.nth(1).and_then(|it| it.split_once(':')).map_or("", |(timer, _)| timer);
        let socket = Socket { here: here.0, port: here.1, there: there.0, there_port: there.1 };
        (!here.0.is_loopback()).then_some((socket, state, timer))
    })
}

fn end(text: &str) -> Option<(Ipv4Addr, u16)> {
    let (address, port) = text.split_once(':')?;
    let address = match address.len() {
        8 => address,
        32 => address.strip_prefix(MAPPED)?,
        _ => return None,
    };
    // The kernel prints the four bytes as one number in the machine's own byte order.
    let address = u32::from_str_radix(address, 16).ok()?;
    Some((Ipv4Addr::from(address.to_ne_bytes()), u16::from_str_radix(port, 16).ok()?))
}

/// The pids of all processes.
pub fn processes(proc: &Path) -> io::Result<Vec<i32>> {
    let mut pids = Vec::new();
    for entry in fs::read_dir(proc)? {
        pids.extend(entry?.file_name().to_str().and_then(|name| name.parse::<i32>().ok()));
    }
    Ok(pids)
}

/// The connections of one network namespace: `net` is a `/proc/PID/net`.
pub fn of(net: &Path) -> io::Result<Seen> {
    let mut seen = Seen::default();
    if seen.look(net)? { Ok(seen) } else { Err(io::ErrorKind::NotFound.into()) }
}

/// Every connection of the machine, in each of its network namespaces: a program in a container has its own.
pub fn all(proc: &Path) -> io::Result<Seen> {
    for _ in 0..TRIES {
        if let Some(seen) = look_through(proc)? {
            return Ok(seen);
        }
    }
    Err(io::Error::other("the processes end before they can be asked for their connections"))
}

/// The network namespaces of the machine, and for each process in one the directory that shows its connections.
pub fn spaces(proc: &Path) -> io::Result<BTreeMap<PathBuf, Vec<PathBuf>>> {
    let mut spaces = BTreeMap::<_, Vec<_>>::new();
    for pid in processes(proc)? {
        if let Some((space, net)) = space_of(proc.join(pid.to_string()))? {
            spaces.entry(space).or_default().push(net);
        }
    }
    Ok(spaces)
}

/// `None` if all processes of a namespace have ended since they were listed: others may be in it by now.
fn look_through(proc: &Path) -> io::Result<Option<Seen>> {
    let mut all = Seen::default();
    for nets in spaces(proc)?.into_values() {
        let mut failed = None;
        let seen = nets.iter().find_map(|net| {
            let mut seen = Seen::default();
            seen.look(net).map_err(|error| failed = Some(error)).is_ok_and(|there| there).then_some(seen)
        });
        match (seen, failed) {
            (Some(seen), _) => {
                all.live.extend(seen.live);
                all.passing.extend(seen.passing);
                all.closed.extend(seen.closed);
            }
            (None, Some(error)) => return Err(error),
            (None, None) => return Ok(None),
        }
    }
    Ok(Some(all))
}

/// The network namespace of a process, and the directory that shows the connections in it. If its first thread has
/// ended, the other threads are asked. `None` if the process has ended.
fn space_of(process: PathBuf) -> io::Result<Option<(PathBuf, PathBuf)>> {
    let others = process.join("task");
    let others = iter::once_with(|| fs::read_dir(others).into_iter().flatten().flatten().map(|it| it.path())).flatten();
    for of in iter::once(process).chain(others) {
        match fs::read_link(of.join("ns/net")) {
            Ok(space) => return Ok(Some((space, of.join("net")))),
            // The kernel also refuses access when the process ends at this moment.
            Err(_) if unless_gone(fs::metadata(&of))?.is_none() => {}
            Err(error) => drop(unless_gone::<()>(Err(error))?),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket(here: &str, port: u16, there: &str, there_port: u16) -> Socket {
        Socket { here: here.parse().unwrap(), port, there: there.parse().unwrap(), there_port }
    }

    fn seen(text: &str) -> Seen {
        let mut seen = Seen::default();
        seen.add(text);
        seen
    }

    #[test]
    fn a_table_of_ipv4_gives_the_live_ones_only() {
        let live = [
            socket("10.64.0.3", 7000, "10.64.0.4", 43210),
            socket("10.64.0.3", 7002, "10.64.0.4", 43300),
            socket("10.64.0.3", 37548, "10.64.0.4", 9000),
        ];
        assert_eq!(seen(include_str!("../tests/proc/tcp")).live, live.into());
    }

    #[test]
    fn a_closed_one_is_known_by_its_timer() {
        let table = include_str!("../tests/proc/tcp");
        assert_eq!(seen(table).closed, [socket("10.64.0.3", 7001, "10.64.0.4", 43301)].into());
        // The caller has not closed it yet.
        let half = table.replace(" 06 ", " 05 ");
        assert!(seen(&half).closed.is_subset(&seen(&half).live) && seen(&half).closed.len() == 1);
    }

    #[test]
    fn a_server_on_every_address_has_its_ipv4_callers_in_tcp6() {
        assert_eq!(
            seen(include_str!("../tests/proc/tcp6")).live,
            [socket("10.64.0.3", 8080, "10.64.0.4", 51000)].into()
        );
    }

    #[test]
    fn one_that_is_being_opened_is_neither_live_nor_gone() {
        let line = |state| format!("header\n 0: 0300400A:1B58 0400400A:A8CA {state} 0:0");
        let it = BTreeSet::from([socket("10.64.0.3", 7000, "10.64.0.4", 43210)]);
        for (state, live, passing) in
            [("01", true, false), ("03", false, true), ("09", false, true), ("06", false, false)]
        {
            let seen = seen(&line(state));
            assert_eq!((seen.live == it, seen.passing == it), (live, passing), "state {state}");
        }
    }

    /// A directory like `/proc`. Each process is in the namespace `net:[1]`, and its `net` holds the tables given, or
    /// nothing if it has ended since. A table that is `None` cannot be read.
    fn proc(name: &str, processes: &[(i32, &[Table])]) -> io::Result<Seen> {
        let proc = std::env::temp_dir().join(format!("newborn-{name}-{}", std::process::id()));
        for (pid, tables) in processes {
            let of = proc.join(pid.to_string());
            fs::create_dir_all(of.join("ns"))?;
            std::os::unix::fs::symlink("net:[1]", of.join("ns/net"))?;
            for (file, text) in *tables {
                fs::create_dir_all(of.join("net"))?;
                match text {
                    Some(text) => fs::write(of.join("net").join(file), text)?,
                    None => fs::create_dir(of.join("net").join(file))?,
                }
            }
        }
        let seen = all(&proc);
        fs::remove_dir_all(&proc)?;
        seen
    }
    type Table = (&'static str, Option<&'static str>);
    const TCP: Table = ("tcp", Some(include_str!("../tests/proc/tcp")));

    #[test]
    fn a_table_that_cannot_be_read_is_not_an_empty_one() {
        assert_eq!(proc("tables", &[(7, &[TCP])]).unwrap().live.len(), 3, "a kernel without IPv6");
        assert!(proc("tables", &[(7, &[("tcp", None)])]).is_err());
        assert!(proc("tables", &[(7, &[TCP, ("tcp6", None)])]).is_err());
    }

    #[test]
    fn when_one_process_of_a_namespace_has_ended_another_is_asked() {
        for there in 1..=8 {
            let tables = |pid| if pid == there { &[TCP][..] } else { &[] };
            let processes: Vec<_> = (1..=8).map(|pid| (pid, tables(pid))).collect();
            assert_eq!(proc("ended", &processes).unwrap().live.len(), 3, "only {there} still runs");
        }
        assert!(proc("ended", &[(1, &[]), (2, &[])]).is_err(), "who else is in it is not known");
    }

    #[test]
    fn nonsense_is_no_socket() {
        assert_eq!(parse("header\n\n 0: zz:1F90 0:0 01\n 1: 0100007F").count(), 0);
    }
}
