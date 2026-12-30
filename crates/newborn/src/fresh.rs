// SPDX-License-Identifier: Apache-2.0
//! Makes every process draw randomness of its own again.
//!
//! Both halves hold the same random number generators in memory. virtax reseeds the kernel's, but not those of the
//! programs. Two kinds can be corrected from outside, in any program and without its help:
//!
//! - **OpenSSL 3** reseeds a generator when the pid stored in it is not the pid of the process. This is its guard
//!   against `fork(2)`. A copied machine keeps every pid, so the guard never fires. We find the generators (`PROV_DRBG`
//!   in `providers/implementations/rands/drbg_local.h`) by the shape of the fields around that pid, and change the pid.
//! - **BoringSSL and others** ask the kernel to wipe a page on fork. We find such pages by their flag and wipe them.
//!
//! A live process whose memory cannot be read or written is reported by name: both machines may draw the same from it.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::memory::{Process, about, walk};
use crate::sockets::processes;

/// What was found and changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Freshened {
    pub processes: u32,
    pub wiped: u32,
    pub generators: u32,
    /// The processes that may still draw the same as their copies in the other machine, each with the reason.
    pub stale: Vec<String>,
}

/// The length of the fields of a `PROV_DRBG` from `fork_id` to `reseed_time_interval`, both included.
const SHAPE: usize = 96;
const PIECE: usize = 1 << 20;
/// A generator that is cut off at the end of a piece is whole in the next one. They are aligned to eight bytes.
const OVERLAP: usize = SHAPE - 8;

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

/// The offsets of the generators of `pid` in `piece`. They are aligned to eight bytes.
fn generators(piece: &[u8], pid: i32, now: i64) -> impl Iterator<Item = usize> + '_ {
    let wanted = pid.to_ne_bytes();
    (0..(piece.len() + 1).saturating_sub(SHAPE))
        .step_by(8)
        .filter(move |&at| piece[at..at + 4] == wanted && is_generator(&piece[at..at + SHAPE], pid, now))
}

/// The pid of a process in its own pid namespace, which is the one that a library in it knows.
fn pid_inside(status: &str, pid: i32) -> i32 {
    status
        .lines()
        .find_map(|line| line.strip_prefix("NStgid:")?.split_ascii_whitespace().last()?.parse().ok())
        .unwrap_or(pid)
}

/// Where one process keeps state that has to be renewed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pid: i32,
    /// The pid by which the process knows itself.
    inside: i32,
    /// Whether it has memory marked to be wiped on fork.
    marked: bool,
    generators: Vec<u64>,
}

/// The result of a search.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub places: Vec<Places>,
    /// The live processes that could not be searched, each with the reason.
    pub unsearched: Vec<String>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

/// Reads all private memory of a process. With gigabytes that takes seconds, and far longer right after a capture, when
/// the first read of each page is slow.
fn search(process: &Process, piece: &mut [u8], wanted: &impl Fn() -> bool) -> io::Result<Places> {
    let inside = pid_inside(&process.status, process.pid);
    let mut places = Places { pid: process.pid, inside, ..Default::default() };
    let memory = File::open(process.of.join("mem")).map_err(|error| about("its memory", &error))?;
    for stretch in process.stretches()? {
        if stretch.wiped_on_fork {
            places.marked = true;
            continue;
        }
        walk(
            (stretch.from, stretch.to),
            (piece, OVERLAP),
            wanted,
            |piece, at| memory.read_at(piece, at),
            |at, error| process.past(at, error),
            |at, piece| places.generators.extend(generators(piece, inside, now()).map(|place| at + place as u64)),
        )?;
    }
    Ok(places)
}

/// Searches every process except this one for its generators, and changes nothing. If `wanted` turns false meanwhile,
/// the result is incomplete.
pub fn find(proc: &Path, wanted: impl Fn() -> bool) -> io::Result<Found> {
    let (mut piece, mut found) = (vec![0; PIECE], Found::default());
    for pid in processes(proc)?.into_iter().filter(|pid| pid.unsigned_abs() != std::process::id()) {
        match Process::attempt(proc, pid, |process| search(process, &mut piece, &wanted)) {
            Ok(places) => found.places.push(places.unwrap_or(Places { pid, ..Default::default() })),
            Err(why) => found.unsearched.push(why),
        }
    }
    Ok(found)
}

