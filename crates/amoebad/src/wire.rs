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
const FIN: u8 = 0x01;
const SYN: u8 = 0x02;
const RST: u8 = 0x04;
const PSH: u8 = 0x08;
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

    /// Puts a frame into a tap, to the machine behind it.
    pub fn say(&self, tap: u32, hardware: [u8; 6], segment: &[u8]) -> io::Result<()> {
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

/// Where the headers of a frame end and what it carries begins: the IP header, the TCP header, the payload.
fn parts(frame: &[u8]) -> Option<(usize, usize, usize)> {
    let ip = frame.get(14..34)?;
    let tcp = 14 + usize::from(ip[0] & 15) * 4;
    let payload = tcp + usize::from(frame.get(tcp + 12)? >> 4) * 4;
    let end = 14 + usize::from(u16::from_be_bytes([ip[2], ip[3]]));
    (tcp >= 34 && payload >= tcp + 20 && payload <= end && end <= frame.len()).then_some((tcp, payload, end))
}

/// Which bytes of its connection a packet carries, and whether it opens, ends or resets it: two packets with the same
/// place say the same.
pub fn place(packet: &[u8]) -> Option<([u8; 4], usize, u8)> {
    let (tcp, payload, end) = parts(packet)?;
    Some((packet[tcp + 4..tcp + 8].try_into().ok()?, end - payload, packet[tcp + 13] & (FIN | SYN | RST)))
}

/// Whether a packet opens a connection.
pub fn dials(packet: &[u8]) -> bool {
    parts(packet).is_some_and(|(tcp, ..)| packet[tcp + 13] & (SYN | ACK) == SYN)
}

/// A packet as frames of at most `mtu` bytes behind the Ethernet header, to `hardware`. All sums are made anew: a packet
/// that never left this server comes without one.
pub fn cut(packet: &[u8], hardware: [u8; 6], mtu: usize) -> Vec<Vec<u8>> {
    let Some((tcp, payload, end)) = parts(packet) else { return Vec::new() };
    let (head, bytes) = (&packet[..payload], &packet[payload..end]);
    let most = mtu - (payload - 14);
    let first = u32::from_be_bytes([head[tcp + 4], head[tcp + 5], head[tcp + 6], head[tcp + 7]]);
    let pieces = bytes.len().div_ceil(most).max(1);
    let piece = |at: usize| {
        let bytes = &bytes[at * most..bytes.len().min((at + 1) * most)];
        let mut frame = [head, bytes].concat();
        frame[..6].copy_from_slice(&hardware);
        let length = (frame.len() - 14) as u16;
        frame[16..18].copy_from_slice(&length.to_be_bytes());
        frame[24..26].fill(0);
        let checksum = !sum(&frame[14..tcp], 0);
        frame[24..26].copy_from_slice(&checksum.to_be_bytes());
        frame[tcp + 4..tcp + 8].copy_from_slice(&first.wrapping_add((at * most) as u32).to_be_bytes());
        if at + 1 < pieces {
            frame[tcp + 13] &= !(FIN | PSH);
        }
        frame[tcp + 16..tcp + 18].fill(0);
        let around = u32::from(sum(&frame[26..34], 0)) + libc::IPPROTO_TCP as u32 + (frame.len() - tcp) as u32;
        let checksum = !sum(&frame[tcp..], around);
        frame[tcp + 16..tcp + 18].copy_from_slice(&checksum.to_be_bytes());
        frame
    };
    (0..pieces).map(piece).collect()
}

/// The ones' complement sum of 16-bit words, from `start`.
fn sum(bytes: &[u8], start: u32) -> u16 {
    // A last byte without a neighbour counts as if a zero followed.
    let mut sum =
        bytes.chunks(2).fold(start, |sum, two| sum + (u32::from(two[0]) << 8) + two.get(1).map_or(0, |b| (*b).into()));
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    sum as u16
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const FLOW: Flow =
        Flow { at: [10, 64, 0, 3], caller: [10, 64, 0, 4], caller_port: [0xa8, 0xca], port: [0x1b, 0x58] };

    /// A caller's packet as another machine on this server sends it: without checksums.
    pub fn packet(sequence: u32, acknowledged: u32, payload: &[u8]) -> Vec<u8> {
        let mut frame = segment([2, 0, 10, 64, 0, 3], &FLOW, sequence.to_be_bytes(), ACK | PSH).to_vec();
        frame[42..46].copy_from_slice(&acknowledged.to_be_bytes());
        frame[50..52].fill(0);
        frame.extend(payload);
        let length = (frame.len() - 14) as u16;
        frame[16..18].copy_from_slice(&length.to_be_bytes());
        frame
    }

    #[test]
    fn a_large_packet_is_cut_into_frames_that_say_the_same() {
        let bytes: Vec<u8> = (0..4001_u32).map(|at| at as u8).collect();
        let mut whole = packet(u32::MAX - 100, 77, &bytes);
        whole[47] |= FIN;
        // What a short frame is filled up with is none of it.
        let filled = [whole.clone(), vec![9; 5]].concat();
        let frames = cut(&filled, [2, 0, 10, 64, 0, 9], 1500);
        assert_eq!(frames.iter().map(|frame| frame.len() - 54).collect::<Vec<_>>(), [1460, 1460, 1081]);
        assert_eq!(frames.iter().flat_map(|frame| &frame[54..]).copied().collect::<Vec<_>>(), bytes);
        assert_eq!(frames.iter().map(|frame| frame[47]).collect::<Vec<_>>(), [ACK, ACK, ACK | PSH | FIN]);
        for (at, frame) in frames.iter().enumerate() {
            let (ip, tcp) = frame[14..].split_at(20);
            assert_eq!(frame[..6], [2, 0, 10, 64, 0, 9]);
            assert_eq!(tcp[4..8], (u32::MAX - 100).wrapping_add(at as u32 * 1460).to_be_bytes());
            assert_eq!(tcp[8..12], 77_u32.to_be_bytes());
            assert_eq!(sum(ip, 0), 0xffff);
            assert_eq!(sum(tcp, u32::from(sum(&ip[12..20], 0)) + 6 + tcp.len() as u32), 0xffff);
        }
        assert_eq!(cut(&packet(1, 1, b""), [0; 6], 1500).len(), 1, "a bare acknowledgement is one too");
        assert!(cut(&whole[..60], [0; 6], 1500).is_empty(), "less than its header says");
    }

    #[test]
    fn only_a_first_packet_dials() {
        let with = |flags| segment([2, 0, 10, 64, 0, 3], &FLOW, [1, 2, 3, 4], flags);
        assert!(dials(&with(SYN)));
        assert!(!dials(&with(SYN | ACK)) && !dials(&with(ACK)) && !dials(&with(SYN)[..40]));
    }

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
