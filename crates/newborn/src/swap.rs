// SPDX-License-Identifier: Apache-2.0
//! Replaces secrets with fakes, in every file and every process of this machine.
//!
//! The secrets themselves are never sent here. Each comes as a mask and as the secret XORed with that mask, so that the
//! program that searches is not one more place where they can be found.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::memory::{Process, about, walk};
use crate::sockets::processes;

/// The least length of a secret. A shorter one would also be found where it is not meant.
pub const SHORTEST: usize = 8;
const PIECE: usize = 1 << 20;
/// How many passes are made before we report that secrets keep turning up.
const PASSES: u32 = 10;
/// Filesystems that hold files of the machine: ext4, tmpfs, overlay, xfs, btrfs. The others are views of the kernel.
const FILES: [i64; 5] = [0xef53, 0x0102_1994, 0x794c_7630, 0x5846_5342, 0x9123_683e];

/// A secret that cannot be read here, and what to put in its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub mask: Vec<u8>,
    pub masked: Vec<u8>,
    pub fake: Vec<u8>,
}

/// How many places were changed, and in how many passes. The last pass found nothing, unless `left` is more than 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swapped {
    pub in_files: u32,
    pub in_memory: u32,
    pub passes: u32,
    pub left: u32,
}

impl Pair {
    /// `None` if the lengths differ, so that nothing can be replaced in place, if the secret is too short, or if the
    /// fake is the secret.
    pub fn new(mask: Vec<u8>, masked: Vec<u8>, fake: Vec<u8>) -> Option<Self> {
        let same = mask.len() == masked.len() && masked.len() == fake.len();
        let it = Self { mask, masked, fake };
        (same && it.len() >= SHORTEST && !it.is_at(&it.fake)).then_some(it)
    }

    /// Hides a secret under a mask of random bytes.
    pub fn hide(secret: &[u8], fake: &[u8]) -> io::Result<Option<Self>> {
        let mut mask = vec![0; secret.len()];
        File::open("/dev/urandom")?.read_exact(&mut mask)?;
        let masked = secret.iter().zip(&mask).map(|(byte, mask)| byte ^ mask).collect();
        Ok(Self::new(mask, masked, fake.to_vec()))
    }

    fn len(&self) -> usize {
        self.fake.len()
    }
    fn is_at(&self, bytes: &[u8]) -> bool {
        bytes.len() >= self.len()
            && bytes.iter().zip(&self.mask).zip(&self.masked).all(|((byte, mask), masked)| byte ^ mask == *masked)
    }

    /// Puts the fake over every secret in `bytes`, and reports where.
    fn replace(&self, bytes: &mut [u8], mut at: impl FnMut(usize)) {
        let first = self.mask[0] ^ self.masked[0];
        let mut from = 0;
        while let Some(next) = memchr::memchr(first, &bytes[from..]) {
            from += next;
            if self.is_at(&bytes[from..]) {
                bytes[from..from + self.len()].copy_from_slice(&self.fake);
                at(from);
            }
            from += 1;
        }
    }
}

/// What to search for, and the buffer for the piece being searched, of a file or of the memory of a process.
struct Search<'a> {
    pairs: &'a [Pair],
    piece: Vec<u8>,
}

impl Search<'_> {
    /// Replaces in a range. Returns how many places it replaced and how many cannot be written. Where nothing can be
    /// read, `past` says where to continue.
    fn through(
        &mut self,
        bytes: &File,
        range: (u64, u64),
        past: impl Fn(u64, &io::Error) -> io::Result<u64>,
    ) -> io::Result<(u32, u32)> {
        let overlap = self.pairs.iter().map(Pair::len).max().unwrap_or(1) - 1;
        let (mut done, mut left) = (0, 0);
        let read = |piece: &mut [u8], at| bytes.read_at(piece, at);
        walk(range, (&mut self.piece, overlap), &|| true, read, past, |at, part| {
            for pair in self.pairs {
                pair.replace(part, |place| match bytes.write_all_at(&pair.fake, at + place as u64) {
                    Ok(()) => done += 1,
                    Err(_) => left += 1,
                });
            }
        })?;
        Ok((done, left))
    }

    /// Replaces in a file.
    fn file(&mut self, file: &File) -> io::Result<(u32, u32)> {
        // If the file has become shorter meanwhile, it ends there.
        let past = |_, error: &io::Error| match error.kind() {
            io::ErrorKind::UnexpectedEof => Ok(u64::MAX),
            _ => Err(about("a file", error)),
        };
        self.through(file, (0, file.metadata()?.len()), past)
    }

    /// Replaces in all memory of a process that can be read.
    fn memory(&mut self, process: &Process) -> io::Result<(u32, u32)> {
        let maps = fs::read_to_string(process.of.join("maps"))?;
        let memory = OpenOptions::new().read(true).write(true).open(process.of.join("mem"))?;
        let mut all = (0, 0);
        for range in readable(&maps) {
            let (done, left) = self.through(&memory, range, |at, error| process.past(at, error))?;
            all = (all.0 + done, all.1 + left);
        }
        Ok(all)
    }
}

