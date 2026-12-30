// SPDX-License-Identifier: Apache-2.0
//! Records the packets at a machine's tap, in a file that tcpdump and Wireshark read.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A recording ends at this size, so that traffic from others cannot fill the disk.
const MOST: u64 = 256 << 20;
/// The largest packet at a tap, with its Ethernet header.
const LARGEST: usize = 65_600;

fn header() -> [u8; 24] {
    let mut it = [0; 24];
    it[0..4].copy_from_slice(&0xa1b2_c3d4_u32.to_le_bytes()); // times in microseconds
    it[4..6].copy_from_slice(&2u16.to_le_bytes());
    it[6..8].copy_from_slice(&4u16.to_le_bytes());
    it[16..20].copy_from_slice(&(LARGEST as u32).to_le_bytes());
    it[20..24].copy_from_slice(&1u32.to_le_bytes()); // Ethernet
    it
}

fn entry(at: Duration, packet: &[u8]) -> Vec<u8> {
    let length = (packet.len() as u32).to_le_bytes();
    let mut it = Vec::with_capacity(16 + packet.len());
    it.extend((at.as_secs() as u32).to_le_bytes());
    it.extend(at.subsec_micros().to_le_bytes());
    it.extend(length);
    it.extend(length);
    it.extend(packet);
    it
}

/// A socket that receives every packet at this tap, in both directions.
fn listen(tap: u32) -> io::Result<OwnedFd> {
    let all = (libc::ETH_P_ALL as u16).to_be();
    let check = |result: i32| if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result) };
    // SAFETY: the socket is ours alone, and the address lives until bind returns.
    unsafe {
        let fd = check(libc::socket(libc::AF_PACKET, libc::SOCK_RAW | libc::SOCK_CLOEXEC, all.into()))?;
        let socket = OwnedFd::from_raw_fd(fd);
        let mut at: libc::sockaddr_ll = std::mem::zeroed();
        (at.sll_family, at.sll_protocol, at.sll_ifindex) = (libc::AF_PACKET as u16, all, tap as i32);
        check(libc::bind(fd, (&raw const at).cast(), size_of_val(&at) as u32))?;
        Ok(socket)
    }
}

/// Continues the recording at `path`, or begins it, until the tap is gone or it is full. Returns once it listens.
pub fn record(tap: u32, path: &Path) -> io::Result<()> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let mut file = OpenOptions::new().create(true).append(true).mode(0o600).open(path)?;
    let mut size = file.metadata()?.len();
    if size == 0 {
        file.write_all(&header())?;
        size = header().len() as u64;
    }
    let socket = listen(tap)?;
    let path = path.to_owned();
    std::thread::spawn(move || {
        let why = write_down(&socket, &mut file, size);
        println!("the recording {} has ended: {why}", path.display());
    });
    Ok(())
}

fn write_down(socket: &OwnedFd, file: &mut File, mut size: u64) -> io::Error {
    let mut packet = vec![0u8; LARGEST];
    loop {
        // SAFETY: the kernel writes at most `packet.len()` bytes into it.
        let got = unsafe { libc::recv(socket.as_raw_fd(), packet.as_mut_ptr().cast(), packet.len(), 0) };
        let Ok(got) = usize::try_from(got) else {
            match io::Error::last_os_error() {
                error if error.kind() == io::ErrorKind::Interrupted => continue,
                error => return error, // the tap is gone
            }
        };
        let entry = entry(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default(), &packet[..got]);
        size += entry.len() as u64;
        if size > MOST {
            return io::Error::other("it is as long as it may get");
        }
        if let Err(error) = file.write_all(&entry) {
            return error;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_what_tcpdump_reads() {
        let it = [header().as_slice(), &entry(Duration::from_micros(3_000_007), b"packet")].concat();
        assert_eq!(it[..4], [0xd4, 0xc3, 0xb2, 0xa1]);
        assert_eq!(it[24..40], [3, 0, 0, 0, 7, 0, 0, 0, 6, 0, 0, 0, 6, 0, 0, 0]);
        assert_eq!(&it[40..], b"packet");
    }
}
