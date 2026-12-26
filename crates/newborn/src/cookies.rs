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
    let (mut before, mut heard) = (BTreeMap::new(), Vec::new());
    for (space, nets) in sockets::spaces(proc)? {
        let Some((net, there)) = nets.iter().find_map(|net| Some((net, listening(net).ok()?))) else { continue };
        let ours: Vec<u16> = ports.iter().copied().filter(|port| there.contains(port)).collect();
        if !ours.is_empty() {
            before.insert(space, within(net, set_and_make_one)?);
            heard.extend(ours);
        }
    }
    match ports.iter().find(|port| !heard.contains(port)) {
        Some(port) => Err(io::Error::other(format!("nobody listens at port {port}: start the program first"))),
        None => Ok(before),
    }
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

fn set_and_make_one() -> io::Result<Before> {
    let before = [fs::read_to_string(COOKIES.0)?, fs::read_to_string(CLOSED.0)?];
    for (file, value) in [COOKIES, CLOSED] {
        fs::write(file, value)?;
    }
    // At a listener of our own: the program hears nothing of it, and the secret is one for the whole kernel.
    let made = made()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    TcpStream::connect_timeout(&listener.local_addr()?, Duration::from_secs(1))?;
    if self::made()? > made { Ok(before) } else { Err(io::Error::other("the kernel answers without SYN cookies")) }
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
    fn cookies_are_counted_by_the_name_above_them() {
        let text = "TcpExt: SyncookiesFailed SyncookiesSent X\nTcpExt: 3 41 5\nIpExt: SyncookiesSent\nIpExt: 9\n";
        assert_eq!(sent(text), Some(41));
        assert_eq!(sent("IpExt: A\nIpExt: 1\n"), None);
    }
}
