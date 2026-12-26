// SPDX-License-Identifier: Apache-2.0
//! What the daemon says to a machine: bare segments in a caller's name, straight into the tap.

use std::io;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use crate::programs::{Flow, MARK_DAEMON};

/// The gateway of every machine, as virtax writes it.
const GATEWAY: [u8; 6] = [2, 0, 10, 64, 0, 1];
/// 192.0.2.1, an address of documents only.
const NOBODY: [u8; 4] = [192, 0, 2, 1];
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

    /// Dials a machine as a caller nobody has.
    pub fn dial(&self, tap: u32, hardware: [u8; 6], at: Ipv4Addr, port: u16) -> io::Result<()> {
        let flow = Flow { at: at.octets(), caller: NOBODY, caller_port: [0, 1], port: port.to_be_bytes() };
        self.say(tap, hardware, &segment(hardware, &flow, [0; 4], SYN))
    }

    /// Puts a frame into a tap, to the machine behind it. One that her queue has no room for is lost like any other on
    /// its way: whoever waits for an answer says it again.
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
        match io::Error::last_os_error() {
            error if sent < 0 && error.raw_os_error() != Some(libc::ENOBUFS) => Err(error),
            _ => Ok(()),
        }
    }
}

/// An Ethernet frame with a TCP segment that carries nothing, from the caller to the machine.
fn segment(hardware: [u8; 6], flow: &Flow, sequence: [u8; 4], flags: u8) -> [u8; 54] {
    frame(GATEWAY, hardware, flow, sequence, [0; 4], flags)
}