impl Drop for Search<'_> {
    /// The buffer may still hold the beginning of a secret.
    fn drop(&mut self) {
        self.piece.fill(0);
        std::hint::black_box(&self.piece);
    }
}

fn holds_files(path: &Path) -> bool {
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return false };
    // SAFETY: statfs writes only to the struct, which is our own and may be all zeros.
    let kind = unsafe {
        let mut it: libc::statfs = std::mem::zeroed();
        if libc::statfs(path.as_ptr(), &mut it) != 0 {
            return false;
        }
        it.f_type as i64
    };
    FILES.contains(&kind)
}

/// Every file below `root`, also on other mounted filesystems if they are in `FILES`. Links are not followed: their
/// targets are reached by their own names.
fn files(root: &Path, mut with: impl FnMut(&Path)) {
    let mut open = vec![root.to_path_buf()];
    while let Some(directory) = open.pop() {
        if !holds_files(&directory) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&directory) else { continue };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => open.push(entry.path()),
                Ok(kind) if kind.is_file() => with(&entry.path()),
                _ => {}
            }
        }
    }
}

/// The mappings of a process that can be read, from the text of its `/proc/PID/maps`.
fn readable(maps: &str) -> impl Iterator<Item = (u64, u64)> + '_ {
    maps.lines().filter_map(|line| {
        let mut words = line.split_ascii_whitespace();
        let (from, to) = words.next()?.split_once('-')?;
        let rights = words.next()?;
        // Pages of the kernel that every process has, such as [vvar] and [vdso].
        let kernels = words.nth(3).is_some_and(|name| name.starts_with("[v"));
        let range = (u64::from_str_radix(from, 16).ok()?, u64::from_str_radix(to, 16).ok()?);
        (rights.starts_with('r') && !kernels).then_some(range)
    })
}

/// The root directories of the processes, each once, and the files that are open but have no name any more.
fn roots_and_nameless(proc: &Path, pids: &[i32]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut seen, mut roots, mut nameless) = (Vec::new(), Vec::new(), Vec::new());
    for pid in pids {
        let of = proc.join(pid.to_string());
        let root = of.join("root");
        if let Ok(it) = fs::metadata(&root)
            && !seen.contains(&(it.dev(), it.ino()))
        {
            seen.push((it.dev(), it.ino()));
            roots.push(root);
        }
        for open in fs::read_dir(of.join("fd")).into_iter().flatten().flatten() {
            if fs::metadata(open.path()).is_ok_and(|it| it.is_file() && it.nlink() == 0) {
                nameless.push(open.path());
            }
        }
    }
    (roots, nameless)
}