/// Writes at the places found, if they still are what they were: the program may have run since the search.
fn renew(process: &Process, places: &Places, done: &mut Freshened) -> io::Result<()> {
    let memory = OpenOptions::new().read(true).write(true).open(process.of.join("mem"));
    let memory = memory.map_err(|error| about("its memory", &error))?;
    for &at in &places.generators {
        let mut shape = [0; SHAPE];
        // If the memory is gone, the generator is gone too.
        match memory.read_exact_at(&mut shape, at) {
            Ok(()) if !is_generator(&shape, places.inside, now()) => {}
            Ok(()) => {
                memory
                    .write_all_at(&0i32.to_ne_bytes(), at)
                    .map_err(|error| about(&format!("its generator at {at:x}"), &error))?;
                done.generators += 1;
            }
            Err(error) => drop(process.past(at, &error)?),
        }
    }
    if !places.marked {
        return Ok(());
    }
    // By the marks as they are now: wiping memory that is used for something else by now would crash the program.
    let zeros = vec![0; PIECE];
    for stretch in process.stretches()?.into_iter().filter(|it| it.wiped_on_fork) {
        let mut at = stretch.from;
        while at < stretch.to {
            let length = zeros.len().min((stretch.to - at) as usize);
            let wrote = match memory.write_at(&zeros[..length], at) {
                Ok(0) => Err(io::ErrorKind::WriteZero.into()),
                other => other,
            };
            match wrote {
                Ok(wrote) => {
                    done.wiped += 1;
                    at += wrote as u64;
                }
                Err(error) => at = process.past(at, &error)?,
            }
        }
    }
    Ok(())
}

/// Renews the generators and the marked memory that were found.
pub fn freshen(proc: &Path, found: &Found) -> Freshened {
    let mut done = Freshened {
        processes: (found.places.len() + found.unsearched.len()) as u32,
        stale: found.unsearched.clone(),
        ..Default::default()
    };
    for places in found.places.iter().filter(|it| it.marked || !it.generators.is_empty()) {
        if let Err(why) = Process::attempt(proc, places.pid, |process| renew(process, places, &mut done)) {
            done.stale.push(why);
        }
    }
    done
}