/// The same between any two: from the flow's caller to whom they call.
fn frame(from: [u8; 6], to: [u8; 6], flow: &Flow, sequence: [u8; 4], heard: [u8; 4], flags: u8) -> [u8; 54] {
    let mut frame = [0; 54];
    frame[..6].copy_from_slice(&to);
    frame[6..12].copy_from_slice(&from);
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
    tcp[8..12].copy_from_slice(&heard);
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
pub type Place = ([u8; 4], usize, u8);

/// Whether a packet arrived as it was sent, going by its sum. One that never left this server has only the part of it in
/// its place that is about the addresses, and so has one that the kernel put together from several, after it looked.
pub fn is_sound(packet: &[u8]) -> bool {
    let Some((tcp, _, end)) = parts(packet) else { return false };
    let addresses = sum(&packet[26..34], libc::IPPROTO_TCP as u32 + (end - tcp) as u32);
    sum(&packet[tcp..end], addresses.into()) == 0xffff || packet[tcp + 16..tcp + 18] == addresses.to_be_bytes()
}

pub fn place(packet: &[u8]) -> Option<Place> {
    let (tcp, payload, end) = parts(packet)?;
    Some((packet[tcp + 4..tcp + 8].try_into().ok()?, end - payload, packet[tcp + 13] & (FIN | SYN | RST)))
}

/// The number of a packet's first byte, what it says, and whether that is the last its side has to say.
pub fn words(packet: &[u8]) -> Option<(u32, &[u8], bool)> {
    let (tcp, payload, end) = parts(packet)?;
    let sequence = u32::from_be_bytes(packet[tcp + 4..tcp + 8].try_into().ok()?);
    Some((sequence, &packet[payload..end], packet[tcp + 13] & FIN != 0))
}

/// Whether a packet opens the connection whose first byte has the number `begins`.
pub fn opens(packet: &[u8], begins: u32) -> bool {
    dials(packet) && words(packet).is_some_and(|(sequence, ..)| sequence.wrapping_add(1) == begins)
}

/// What the machine with this hardware address would say to hang up on whoever said `packet`.
pub fn refusal(packet: &[u8], hardware: [u8; 6]) -> Option<[u8; 54]> {
    let (sequence, said, last) = words(packet)?;
    let heard = sequence.wrapping_add(said.len() as u32 + u32::from(last));
    answer(packet, hardware, heard, RST | ACK)
}

/// What she would say to have heard everything before the number `heard`, to whoever said `packet`.
pub fn heard(packet: &[u8], hardware: [u8; 6], heard: u32) -> Option<Vec<u8>> {
    let (tcp, payload, _) = parts(packet)?;
    let mut frame = answer(packet, hardware, heard, ACK)?.to_vec();
    // In units nobody but the caller and the member know. Room for a name in any of them, and for no more than a
    // member has in the usual one, 128 bytes.
    frame[48..50].copy_from_slice(&512_u16.to_be_bytes());
    if let Some(times) = times(&packet[tcp + 20..payload]) {
        // Hers is the one the caller heard last: her clock must not run backwards. No operation, twice, fills the word.
        frame.extend([1, 1, 8, 10]);
        frame.extend(&times[4..]);
        frame.extend(&times[..4]);
        frame[46] = 8 << 4;
        frame[17] += 12;
    }
    let to = frame[..6].try_into().ok()?;
    cut(&frame, to, 1500).pop()
}

/// The clocks in the options of a TCP header: the sender's, and the one they heard last.
fn times(options: &[u8]) -> Option<[u8; 8]> {
    options[times_at(options)?..].first_chunk().copied()
}

/// Where they are, if all eight bytes of them are there.
fn times_at(options: &[u8]) -> Option<usize> {
    let mut at = 0;
    loop {
        match *options.get(at..)? {
            [1, ..] => at += 1,
            [8, 10, ..] => return (at + 10 <= options.len()).then_some(at + 2),
            [kind, length, ..] if kind != 0 && length >= 2 => at += usize::from(length),
            _ => return None,
        }
    }
}

/// The same packet of a caller who was told a time so much later, in milliseconds.
pub fn told_later(mut packet: Vec<u8>, later: u32) -> Vec<u8> {
    let times = |(tcp, payload, _): (usize, usize, usize)| Some(tcp + 20 + times_at(&packet[tcp + 20..payload])? + 4);
    if let Some(at) = parts(&packet).and_then(times) {
        let told = packet[at..].first_chunk().map_or(0, |told| u32::from_be_bytes(*told));
        packet[at..at + 4].copy_from_slice(&told.wrapping_add(later).to_be_bytes());
    }
    packet
}

/// A packet that says `words` in place of its own, and hangs up behind them if they are the `last`.
pub fn saying(packet: &[u8], words: &[u8], last: bool) -> Option<Vec<u8>> {
    let (tcp, payload, _) = parts(packet)?;
    let mut packet = [&packet[..payload], words].concat();
    let length = u16::try_from(packet.len() - 14).ok()?;
    packet[16..18].copy_from_slice(&length.to_be_bytes());
    packet[tcp + 13] |= if last { FIN } else { 0 };
    Some(packet)
}

fn answer(packet: &[u8], hardware: [u8; 6], heard: u32, flags: u8) -> Option<[u8; 54]> {
    let (tcp, ..) = parts(packet)?;
    let to: [u8; 6] = packet[6..12].try_into().ok()?;
    let there = Flow {
        at: packet[26..30].try_into().ok()?,
        caller: packet[30..34].try_into().ok()?,
        caller_port: packet[tcp + 2..tcp + 4].try_into().ok()?,
        port: packet[tcp..tcp + 2].try_into().ok()?,
    };
    let expected = packet[tcp + 8..tcp + 12].try_into().ok()?;
    Some(frame(hardware, to, &there, expected, heard.to_be_bytes(), flags))
}

/// Whether a packet breaks a connection off.
pub fn resets(packet: &[u8]) -> bool {
    parts(packet).is_some_and(|(tcp, ..)| packet[tcp + 13] & RST != 0)
}

/// Whether a kernel says with it that it knows of no such connection. One that had it and breaks it off acknowledges
/// something too.
pub fn refuses(packet: &[u8]) -> bool {
    parts(packet).is_some_and(|(tcp, ..)| packet[tcp + 13] & (RST | ACK) == RST)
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

    /// The same packet of a caller who tells the time, and the last one they were told.
    pub fn timed(packet: &[u8], theirs: u32, heard: u32) -> Vec<u8> {
        let mut timed = packet.to_vec();
        timed.splice(54..54, [&[1, 1, 8, 10][..], &theirs.to_be_bytes(), &heard.to_be_bytes()].concat());
        (timed[46], timed[17]) = (8 << 4, timed[17] + 12);
        timed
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
    fn a_damaged_packet_is_told_from_one_without_a_sum() {
        for whole in [&b"GET /room/one "[..], b"GET /room/four ", b""] {
            let [sent] = &cut(&packet(1000, 77, whole), [0; 6], 1500)[..] else { panic!("one frame") };
            assert!(is_sound(sent) && is_sound(&[&sent[..], &[7, 7]].concat()), "what fills it up is none of it");
            for at in 34..sent.len() {
                let mut damaged = sent.clone();
                damaged[at] ^= 4;
                assert!(!is_sound(&damaged), "at byte {at}");
            }
            let mut unfinished = sent.clone();
            let addresses = sum(&sent[26..34], libc::IPPROTO_TCP as u32 + (sent.len() - 34) as u32);
            unfinished[50..52].copy_from_slice(&addresses.to_be_bytes());
            assert!(is_sound(&unfinished));
        }
    }

    #[test]
    fn only_a_first_packet_dials() {
        let with = |flags| segment([2, 0, 10, 64, 0, 3], &FLOW, [1, 2, 3, 4], flags);
        assert!(dials(&with(SYN)));
        assert!(!dials(&with(SYN | ACK)) && !dials(&with(ACK)) && !dials(&with(SYN)[..40]));
    }

    #[test]
    fn a_refusal_goes_back_with_the_numbers_the_caller_expects() {
        let said = packet(1000, 77, b"GET /");
        let hers = [2, 0, 10, 64, 0, 9];
        let frame = refusal(&said, hers).unwrap();
        assert_eq!((&frame[..6], &frame[6..12]), (&said[6..12], &hers[..]));
        assert_eq!((&frame[26..30], &frame[30..34]), (&said[30..34], &said[26..30]));
        assert_eq!((&frame[34..36], &frame[36..38]), (&said[36..38], &said[34..36]));
        assert_eq!((&frame[38..42], &frame[42..46]), (&77_u32.to_be_bytes()[..], &1005_u32.to_be_bytes()[..]));
        assert_eq!(frame[47], RST | ACK);
    }

    #[test]
    fn who_was_heard_is_told_so_and_the_clock_does_not_run_back() {
        let plain = packet(1000, 77, b"GET /");
        let frame = heard(&plain, [2, 0, 10, 64, 0, 9], 1005).unwrap();
        assert_eq!((&frame[38..42], &frame[42..46]), (&77_u32.to_be_bytes()[..], &1005_u32.to_be_bytes()[..]));
        assert_eq!((frame[47], frame.len()), (ACK, 54), "no clock is told to one who tells none");
        let frame = heard(&timed(&plain, 9, 5), [2, 0, 10, 64, 0, 9], 1005).unwrap();
        assert_eq!((&frame[54..], frame[46], frame[17]), (&[1, 1, 8, 10, 0, 0, 0, 5, 0, 0, 0, 9][..], 0x80, 52));
        let around = u32::from(sum(&frame[26..34], 0)) + libc::IPPROTO_TCP as u32 + 32;
        assert_eq!((sum(&frame[14..34], 0), sum(&frame[34..], around)), (0xffff, 0xffff));
    }

    #[test]
    fn a_packet_can_say_more_than_it_said() {
        let more = saying(&packet(1000, 77, b"GET /"), b"GET /room/one ", true).unwrap();
        assert_eq!(words(&more), Some((1000, &b"GET /room/one "[..], true)));
    }

    #[test]
    fn a_first_packet_said_again_is_known_by_its_number() {
        let first = segment([2, 0, 10, 64, 0, 3], &FLOW, u32::MAX.to_be_bytes(), SYN);
        assert!(opens(&first, 0) && !opens(&first, 1) && !opens(&packet(u32::MAX, 0, b""), 0));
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
