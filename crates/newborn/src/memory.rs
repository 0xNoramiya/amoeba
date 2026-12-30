// SPDX-License-Identifier: Apache-2.0
//! The memory of other processes, from `/proc`: where it is, and what to do when a part cannot be read or written.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

/// How often we try before we give up, when a program changes while we work on it.
const TRIES: u32 = 3;
/// The flags of a page, from Documentation/admin-guide/mm/pagemap.rst.
const PRESENT: u64 = 1 << 63;
const SWAPPED: u64 = 1 << 62;
const GUARD: u64 = 1 << 58;

/// A mapping worth searching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub from: u64,
    pub to: u64,
    pub wiped_on_fork: bool,
}

/// The private, writable, anonymous mappings in the text of a `/proc/PID/smaps`, without those that the kernel may drop
/// at any time (`MAP_DROPPABLE`). The kernel says that a fork would wipe these too. They exist for `getrandom` without
/// a system call, and code that keeps numbers there checks each time whether the kernel has a new seed since. In a
/// daughter it has.
fn stretches(smaps: impl BufRead) -> io::Result<Vec<Stretch>> {
    let mut found = Vec::new();
    let mut at = None;
    for line in smaps.lines() {
        let line = line?;
        if let Some(flags) = line.strip_prefix("VmFlags:") {
            if let Some((from, to)) = at.take() {
                let has = |wanted| flags.split_ascii_whitespace().any(|flag| flag == wanted);
                if !has("dp") {
                    found.push(Stretch { from, to, wiped_on_fork: has("wf") });
                }
            }
        } else if let Some(range) = header(&line) {
            at = range;
        }
    }
    Ok(found)
}

/// The first line of a mapping: its range if it is the program's own memory, `Some(None)` if it is another mapping, and
/// `None` if the line is not the first line of a mapping.
fn header(line: &str) -> Option<Option<(u64, u64)>> {
    let mut words = line.split_ascii_whitespace();
    let (from, to) = words.next()?.split_once('-')?;
    let (from, to) = (u64::from_str_radix(from, 16).ok()?, u64::from_str_radix(to, 16).ok()?);
    let rights = words.next()?;
    let inode = words.nth(2)?;
    Some((rights.starts_with("rw") && rights.ends_with('p') && inode == "0").then_some((from, to)))
}

/// The name of the process in a `/proc/PID/status`.
fn name(status: &str) -> &str {
    status.lines().find_map(|line| line.strip_prefix("Name:")).unwrap_or("?").trim()
}

/// Whether the process has memory of its own. A kernel thread has none, and neither has a process that has ended.
fn has_memory(status: &str) -> bool {
    status.lines().any(|line| line.starts_with("VmSize:"))
}

/// A process with memory of its own.
pub struct Process {
    pub pid: i32,
    /// Its directory in `/proc`. If its first thread has ended, that of a thread that still runs.
    pub of: PathBuf,
    pub status: String,
}

impl Process {
    /// `None` if the process has ended or is a kernel thread.
    pub fn look(proc: &Path, pid: i32) -> io::Result<Option<Self>> {
        let first = proc.join(pid.to_string());
        let status = |of: &Path| match fs::read_to_string(of.join("status")) {
            Ok(status) => Ok(Some(status).filter(|status| has_memory(status))),
            Err(error) if is_gone(&error) => Ok(None),
            Err(error) => Err(about("its status", &error)),
        };
        if let Some(status) = status(&first)? {
            return Ok(Some(Self { pid, of: first, status }));
        }
        for thread in fs::read_dir(first.join("task")).into_iter().flatten().flatten() {
            if let Some(status) = status(&thread.path())? {
                return Ok(Some(Self { pid, of: thread.path(), status }));
            }
        }
        Ok(None)
    }

