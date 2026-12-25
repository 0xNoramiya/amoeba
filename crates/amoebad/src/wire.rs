// SPDX-License-Identifier: Apache-2.0
//! What the daemon says to a machine: bare segments in a caller's name, straight into the tap.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use crate::programs::{Flow, MARK_DAEMON};

/// The gateway of every machine, as virtax writes it.
const GATEWAY: [u8; 6] = [2, 0, 10, 64, 0, 1];
/// Outside the window, so that it is taken for a mistake and answered with what the socket expects. A window may lie
/// around any number, but none is as large as the step from one round to the next.
fn nonsense(round: u32) -> [u8; 4] {
    0x1122_3344_u32.wrapping_add(round << 30).to_be_bytes()
}
const RST: u8 = 0x04;
const ACK: u8 = 0x10;

pub struct Wire(OwnedFd);

impl Wire {
    pub fn new() -> io::Result<Self> {
        // SAFETY: a socket of our own and an option of four bytes.
        unsafe {
            let socket = libc::socket(libc::AF_PACKET, libc::SOCK_RAW | libc::SOCK_CLOEXEC, 0);
            if socket < 0 {
                return Err(io::Error::last_os_error());
            }
            let socket = OwnedFd::from_raw_fd(socket);
            let mark = MARK_DAEMON;
            if libc::setsockopt(socket.as_raw_fd(), libc::SOL_SOCKET, libc::SO_MARK, (&raw const mark).cast(), 4) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(socket))
        }
    }

    /// Resets a stray. It is believed only with the exact number the socket expects next, which is what any packet it
    /// sends acknowledges.
    pub fn reset(&self, tap: u32, hardware: [u8; 6], flow: &Flow, expected: [u8; 4]) -> io::Result<()> {
        self.say(tap, hardware, &segment(hardware, flow, expected, RST))
    }

    /// Has a silent stray speak, so that it can be reset. One that stays silent is asked otherwise in the next round.
    pub fn provoke(&self, tap: u32, hardware: [u8; 6], flow: &Flow, round: u32) -> io::Result<()> {
        self.say(tap, hardware, &segment(hardware, flow, nonsense(round), ACK))
    }

    fn say(&self, tap: u32, hardware: [u8; 6], segment: &[u8]) -> io::Result<()> {
        let mut to = libc::sockaddr_ll {
            sll_family: libc::AF_PACKET as u16,
            sll_protocol: (libc::ETH_P_IP as u16).to_be(),
            sll_ifindex: tap as i32,
            sll_hatype: 0,
            sll_pkttype: 0,
            sll_halen: 6,
            sll_addr: [0; 8],
        };
        to.sll_addr[..6].copy_from_slice(&hardware);
        // SAFETY: a socket of our own, a segment and an address as long as we say.
        let sent = unsafe {
            let length = size_of_val(&to) as u32;
            let segment = (segment.as_ptr().cast(), segment.len());
            libc::sendto(self.0.as_raw_fd(), segment.0, segment.1, 0, (&raw const to).cast(), length)
        };
        if sent < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

/// An Ethernet frame with a TCP segment that carries nothing, from the caller to the machine.
fn segment(hardware: [u8; 6], flow: &Flow, sequence: [u8; 4], flags: u8) -> [u8; 54] {
    let mut frame = [0; 54];
    frame[..6].copy_from_slice(&hardware);
    frame[6..12].copy_from_slice(&GATEWAY);
    frame[12] = 0x08; // IPv4
    let (ip, tcp) = frame[14..].split_at_mut(20);
    ip[0] = 0x45;
    ip[3] = 40; // both headers
    ip[8] = 64;
    ip[9] = libc::IPPROTO_TCP as u8;
    ip[12..16].copy_from_slice(&flow.caller);
    ip[16..20].copy_from_slice(&flow.at);
    let checksum = !sum(ip, 0);
    ip[10..12].copy_from_slice(&checksum.to_be_bytes());
    tcp[..2].copy_from_slice(&flow.caller_port);
    tcp[2..4].copy_from_slice(&flow.port);
    tcp[4..8].copy_from_slice(&sequence);
    tcp[12] = 5 << 4;
    tcp[13] = flags;
    // The pseudo header: both addresses, the protocol and the length of the segment.
    let checksum = !sum(tcp, u32::from(sum(&ip[12..20], 0)) + libc::IPPROTO_TCP as u32 + 20);
    tcp[16..18].copy_from_slice(&checksum.to_be_bytes());
    frame
}

/// The ones' complement sum of 16-bit words, from `start`.
fn sum(bytes: &[u8], start: u32) -> u16 {
    let mut sum = bytes.chunks(2).fold(start, |sum, two| sum + u32::from(u16::from_be_bytes([two[0], two[1]])));
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    sum as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOW: Flow =
        Flow { at: [10, 64, 0, 3], caller: [10, 64, 0, 4], caller_port: [0xa8, 0xca], port: [0x1b, 0x58] };

    #[test]
    fn both_checksums_hold() {
        let frame = segment([2, 0, 10, 64, 0, 3], &FLOW, [1, 2, 3, 4], RST);
        let (ip, tcp) = frame[14..].split_at(20);
        assert_eq!(sum(ip, 0), 0xffff);
        assert_eq!(sum(tcp, u32::from(sum(&ip[12..20], 0)) + 6 + 20), 0xffff);
    }

    #[test]
    fn no_window_holds_the_nonsense_of_two_rounds() {
        const LARGEST: u32 = 65535 << 14;
        let numbers = [0, 1, 2, 3].map(|round| u32::from_be_bytes(nonsense(round)));
        for (at, one) in numbers.iter().enumerate() {
            assert!(
                numbers[at + 1..].iter().all(|other| one.wrapping_sub(*other).min(other.wrapping_sub(*one)) > LARGEST)
            );
        }
    }

    #[test]
    fn a_reset_goes_from_the_caller_to_the_machine_with_the_number_it_expects() {
        let frame = segment([2, 0, 10, 64, 0, 3], &FLOW, [1, 2, 3, 4], RST);
        assert_eq!(frame[26..34], [10, 64, 0, 4, 10, 64, 0, 3]);
        assert_eq!(frame[34..38], [0xa8, 0xca, 0x1b, 0x58]);
        assert_eq!(frame[38..42], [1, 2, 3, 4]);
        assert_eq!(frame[47], RST);
    }
}
