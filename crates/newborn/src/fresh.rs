// SPDX-License-Identifier: Apache-2.0
//! Makes every process draw randomness of its own again.
//!
//! Two copies of a machine hold the same generators in memory. virtax reseeds the kernel's, not the programs'. Two
//! kinds can be set right from outside, in any program and without its help:
//!
//! - **OpenSSL 3** reseeds a generator when the pid it remembers is not the process's, its guard against `fork(2)`. A
//!   copied machine keeps every pid, so the guard never fires. We find the generators (`PROV_DRBG` in
//!   `providers/implementations/rands/drbg_local.h`) by the shape of the fields around that pid, and change it.
//! - **BoringSSL and others** ask the kernel to wipe a page on fork. We find such pages by their flag and wipe them.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::sockets::processes;

/// What was found and changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Freshened {
    pub processes: u32,
    pub wiped: u32,
    pub generators: u32,
}

/// The fields of a `PROV_DRBG` from `fork_id` on, up to and with `reseed_time_interval`.
const SHAPE: usize = 96;
const PIECE: usize = 1 << 20;

fn is_generator(at: &[u8], pid: i32, now: i64) -> bool {
    let int = |from: usize| i32::from_ne_bytes(at[from..from + 4].try_into().expect("four bytes"));
    let long = |from: usize| i64::from_ne_bytes(at[from..from + 8].try_into().expect("eight bytes"));
    // fork_id 0, flags 4, strength 8, max_request 16, min_entropylen 24, max_entropylen 32, min_noncelen 40,
    // max_noncelen 48, max_perslen 56, max_adinlen 64, generate_counter 72, reseed_interval 76, reseed_time 80,
    // reseed_time_interval 88
    int(0) == pid
        && matches!(int(8), 128 | 192 | 256)
        && long(16) == 1 << 16
        && (16..=1024).contains(&long(24))
        && long(32) == i64::from(i32::MAX)
        && (1..=1 << 24).contains(&int(76))
        && (1..=now + 86400).contains(&long(80))
        && (0..=1 << 20).contains(&long(88))
}

/// Where in `piece` generators of `pid` lie. They are aligned to eight bytes.
fn generators(piece: &[u8], pid: i32, now: i64) -> impl Iterator<Item = usize> + '_ {
    let wanted = pid.to_ne_bytes();
    (0..(piece.len() + 1).saturating_sub(SHAPE))
        .step_by(8)
        .filter(move |&at| piece[at..at + 4] == wanted && is_generator(&piece[at..at + SHAPE], pid, now))
}

/// A stretch of memory worth looking at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    from: u64,
    to: u64,
    wiped_on_fork: bool,
}

/// The private, writable, anonymous memory in the text of a `/proc/PID/smaps`.
fn stretches(smaps: impl BufRead) -> io::Result<Vec<Stretch>> {
    let mut found = Vec::new();
    let mut at = None;
    for line in smaps.lines() {
        let line = line?;
        if let Some(flags) = line.strip_prefix("VmFlags:") {
            if let Some((from, to)) = at.take() {
                let wiped_on_fork = flags.split_ascii_whitespace().any(|flag| flag == "wf");
                found.push(Stretch { from, to, wiped_on_fork });
            }
        } else if let Some(range) = header(&line) {
            at = range;
        }
    }
    Ok(found)
}

/// The first line of a mapping: its range when it is the program's own memory, `Some(None)` when it is another
/// mapping, `None` when the line is none.
fn header(line: &str) -> Option<Option<(u64, u64)>> {
    let mut words = line.split_ascii_whitespace();
    let (from, to) = words.next()?.split_once('-')?;
    let (from, to) = (u64::from_str_radix(from, 16).ok()?, u64::from_str_radix(to, 16).ok()?);
    let rights = words.next()?;
    let inode = words.nth(2)?;
    Some((rights.starts_with("rw") && rights.ends_with('p') && inode == "0").then_some((from, to)))
}

/// The pid a process has in its own namespace, the one a library in it knows.
fn pid_inside(status: &str, pid: i32) -> i32 {
    status
        .lines()
        .find_map(|line| line.strip_prefix("NSpid:")?.split_ascii_whitespace().last()?.parse().ok())
        .unwrap_or(pid)
}