/// Searches every process except this one, and renews what it finds.
pub fn fresh(proc: &Path) -> io::Result<Freshened> {
    Ok(freshen(proc, &find(proc, || true)?))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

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

    /// This test's own process, as another process would see it.
    #[test]
    fn what_was_found_is_written_only_while_it_is_still_there() {
        let (me, proc) = (std::process::id() as i32, Path::new("/proc"));
        let mut memory = [0u64; 2 * SHAPE / 8];
        let at = memory.as_ptr() as u64;
        let bytes: Vec<u64> =
            generator(me).chunks(8).map(|word| u64::from_ne_bytes(word.try_into().unwrap())).collect();
        memory[..bytes.len()].copy_from_slice(&bytes);
        let process = Process::look(proc, me).unwrap().unwrap();
        let found = search(&process, &mut vec![0; PIECE], &|| true).unwrap();
        assert!(found.generators.contains(&at));
        // At the second place there is no generator, and at the third no memory.
        let only = Places { generators: vec![at, at + SHAPE as u64, 4096], ..found };
        let only = Found { places: vec![only], ..Default::default() };
        assert_eq!(freshen(proc, &only), Freshened { processes: 1, generators: 1, ..Default::default() });
        // SAFETY: the array is our own. It was changed through `/proc`, which the compiler does not know.
        assert_eq!(unsafe { memory.as_ptr().read_volatile() } as u32, 0, "it no longer remembers its pid");
        assert_eq!(freshen(proc, &only).generators, 0, "and is none until it has drawn again");
    }

    /// Reads from `memory`. The pages of 128 bytes listed in `holes` cannot be read.
    fn walked(memory: &[u8], holes: &[usize], may_pass: bool) -> io::Result<Vec<u64>> {
        let mut found = Vec::new();
        let read = |piece: &mut [u8], at: u64| {
            let at = at as usize;
            let end = holes.iter().map(|hole| hole * 128).filter(|hole| hole + 128 > at).min().unwrap_or(memory.len());
            if at >= end {
                return Err(io::Error::from_raw_os_error(libc::EIO));
            }
            let got = piece.len().min(end - at);
            piece[..got].copy_from_slice(&memory[at..at + got]);
            Ok(got)
        };
        let past = |at: u64, error: &io::Error| {
            if may_pass { Ok((at / 128 + 1) * 128) } else { Err(about("a hole", error)) }
        };
        walk((0, memory.len() as u64), (&mut [0; 512], OVERLAP), &|| true, read, past, |at, piece| {
            found.extend(generators(piece, 7, 2_000).map(|place| at + place as u64));
        })?;
        Ok(found)
    }

    #[test]
    fn a_page_that_cannot_be_read_hides_nothing_behind_it() {
        let mut memory = vec![0u8; 4096];
        // Across two pieces of 512 bytes, right before a hole, right behind one, and at the end.
        let places = [456, 1024 + 32, 1280, 4096 - SHAPE];
        places.iter().for_each(|&at| memory[at..at + SHAPE].copy_from_slice(&generator(7)));
        let places = places.map(|at| at as u64);
        assert_eq!(walked(&memory, &[], true).unwrap(), places);
        assert_eq!(walked(&memory, &[9, 20, 21], true).unwrap(), places);
        assert!(walked(&memory, &[9], false).is_err(), "and one that hides something is not passed over");
    }

    /// A directory like `/proc` with one process in it. Its memory is a file, or whatever else is at `mem`.
    struct Proc(PathBuf);
    impl Proc {
        fn new(name: &str) -> Self {
            let it = Self(std::env::temp_dir().join(format!("newborn-{name}-{}", std::process::id())));
            fs::create_dir_all(it.0.join("7")).unwrap();
            it.write("status", b"Name:\tserver\nState:\tS (sleeping)\nNStgid:\t7\nVmSize:\t   16 kB\n");
            it.write("smaps", b"00001000-00003000 rw-p 00000000 00:00 0 \nVmFlags: rd wr mr mw me ac sd \n");
            // Two pages that are present.
            it.write("pagemap", &[[0; 8], (1u64 << 63).to_ne_bytes(), (1u64 << 63).to_ne_bytes()].concat());
            it.write("mem", &[vec![0; 0x2000], generator(7).to_vec(), vec![0; 0x1000 - SHAPE]].concat());
            it
        }
        fn write(&self, name: &str, bytes: &[u8]) {
            fs::write(self.0.join("7").join(name), bytes).unwrap();
        }
        /// From here on the memory cannot be read or written.
        fn lock(&self) {
            fs::remove_file(self.0.join("7/mem")).unwrap();
            fs::create_dir(self.0.join("7/mem")).unwrap();
        }
    }
    impl Drop for Proc {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_live_process_that_cannot_be_searched_is_named() {
        let proc = Proc::new("searched");
        assert_eq!(fresh(&proc.0).unwrap(), Freshened { processes: 1, generators: 1, ..Default::default() });
        proc.lock();
        let done = fresh(&proc.0).unwrap();
        assert_eq!((done.processes, done.generators, done.stale.len()), (1, 0, 1));
        assert!(done.stale[0].starts_with("server (7): its memory"), "{:?}", done.stale);
        proc.write("status", b"Name:\tserver\nState:\tZ (zombie)\nNStgid:\t7\n");
        assert_eq!(fresh(&proc.0).unwrap().stale, [""; 0], "one that has ended draws nothing");
    }

    #[test]
    fn a_process_whose_first_thread_has_ended_is_searched_by_another() {
        let proc = Proc::new("threads");
        fs::create_dir_all(proc.0.join("7/task/8")).unwrap();
        for name in ["status", "smaps", "pagemap", "mem"] {
            fs::rename(proc.0.join("7").join(name), proc.0.join("7/task/8").join(name)).unwrap();
        }
        proc.write("status", b"Name:\tserver\nState:\tZ (zombie)\nNStgid:\t7\n");
        assert_eq!(fresh(&proc.0).unwrap().generators, 1);
    }

    #[test]
    fn a_generator_that_cannot_be_renewed_is_named() {
        let proc = Proc::new("renewed");
        let found = find(&proc.0, || true).unwrap();
        assert_eq!(found.places[0].generators, [0x2000]);
        proc.lock();
        assert_eq!(freshen(&proc.0, &found).stale.len(), 1);
        fs::remove_dir_all(proc.0.join("7")).unwrap();
        assert_eq!(freshen(&proc.0, &found).stale, [""; 0], "a process that is gone needs nothing");
    }

    #[test]
    fn marked_memory_is_wiped_by_its_marks_of_now() {
        let proc = Proc::new("marked");
        proc.write("mem", &[1; 0x4000]);
        proc.write("smaps", b"00001000-00002000 rw-p 00000000 00:00 0 \nVmFlags: rd wr wf \n");
        let found = find(&proc.0, || true).unwrap();
        // The mapping has grown since the search.
        proc.write("smaps", b"00001000-00003000 rw-p 00000000 00:00 0 \nVmFlags: rd wr wf \n");
        assert_eq!(freshen(&proc.0, &found), Freshened { processes: 1, wiped: 1, ..Default::default() });
        let memory = fs::read(proc.0.join("7/mem")).unwrap();
        assert_eq!(memory.iter().map(|it| usize::from(*it)).sum::<usize>(), 0x2000, "that and nothing else");
        proc.lock();
        assert_eq!(freshen(&proc.0, &found).stale.len(), 1);
    }

    #[test]
    fn a_process_in_a_container_knows_itself_by_its_last_pid() {
        assert_eq!(pid_inside("Name:\tnode\nNStgid:\t412\t1\n", 412), 1);
        assert_eq!(pid_inside("Name:\tnode\n", 412), 412);
    }
}
