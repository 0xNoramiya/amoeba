// SPDX-License-Identifier: Apache-2.0
//! One secret for both halves. With SYN cookies a kernel remembers nothing of a caller it has answered: all of it is in
//! the number the caller sends back, under a secret. Halves of one machine share that secret, if it was there before the
//! division, and then one of them can answer and another take the connection. The kernel makes it with the first cookie.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::sockets;

/// 2 is a cookie for everybody. 1 is for when the queue is full.
const COOKIES: Setting = ("/proc/sys/net/ipv4/tcp_syncookies", "2");
/// How many closed connections the kernel remembers for a minute. It answers a caller who comes back from the same port in
/// that time with a number that is no cookie, and nobody else can take such a connection.
const CLOSED: Setting = ("/proc/sys/net/ipv4/tcp_max_tw_buckets", "0");
type Setting = (&'static str, &'static str);

/// What the settings of a network namespace were.
pub type Before = [String; 2];

/// Has every network namespace in which somebody listens at one of these ports answer with cookies, and makes the first.
/// Returns what was set before, by namespace.
pub fn on(proc: &Path, ports: &[u16]) -> io::Result<BTreeMap<PathBuf, Before>> {
    let (mut theirs, mut heard) = (Vec::new(), Vec::new());
    for (space, nets) in sockets::spaces(proc)? {
        let Some((net, there)) = nets.into_iter().find_map(|net| listening(&net).ok().map(|there| (net, there))) else {
            continue;
        };
        if ports.iter().any(|port| there.contains(port)) {
            theirs.push((space, net));
            heard.extend(there);
        }
    }
    if let Some(port) = ports.iter().find(|port| !heard.contains(port)) {
        return Err(io::Error::other(format!("nobody listens at port {port}: start the program first")));
    }
    let mut before = BTreeMap::new();
    for (space, net) in theirs {
        let done = within(&net, settings).and_then(|was| {
            before.insert(space, was);
            within(&net, set_and_make_one)
        });
        if let Err(error) = done {
            // All of them or none.
            off(proc, &before)?;
            return Err(error);
        }
    }
    Ok(before)
}

/// Sets things back to how they were. A namespace that is gone needs nothing.
pub fn off(proc: &Path, before: &BTreeMap<PathBuf, Before>) -> io::Result<()> {
    for (space, nets) in sockets::spaces(proc)? {
        if let (Some(before), Some(net)) = (before.get(&space), nets.first()) {
            within(net, || [COOKIES, CLOSED].iter().zip(before).try_for_each(|((file, _), was)| fs::write(file, was)))?;
        }
    }
    Ok(())
}

fn settings() -> io::Result<Before> {
    Ok([fs::read_to_string(COOKIES.0)?, fs::read_to_string(CLOSED.0)?])
}

fn set_and_make_one() -> io::Result<()> {
    for (file, value) in [COOKIES, CLOSED] {
        fs::write(file, value)?;
    }
    // At a listener of our own: the program hears nothing of it, and the secret is one for the whole kernel.
    let made = made()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    TcpStream::connect_timeout(&listener.local_addr()?, Duration::from_secs(1))?;
    if self::made()? > made { Ok(()) } else { Err(io::Error::other("the kernel answers without SYN cookies")) }
}

/// How many cookies were made in the namespace this thread is in.
fn made() -> io::Result<u64> {
    sent(&fs::read_to_string("/proc/thread-self/net/netstat")?)
        .ok_or_else(|| io::Error::other("the kernel does not count SYN cookies"))
}

/// `SyncookiesSent` in the text of a `/proc/net/netstat`: a line of names, and a line of numbers below it.
fn sent(netstat: &str) -> Option<u64> {
    let mut lines = netstat.lines().filter(|line| line.starts_with("TcpExt:"));
    let (names, numbers) = (lines.next()?, lines.next()?);
    let mut both = names.split_ascii_whitespace().zip(numbers.split_ascii_whitespace());
    both.find(|(name, _)| *name == "SyncookiesSent")?.1.parse().ok()
}

/// The ports somebody listens at, going by a `/proc/PID/net`.
fn listening(net: &Path) -> io::Result<Vec<u16>> {
    let mut ports = ports_of(&fs::read_to_string(net.join("tcp"))?);
    // A kernel can be without IPv6.
    ports.extend(ports_of(&fs::read_to_string(net.join("tcp6")).unwrap_or_default()));
    Ok(ports)
}

fn ports_of(table: &str) -> Vec<u16> {
    let port = |line: &str| {
        let mut words = line.split_ascii_whitespace().skip(1);
        let (here, state) = (words.next()?, words.nth(1)?);
        (state == "0A").then(|| u16::from_str_radix(here.rsplit_once(':')?.1, 16).ok()).flatten()
    };
    table.lines().skip(1).filter_map(port).collect()
}

/// Does something in the network namespace that `net`, a `/proc/PID/net`, shows. In a thread of its own, which is there
/// for good.
fn within<T: Send>(net: &Path, work: impl FnOnce() -> io::Result<T> + Send) -> io::Result<T> {
    let space = File::open(net.with_file_name("ns/net"))?;
    std::thread::scope(|scope| {
        let there = scope.spawn(|| {
            // SAFETY: a descriptor of our own, and no memory given.
            if unsafe { libc::setns(space.as_raw_fd(), libc::CLONE_NEWNET) } < 0 {
                return Err(io::Error::last_os_error());
            }
            work()
        });
        there.join().unwrap_or_else(|_| Err(io::Error::other("the thread in the other namespace panicked")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_listens_is_found_on_either_family() {
        let table = "  sl  local_address rem_address   st\n   \
            0: 00000000:1F90 00000000:0000 0A 0:0\n   \
            1: 0300400A:1F91 0400400A:A8CA 01 0:0\n";
        assert_eq!(ports_of(table), [8080]);
        let table = "header\n 0: 00000000000000000000000000000000:1B58 00000000000000000000000000000000:0000 0A 0:0";
        assert_eq!(ports_of(table), [7000]);
    }

    #[test]
    fn nothing_is_set_when_nobody_listens_at_one_of_the_ports() {
        // A process in a namespace that cannot be entered: whoever tries to set something there fails otherwise.
        let proc = std::env::temp_dir().join(format!("cookies-{}", std::process::id()));
        fs::create_dir_all(proc.join("7/net")).unwrap();
        fs::create_dir_all(proc.join("7/ns")).unwrap();
        fs::write(proc.join("7/net/tcp"), "header\n 0: 00000000:1F90 00000000:0000 0A 0:0\n").unwrap();
        std::os::unix::fs::symlink("net:[1]", proc.join("7/ns/net")).unwrap();
        let why = on(&proc, &[8080, 9999]).unwrap_err().to_string();
        fs::remove_dir_all(&proc).unwrap();
        assert!(why.contains("nobody listens at port 9999"), "{why}");
    }

    #[test]
    fn cookies_are_counted_by_the_name_above_them() {
        let text = "TcpExt: SyncookiesFailed SyncookiesSent X\nTcpExt: 3 41 5\nIpExt: SyncookiesSent\nIpExt: 9\n";
        assert_eq!(sent(text), Some(41));
        assert_eq!(sent("IpExt: A\nIpExt: 1\n"), None);
    }
}
