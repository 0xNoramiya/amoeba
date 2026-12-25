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
/// `::ffff:0:0`, before an IPv4 address in `tcp6`, as `/proc` prints it: a server on `::` lists its callers there.
const MAPPED: &str = "0000000000000000FFFF0000";

/// The live connections in the text of a `/proc/net/tcp` or `/proc/net/tcp6`. What calls itself is left out.
pub fn parse(text: &str) -> impl Iterator<Item = Socket> + '_ {
    text.lines().skip(1).filter_map(|line| {
        let mut words = line.split_ascii_whitespace().skip(1);
        let (here, there) = (end(words.next()?)?, end(words.next()?)?);
        let state = u8::from_str_radix(words.next()?, 16).ok()?;
        (LIVE.contains(&state) && !here.0.is_loopback()).then_some(Socket {
            here: here.0,
            port: here.1,
            there: there.0,
            there_port: there.1,
        })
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

/// The live connections of one network namespace: `net` is a `/proc/PID/net`.
pub fn of(net: &Path) -> BTreeSet<Socket> {
    // A process can end between two looks, and a kernel can be without IPv6: what is not there has no sockets.
    ["tcp", "tcp6"]
        .iter()
        .filter_map(|file| fs::read_to_string(net.join(file)).ok())
        .flat_map(|text| parse(&text).collect::<Vec<_>>())
        .collect()
}

/// Every live connection of the machine, in each of its network namespaces: a program in a container has its own.
pub fn all(proc: &Path) -> io::Result<BTreeSet<Socket>> {
    let mut spaces = BTreeMap::new();
    for pid in processes(proc)? {
        let of = proc.join(pid.to_string());
        if let Ok(space) = fs::read_link(of.join("ns/net")) {
            spaces.entry(space).or_insert(of.join("net"));
        }
    }
    Ok(spaces.values().flat_map(|net| of(net)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket(here: &str, port: u16, there: &str, there_port: u16) -> Socket {
        Socket { here: here.parse().unwrap(), port, there: there.parse().unwrap(), there_port }
    }

    #[test]
    fn a_table_of_ipv4_gives_the_live_ones_only() {
        let found: Vec<_> = parse(include_str!("../tests/proc/tcp")).collect();
        assert_eq!(
            found,
            [
                socket("10.64.0.3", 7000, "10.64.0.4", 43210),
                socket("10.64.0.3", 37548, "10.64.0.4", 9000),
                socket("10.64.0.3", 7002, "10.64.0.4", 43300),
            ]
        );
    }

    #[test]
    fn a_server_on_every_address_has_its_ipv4_callers_in_tcp6() {
        let found: Vec<_> = parse(include_str!("../tests/proc/tcp6")).collect();
        assert_eq!(found, [socket("10.64.0.3", 8080, "10.64.0.4", 51000)]);
    }

    #[test]
    fn nonsense_is_no_socket() {
        assert_eq!(parse("header\n\n 0: zz:1F90 0:0 01\n 1: 0100007F").count(), 0);
    }
}