fn process(proc: &Path, pid: i32, now: i64, piece: &mut [u8], done: &mut Freshened) -> io::Result<()> {
    let of = proc.join(pid.to_string());
    let inside = pid_inside(&std::fs::read_to_string(of.join("status"))?, pid);
    let stretches = stretches(BufReader::new(File::open(of.join("smaps"))?))?;
    if stretches.is_empty() {
        return Ok(()); // a kernel thread
    }
    let memory = OpenOptions::new().read(true).write(true).open(of.join("mem"))?;
    for stretch in stretches {
        let mut at = stretch.from;
        while at < stretch.to {
            let length = piece.len().min((stretch.to - at) as usize);
            let part = &mut piece[..length];
            if stretch.wiped_on_fork {
                part.fill(0);
                if memory.write_all_at(part, at).is_ok() {
                    done.wiped += 1;
                }
                at += length as u64;
                continue;
            }
            let Ok(got) = memory.read_at(part, at) else { break };
            for place in generators(&part[..got], inside, now) {
                if memory.write_all_at(&0i32.to_ne_bytes(), at + place as u64).is_ok() {
                    done.generators += 1;
                }
            }
            if got < length || at + length as u64 == stretch.to {
                break;
            }
            // Overlap, so that one lying across two pieces is seen whole.
            at += (length - SHAPE) as u64;
        }
    }
    Ok(())
}

/// Goes through every process but this one.
pub fn fresh(proc: &Path) -> io::Result<Freshened> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64);
    let mut done = Freshened::default();
    let mut piece = vec![0; PIECE];
    for pid in processes(proc)? {
        if pid.unsigned_abs() != std::process::id() {
            done.processes += 1;
            // One that has ended meanwhile needs nothing.
            let _ = process(proc, pid, now, &mut piece, &mut done);
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A generator as OpenSSL 3.5 lays it out.
    fn generator(pid: i32) -> [u8; SHAPE] {
        let mut it = [0u8; SHAPE];
        it[0..4].copy_from_slice(&pid.to_ne_bytes());
        it[8..12].copy_from_slice(&256i32.to_ne_bytes());
        it[16..24].copy_from_slice(&(1i64 << 16).to_ne_bytes());
        it[24..32].copy_from_slice(&32i64.to_ne_bytes());
        it[32..40].copy_from_slice(&i64::from(i32::MAX).to_ne_bytes());
        it[76..80].copy_from_slice(&(1i32 << 16).to_ne_bytes());
        it[80..88].copy_from_slice(&1_000i64.to_ne_bytes());
        it[88..96].copy_from_slice(&420i64.to_ne_bytes());
        it
    }

    #[test]
    fn generators_are_found_by_their_shape_and_pid() {
        let mut memory = vec![0u8; 4096];
        memory[128..128 + SHAPE].copy_from_slice(&generator(7));
        memory[1024..1024 + SHAPE].copy_from_slice(&generator(8));
        memory[4096 - SHAPE..].copy_from_slice(&generator(7));
        assert_eq!(generators(&memory, 7, 2_000).collect::<Vec<_>>(), [128, 4096 - SHAPE]);
    }

    #[test]
    fn one_that_never_reseeded_or_did_so_in_the_future_is_none() {
        assert_eq!(generators(&generator(7), 7, 2_000).count(), 1);
        assert_eq!(generators(&generator(7), 7, 1_000 - 86_401).count(), 0);
        assert_eq!(generators(&[0; SHAPE - 1], 0, 2_000).count(), 0);
    }

    #[test]
    fn only_a_programs_own_memory_is_looked_at() {
        let found = stretches(include_bytes!("../tests/proc/smaps").as_slice()).unwrap();
        assert_eq!(
            found,
            [
                Stretch { from: 0x0062_c000, to: 0x0064_d000, wiped_on_fork: false },
                Stretch { from: 0x7f3a_1c00_0000, to: 0x7f3a_1c00_1000, wiped_on_fork: true },
            ]
        );
    }

    #[test]
    fn a_process_in_a_container_knows_itself_by_its_last_pid() {
        assert_eq!(pid_inside("Name:\tnode\nNSpid:\t412\t1\n", 412), 1);
        assert_eq!(pid_inside("Name:\tnode\n", 412), 412);
    }
}