/// Replaces in all files first and then in all memory, and starts again until nothing is found: a running program may
/// have copied a secret meanwhile.
pub fn swap(proc: &Path, pairs: &[Pair]) -> io::Result<Swapped> {
    let mut all = Swapped::default();
    let mut search = Search { pairs, piece: vec![0; PIECE] };
    while all.passes < PASSES {
        all.passes += 1;
        all.left = 0;
        let mut found = 0;
        // Our own process too: it was started with the machine's environment.
        let pids: Vec<i32> = processes(proc)?.into_iter().collect();
        let (roots, nameless) = roots_and_nameless(proc, &pids);
        let mut in_file = |path: &Path| {
            // O_NONBLOCK, because the file may have been replaced by a pipe, which would make us wait.
            let how = |write| OpenOptions::new().read(true).write(write).custom_flags(libc::O_NONBLOCK).open(path);
            // A program that runs cannot be opened for writing. It holds a secret only if its image did.
            let Ok(file) = how(true).or_else(|_| how(false)) else { return };
            let (done, left) = search.file(&file).unwrap_or((0, 1));
            (all.in_files, all.left, found) = (all.in_files + done, all.left + left, found + done + left);
        };
        roots.iter().for_each(|root| files(root, &mut in_file));
        nameless.iter().for_each(|path| in_file(path));
        for pid in pids {
            // A process that cannot be searched may hold a secret.
            let searched = Process::attempt(proc, pid, |process| search.memory(process));
            let (done, left) = searched.map_or((0, 1), Option::unwrap_or_default);
            (all.in_memory, all.left, found) = (all.in_memory + done, all.left + left, found + done + left);
        }
        if found == 0 {
            return Ok(all);
        }
    }
    // The last pass still found some. Those are replaced, but there may be more.
    all.left = all.left.max(1);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASK: &[u8] = &[0x5a; 16];
    const FAKE: &[u8] = b"FAKE-FAKE-FAKE-1";

    /// The secret of these tests, computed where it is needed: as a literal it would be found in this program too.
    fn secret() -> Vec<u8> {
        (0..16).map(|at| b'a' + at).collect()
    }
    fn pair() -> Pair {
        let masked = secret().iter().zip(MASK).map(|(byte, mask)| byte ^ mask).collect();
        Pair::new(MASK.to_vec(), masked, FAKE.to_vec()).unwrap()
    }

    #[test]
    fn a_pair_is_of_one_length_and_not_too_short() {
        assert_eq!(Pair::new(vec![0; 9], vec![1; 9], vec![2; 8]), None);
        assert_eq!(Pair::new(vec![0; 7], vec![1; 7], vec![2; 7]), None);
        assert_eq!(Pair::new(vec![0; 8], vec![1; 8], vec![1; 8]), None, "the fake is the secret");
        assert!(Pair::new(vec![0; 8], vec![1; 8], vec![2; 8]).is_some());
    }

    #[test]
    fn every_secret_in_a_file_is_replaced_also_across_pieces() {
        let path = std::env::temp_dir().join(format!("swap-{}", std::process::id()));
        let mut bytes = vec![b'a'; 3 * PIECE];
        let places = [0, 100, 116, PIECE - 7, 2 * PIECE - 40, 3 * PIECE - 16];
        places.iter().for_each(|&at| bytes[at..at + 16].copy_from_slice(&secret()));
        fs::write(&path, &bytes).unwrap();
        let file = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let pairs = [pair()];
        let mut search = Search { pairs: &pairs, piece: vec![0; PIECE] };
        assert_eq!(search.file(&file).unwrap(), (places.len() as u32, 0));
        assert_eq!(search.file(&file).unwrap(), (0, 0));
        places.iter().for_each(|&at| bytes[at..at + 16].copy_from_slice(FAKE));
        assert!(fs::read(&path).unwrap() == bytes, "nothing else has changed");
        let only_read = File::open(&path).unwrap();
        let other = [Pair::new(vec![0; 16], FAKE.to_vec(), secret()).unwrap()];
        let mut search = Search { pairs: &other, piece: vec![0; PIECE] };
        assert_eq!(search.file(&only_read).unwrap(), (0, places.len() as u32));
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn what_can_be_read_is_searched_and_the_kernels_pages_are_not() {
        let maps = "00400000-00401000 r--p 00000000 fe:00 12 /bin/x\n00500000-00501000 ---p 00000000 00:00 0\n\
                    7ffd000-7ffe000 rw-p 00000000 00:00 0 [stack]\n7fff000-8000000 r--p 00000000 00:00 0 [vvar]\n";
        assert_eq!(readable(maps).collect::<Vec<_>>(), [(0x40_0000, 0x40_1000), (0x7ff_d000, 0x7ff_e000)]);
    }

    #[test]
    fn a_process_that_cannot_be_searched_may_hold_a_secret() {
        let proc = std::env::temp_dir().join(format!("swap-proc-{}", std::process::id()));
        fs::create_dir_all(proc.join("7/mem")).unwrap();
        fs::write(proc.join("7/maps"), "00001000-00002000 rw-p 00000000 00:00 0\n").unwrap();
        fs::write(proc.join("7/status"), "Name:\tserver\nVmSize:\t4 kB\n").unwrap();
        assert!(swap(&proc, &[pair()]).unwrap().left > 0);
        fs::write(proc.join("7/status"), "Name:\tserver\nState:\tZ (zombie)\n").unwrap();
        assert_eq!(swap(&proc, &[pair()]).unwrap(), Swapped { passes: 1, ..Default::default() });
        fs::remove_dir_all(&proc).unwrap();
    }

    #[test]
    fn a_program_that_runs_is_given_the_fake() {
        let shell = |script: &str| {
            let mut it = std::process::Command::new("sh");
            it.args(["-c", script]).env("SECRET", String::from_utf8(secret()).unwrap());
            it.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap()
        };
        let child = shell("read x; echo $SECRET");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let process = Process::look(Path::new("/proc"), child.id() as i32).unwrap().unwrap();
        let pairs = [pair()];
        let mut search = Search { pairs: &pairs, piece: vec![0; PIECE] };
        assert!(search.memory(&process).unwrap().0 > 0);
        let said = child.wait_with_output().unwrap().stdout;
        assert_eq!(said.trim_ascii_end(), FAKE);
    }
}
