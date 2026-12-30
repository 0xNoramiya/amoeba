// SPDX-License-Identifier: Apache-2.0
//! The addresses a daughter holds: the family address, and for a while every other address a copied socket is bound to.

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{fs, io, mem, ptr};

use crate::sockets;

const LOOPBACK: u32 = 1;
/// Whether the kernel accepts packets that claim to come from an address of this machine.
const ACCEPT_LOCAL: &str = "/proc/sys/net/ipv4/conf/all/accept_local";
/// Whether [`hold`] turned that on.
static ACCEPTS: AtomicBool = AtomicBool::new(false);

/// What [`hold`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Addresses this machine does not have, held so that the copied sockets bound to them can be reset.
    pub borrowed: Vec<Ipv4Addr>,
    pub failed: Vec<String>,
}

/// Holds the family address on `lo`, and every other address a copied socket is bound to.
///
/// The ARP rule comes first. With `arp_announce` at 2 the kernel asks for its gateway from the link's own address. If
/// it asked from the family address, virtax would drop the question as spoofed, and the daughter would never send a
/// packet.
///
/// The copy of a call the mother made is bound to the mother's own address, which the daughter does not have. A socket
/// whose address is gone cannot send, so it would never learn that it is dead. We hold its address until it is reset.
/// Only sockets of this network namespace count: one in a container was copied together with its address.
///
/// virtax gives new machines the addresses of machines that are gone. So a copied socket can be connected to an address
/// that is now the daughter's own. The packet that makes this socket send then seems to come from the daughter itself,
/// and is dropped unless that is allowed. The socket's answer never leaves the daughter: its own kernel knows no such
/// connection, and resets it.
pub fn hold(family: Ipv4Addr) -> io::Result<Held> {
    fs::write("/proc/sys/net/ipv4/conf/all/arp_announce", "2")?;
    let mut have: BTreeSet<_> = addresses()?.into_iter().map(|(_, address)| address).collect();
    if have.insert(family) {
        on_loopback(libc::RTM_NEWADDR, family)?;
    }
    let mut held = Held::default();
    for socket in sockets::of(Path::new("/proc/self/net"))?.live {
        if have.insert(socket.here) {
            match on_loopback(libc::RTM_NEWADDR, socket.here) {
                Ok(()) => held.borrowed.push(socket.here),
                Err(error) => held.failed.push(format!("holding {}: {error}", socket.here)),
            }
        }
    }
    if !held.borrowed.is_empty() && fs::read_to_string(ACCEPT_LOCAL)?.trim() == "0" {
        fs::write(ACCEPT_LOCAL, "1")?;
        ACCEPTS.store(true, Ordering::Relaxed);
    }
    Ok(held)
}

/// Gives up the addresses [`hold`] borrowed. Returns how many.
pub fn release(borrowed: &[Ipv4Addr]) -> io::Result<u32> {
    if ACCEPTS.swap(false, Ordering::Relaxed) {
        fs::write(ACCEPT_LOCAL, "0")?;
    }
    let mut released = 0;
    for (_, address) in addresses()?.iter().filter(|(link, address)| link == "lo" && borrowed.contains(address)) {
        on_loopback(libc::RTM_DELADDR, *address)?;
        released += 1;
    }
    Ok(released)
}

/// Every address on `lo` except the family address and loopback's own. The command line takes these for borrowed.
pub fn others_on_loopback(family: Ipv4Addr) -> io::Result<Vec<Ipv4Addr>> {
    let on_loopback = addresses()?.into_iter().filter(|(link, _)| link == "lo").map(|(_, address)| address);
    Ok(on_loopback.filter(|address| *address != family && !address.is_loopback()).collect())
}

