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

/// Where one process keeps what has to be made fresh.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pid: i32,
    /// The pid it knows itself by.
    inside: i32,
    wiped_on_fork: Vec<(u64, u64)>,
    generators: Vec<u64>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

fn stretches_of(proc: &Path, pid: i32) -> io::Result<Vec<Stretch>> {
    stretches(BufReader::new(File::open(proc.join(pid.to_string()).join("smaps"))?))
}

/// Reads all of a process's own memory, as long as it is `wanted`. With gigabytes that takes seconds, and far more right
/// after a capture, when the first look at each page is slow.
fn search(proc: &Path, pid: i32, piece: &mut [u8], wanted: &impl Fn() -> bool) -> io::Result<Places> {
    let of = proc.join(pid.to_string());
    let inside = pid_inside(&std::fs::read_to_string(of.join("status"))?, pid);
    let mut places = Places { pid, inside, ..Default::default() };
    let stretches = stretches_of(proc, pid)?;
    if stretches.is_empty() {
        return Ok(places); // a kernel thread
    }
    let memory = File::open(of.join("mem"))?;
    for stretch in stretches {
        if stretch.wiped_on_fork {
            places.wiped_on_fork.push((stretch.from, stretch.to));
            continue;
        }
        let mut at = stretch.from;
        while at < stretch.to && wanted() {
            let length = piece.len().min((stretch.to - at) as usize);
            let part = &mut piece[..length];
            let Ok(got) = memory.read_at(part, at) else { break };
            places.generators.extend(generators(&part[..got], inside, now()).map(|place| at + place as u64));
            if got < length || at + length as u64 == stretch.to {
                break;
            }
            // Overlap, so that one lying across two pieces is seen whole, in one of them.
            at += (length - SHAPE + 8) as u64;
        }
    }
    Ok(places)
}

/// Every process but this one, and where it keeps its generators. Changes nothing. What it answers once it is no longer
/// `wanted` is not whole.
pub fn find(proc: &Path, wanted: impl Fn() -> bool) -> io::Result<Vec<Places>> {
    let mut piece = vec![0; PIECE];
    let others = processes(proc)?.into_iter().filter(|pid| pid.unsigned_abs() != std::process::id());
    // One that has ended meanwhile needs nothing.
    Ok(others
        .map(|pid| search(proc, pid, &mut piece, &wanted).unwrap_or(Places { pid, ..Default::default() }))
        .collect())
}

/// Writes at the places found, as far as they still are what they were: the program may have gone on since.
fn renew(proc: &Path, places: &Places, done: &mut Freshened) -> io::Result<()> {
    if places.wiped_on_fork.is_empty() && places.generators.is_empty() {
        return Ok(());
    }
    let memory = OpenOptions::new().read(true).write(true).open(proc.join(places.pid.to_string()).join("mem"))?;
    for &at in &places.generators {
        let mut shape = [0; SHAPE];
        if memory.read_exact_at(&mut shape, at).is_ok()
            && is_generator(&shape, places.inside, now())
            && memory.write_all_at(&0i32.to_ne_bytes(), at).is_ok()
        {
            done.generators += 1;
        }
    }
    if places.wiped_on_fork.is_empty() {
        return Ok(());
    }
    // Wiping what has become something else by now would be the end of the program.
    let still: Vec<_> = stretches_of(proc, places.pid)?.into_iter().filter(|it| it.wiped_on_fork).collect();
    for &(from, to) in
        places.wiped_on_fork.iter().filter(|&&(from, to)| still.iter().any(|it| (it.from, it.to) == (from, to)))
    {
        let zeros = vec![0; PIECE.min((to - from) as usize)];
        for at in (from..to).step_by(zeros.len()) {
            let length = zeros.len().min((to - at) as usize);
            if memory.write_all_at(&zeros[..length], at).is_ok() {
                done.wiped += 1;
            }
        }
    }
    Ok(())
}

/// Makes what was found fresh.
pub fn freshen(proc: &Path, found: &[Places]) -> Freshened {
    let mut done = Freshened { processes: found.len() as u32, ..Default::default() };
    for places in found {
        // One that has ended meanwhile needs nothing.
        let _ = renew(proc, places, &mut done);
    }
    done
}

/// Goes through every process but this one.
pub fn fresh(proc: &Path) -> io::Result<Freshened> {
    Ok(freshen(proc, &find(proc, || true)?))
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

    /// This test's own process, as another would see it.
    #[test]
    fn what_was_found_is_written_only_while_it_is_still_there() {
        let (me, proc) = (std::process::id() as i32, Path::new("/proc"));
        let mut memory = [0u64; 2 * SHAPE / 8];
        let at = memory.as_ptr() as u64;
        let bytes: Vec<u64> =
            generator(me).chunks(8).map(|word| u64::from_ne_bytes(word.try_into().unwrap())).collect();
        memory[..bytes.len()].copy_from_slice(&bytes);
        let found = search(proc, me, &mut vec![0; PIECE], &|| true).unwrap();
        assert!(found.generators.contains(&at));
        let only = Places { generators: vec![at, at + SHAPE as u64], wiped_on_fork: vec![(at, at + 8)], ..found };
        assert_eq!(freshen(proc, std::slice::from_ref(&only)), Freshened { processes: 1, wiped: 0, generators: 1 });
        // SAFETY: our own vector, changed behind the compiler's back.
        assert_eq!(unsafe { memory.as_ptr().read_volatile() } as u32, 0, "it no longer remembers its pid");
        assert_eq!(freshen(proc, &[only]).generators, 0, "and is none until it has drawn again");
    }

    #[test]
    fn a_process_in_a_container_knows_itself_by_its_last_pid() {
        assert_eq!(pid_inside("Name:\tnode\nNSpid:\t412\t1\n", 412), 1);
        assert_eq!(pid_inside("Name:\tnode\n", 412), 412);
    }
}