    /// Does `what` with a process that may continue, start another program or end meanwhile. `None` as for `look`.
    pub fn attempt<T>(
        proc: &Path,
        pid: i32,
        mut what: impl FnMut(&Self) -> io::Result<T>,
    ) -> Result<Option<T>, String> {
        let mut tries = 0;
        loop {
            tries += 1;
            let it = match Self::look(proc, pid) {
                Ok(Some(it)) => it,
                Ok(None) => return Ok(None),
                Err(error) => return Err(format!("process {pid}: {error}")),
            };
            match what(&it) {
                Ok(done) => return Ok(Some(done)),
                Err(error) if tries == TRIES => return Err(format!("{} ({pid}): {error}", name(&it.status))),
                Err(_) => {}
            }
        }
    }

    pub fn stretches(&self) -> io::Result<Vec<Stretch>> {
        stretches(BufReader::new(File::open(self.of.join("smaps"))?)).map_err(|error| about("its smaps", &error))
    }

    /// Where to continue when the page at `at` cannot be read or written, provided that nothing is lost: nothing was
    /// ever there, or the program has forbidden the page to itself, or has given the memory back since we looked.
    pub fn past(&self, at: u64, error: &io::Error) -> io::Result<u64> {
        // SAFETY: only asks for a number.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
        let mut said = [0; 4096];
        let got = File::open(self.of.join("pagemap"))?.read_at(&mut said, at / page * 8)?;
        let pages = said[..got].as_chunks().0.iter().map(|it| u64::from_ne_bytes(*it));
        let empty = pages.take_while(|it| it & (PRESENT | SWAPPED) == 0 || it & GUARD != 0).count() as u64;
        if empty > 0 {
            return Ok((at / page + empty) * page);
        }
        match self.stretches()?.iter().filter(|it| it.to > at).map(|it| it.from.max(at)).min() {
            Some(next) if next == at => Err(about(&format!("its memory at {at:x}"), error)),
            next => Ok(next.unwrap_or(u64::MAX)),
        }
    }
}

/// Whether the error means that the process has ended.
fn is_gone(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH)
}

pub fn about(what: &str, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{what}: {error}"))
}

/// Reads a range piece by piece, as long as it is `wanted`. Where nothing can be read, `past` says where to continue.
/// What lies across two pieces and is at most one byte longer than `overlap` is seen whole in one of them.
pub fn walk(
    (from, to): (u64, u64),
    (piece, overlap): (&mut [u8], usize),
    wanted: &impl Fn() -> bool,
    read: impl Fn(&mut [u8], u64) -> io::Result<usize>,
    past: impl Fn(u64, &io::Error) -> io::Result<u64>,
    mut each: impl FnMut(u64, &mut [u8]),
) -> io::Result<()> {
    let mut at = from;
    while at < to && wanted() {
        let length = piece.len().min((to - at) as usize);
        let got = match read(&mut piece[..length], at) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            other => other,
        };
        match got {
            Ok(got) => {
                each(at, &mut piece[..got]);
                let end = at + got as u64 == to || got <= overlap;
                at += (if end { got } else { got - overlap }) as u64;
            }
            Err(error) => at = past(at, &error)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_page_nobody_may_touch_is_no_loss() {
        // SAFETY: the memory is our own, and is given back at the end.
        unsafe {
            let (rights, how) = (libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS);
            let pages = libc::mmap(std::ptr::null_mut(), 3 * 4096, rights, how, -1, 0).cast::<u8>();
            pages.write_bytes(1, 3 * 4096);
            // MADV_GUARD_INSTALL, since Linux 6.13. `pagemap` shows it since 6.15.
            if libc::madvise(pages.cast(), 4096, 102) != 0 {
                return println!("this kernel has no such pages");
            }
            let me = Process::look(Path::new("/proc"), std::process::id() as i32).unwrap().unwrap();
            let error = io::Error::from_raw_os_error(libc::EIO);
            assert_eq!(me.past(pages as u64, &error).unwrap(), pages as u64 + 4096);
            assert!(me.past(pages as u64 + 4096, &error).is_err(), "the one behind it is there");
            libc::munmap(pages.cast(), 3 * 4096);
        }
    }
}