/// Routes packets to `there` over `link`, with the link's own address as their source. On a second network virtax
/// passes only packets that carry the machine's address there. A program that calls has not chosen a source address: it
/// gets one from the route.
pub fn route(there: Ipv4Addr, link: &str) -> io::Result<()> {
    let link = std::ffi::CString::new(link)?;
    // SAFETY: rtentry is plain integers, pointers and addresses, for which zero is a valid value.
    let mut route: libc::rtentry = unsafe { mem::zeroed() };
    let to = libc::sockaddr_in {
        sin_family: libc::AF_INET as u16,
        sin_port: 0,
        sin_addr: libc::in_addr { s_addr: u32::from_ne_bytes(there.octets()) },
        sin_zero: [0; 8],
    };
    // SAFETY: both are 16 bytes, and a sockaddr_in is always passed as a sockaddr.
    route.rt_dst = unsafe { mem::transmute::<libc::sockaddr_in, libc::sockaddr>(to) };
    (route.rt_flags, route.rt_dev) = (libc::RTF_UP | libc::RTF_HOST, link.as_ptr().cast_mut());
    // SAFETY: the socket is our own, and the link name in the route lives until the call returns.
    let done = unsafe {
        let socket = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if socket < 0 {
            return Err(io::Error::last_os_error());
        }
        let socket = OwnedFd::from_raw_fd(socket);
        match libc::ioctl(socket.as_raw_fd(), libc::SIOCADDRT as _, &raw const route) {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    };
    // The mother had this route too, so the daughter may have it already.
    done.or_else(|error| if error.raw_os_error() == Some(libc::EEXIST) { Ok(()) } else { Err(error) })
}

/// Every IPv4 address of this network namespace, with the name of its link.
fn addresses() -> io::Result<Vec<(String, Ipv4Addr)>> {
    let mut first = ptr::null_mut();
    // SAFETY: getifaddrs stores a list it allocates in `first`. It is freed below, and nothing in it is kept.
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut found = Vec::new();
    let mut at = first;
    while !at.is_null() {
        // SAFETY: `at` is an entry of the list. Its name is a C string, and its address, if there is one of family
        // AF_INET, is a sockaddr_in.
        unsafe {
            let entry = &*at;
            if !entry.ifa_addr.is_null() && i32::from((*entry.ifa_addr).sa_family) == libc::AF_INET {
                let address = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
                let name = std::ffi::CStr::from_ptr(entry.ifa_name).to_string_lossy().into_owned();
                found.push((name, Ipv4Addr::from(address.sin_addr.s_addr.to_ne_bytes())));
            }
            at = entry.ifa_next;
        }
    }
    // SAFETY: this is the list getifaddrs returned.
    unsafe { libc::freeifaddrs(first) };
    Ok(found)
}

#[repr(C)]
struct Attribute {
    length: u16,
    kind: u16,
    address: [u8; 4],
}
#[repr(C)]
struct Ask {
    header: libc::nlmsghdr,
    about: libc::ifaddrmsg,
    address: Attribute,
    local: Attribute,
}

/// Adds or removes a /32 on `lo` by netlink, because a guest image may have no `ip`.
fn on_loopback(kind: u16, address: Ipv4Addr) -> io::Result<()> {
    let attribute = |kind| Attribute { length: 8, kind, address: address.octets() };
    let create = if kind == libc::RTM_NEWADDR { libc::NLM_F_CREATE | libc::NLM_F_REPLACE } else { 0 };
    let ask = Ask {
        header: libc::nlmsghdr {
            nlmsg_len: mem::size_of::<Ask>() as u32,
            nlmsg_type: kind,
            nlmsg_flags: (libc::NLM_F_REQUEST | libc::NLM_F_ACK | create) as u16,
            nlmsg_seq: 0,
            nlmsg_pid: 0,
        },
        about: libc::ifaddrmsg {
            ifa_family: libc::AF_INET as u8,
            ifa_prefixlen: 32,
            ifa_flags: 0,
            ifa_scope: libc::RT_SCOPE_UNIVERSE,
            ifa_index: LOOPBACK,
        },
        address: attribute(libc::IFA_ADDRESS),
        local: attribute(libc::IFA_LOCAL),
    };
    let mut answer = [0u8; 512];
    // SAFETY: the socket is our own, every byte of the message is set (the structs have no padding: 16 + 8 + 8 + 8),
    // and the buffer is as long as we say.
    let got = unsafe {
        let socket = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_ROUTE);
        if socket < 0 {
            return Err(io::Error::last_os_error());
        }
        let socket = OwnedFd::from_raw_fd(socket);
        if libc::send(socket.as_raw_fd(), (&raw const ask).cast(), mem::size_of::<Ask>(), 0) < 0 {
            return Err(io::Error::last_os_error());
        }
        libc::recv(socket.as_raw_fd(), answer.as_mut_ptr().cast(), answer.len(), 0)
    };
    // The answer is a header of 16 bytes and then the error, 0 for none.
    match got {
        20.. => match i32::from_ne_bytes([answer[16], answer[17], answer[18], answer[19]]) {
            0 => Ok(()),
            error => Err(io::Error::from_raw_os_error(-error)),
        },
        _ => Err(io::Error::other("netlink said nothing")),
    }
}

const _: () = assert!(mem::size_of::<Ask>() == 40);
