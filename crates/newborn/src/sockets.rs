// SPDX-License-Identifier: Apache-2.0
//! The live TCP connections of a machine, from `/proc`.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::path::Path;
use std::{fs, io};

/// One end of a connection, as the machine sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Socket {
    pub here: Ipv4Addr,
    pub port: u16,
    pub there: Ipv4Addr,
    pub there_port: u16,
}

/// Established, or closing with one side still talking. A connection in any other state has nothing left to move.
const LIVE: [u8; 4] = [0x01, 0x04, 0x05, 0x08];
/// Being opened, or waiting for the other end's last word: not live, and not gone.
const PASSING: [u8; 3] = [0x03, 0x09, 0x0b];
/// `::ffff:0:0`, before an IPv4 address in `tcp6`, as `/proc` prints it: a server on `::` lists its callers there.
const MAPPED: &str = "0000000000000000FFFF0000";

/// The connections of a machine at one look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub live: BTreeSet<Socket>,
    pub passing: BTreeSet<Socket>,
}

impl Seen {
    /// Adds what the text of a `/proc/net/tcp` or `/proc/net/tcp6` says. What calls itself is left out.
    pub fn add(&mut self, text: &str) {
        for (socket, state) in parse(text) {
            if LIVE.contains(&state) {
                self.live.insert(socket);
            } else if PASSING.contains(&state) {
                self.passing.insert(socket);
            }
        }
    }

    /// Adds the connections of one network namespace: `net` is a `/proc/PID/net`.
    pub fn look(&mut self, net: &Path) {
        // A process can end between two looks, and a kernel can be without IPv6: what is not there has no sockets.
        ["tcp", "tcp6"]
            .iter()
            .filter_map(|file| fs::read_to_string(net.join(file)).ok())
            .for_each(|text| self.add(&text));
    }
}

fn parse(text: &str) -> impl Iterator<Item = (Socket, u8)> + '_ {
    text.lines().skip(1).filter_map(|line| {
        let mut words = line.split_ascii_whitespace().skip(1);
        let (here, there) = (end(words.next()?)?, end(words.next()?)?);
        let state = u8::from_str_radix(words.next()?, 16).ok()?;
        let socket = Socket { here: here.0, port: here.1, there: there.0, there_port: there.1 };
        (!here.0.is_loopback()).then_some((socket, state))
    })
}

fn end(text: &str) -> Option<(Ipv4Addr, u16)> {
    let (address, port) = text.split_once(':')?;
    let address = match address.len() {
        8 => address,
        32 => address.strip_prefix(MAPPED)?,
        _ => return None,
    };
    // The kernel prints the four bytes as one number of the machine's own byte order.
    let address = u32::from_str_radix(address, 16).ok()?;
    Some((Ipv4Addr::from(address.to_ne_bytes()), u16::from_str_radix(port, 16).ok()?))
}

/// The processes there are.
pub fn processes(proc: &Path) -> io::Result<Vec<i32>> {
    Ok(fs::read_dir(proc)?.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok()).collect())
}

/// The connections of one network namespace: `net` is a `/proc/PID/net`.
pub fn of(net: &Path) -> Seen {
    let mut seen = Seen::default();
    seen.look(net);
    seen
}

/// Every connection of the machine, in each of its network namespaces: a program in a container has its own.
pub fn all(proc: &Path) -> io::Result<Seen> {
    let mut spaces = BTreeMap::new();
    for pid in processes(proc)? {
        let of = proc.join(pid.to_string());
        if let Ok(space) = fs::read_link(of.join("ns/net")) {
            spaces.entry(space).or_insert(of.join("net"));
        }
    }
    let mut seen = Seen::default();
    spaces.values().for_each(|net| seen.look(net));
    Ok(seen)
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

    #[test]
    fn nonsense_is_no_socket() {
        assert_eq!(parse("header\n\n 0: zz:1F90 0:0 01\n 1: 0100007F").count(), 0);
    }
}
