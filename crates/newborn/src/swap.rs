// SPDX-License-Identifier: Apache-2.0
//! Puts fakes where secrets are, in every file and every process of this machine.
//!
//! The secrets themselves never come here: each is given as a mask and the secret with the mask over it, so that what
//! searches for them is not one more place where they can be found.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::sockets::processes;

/// A shorter one would be found where it is not meant.
pub const SHORTEST: usize = 8;
const PIECE: usize = 1 << 20;
/// How often everything is searched before we say that it does not come to an end.
const PASSES: u32 = 10;
/// Filesystems that hold files of the machine: ext4, tmpfs, overlay, xfs, btrfs. The others are views of the kernel.
const FILES: [i64; 5] = [0xef53, 0x0102_1994, 0x794c_7630, 0x5846_5342, 0x9123_683e];

/// A secret nobody can read here, and what to put in its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub mask: Vec<u8>,
    pub masked: Vec<u8>,
    pub fake: Vec<u8>,
}

/// How many places were changed, and in how many passes. The last one found nothing, unless `left` is more than 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swapped {
    pub in_files: u32,
    pub in_memory: u32,
    pub passes: u32,
    pub left: u32,
}

impl Pair {
    /// `None` for one that cannot be swapped in place, or would be found everywhere.
    pub fn new(mask: Vec<u8>, masked: Vec<u8>, fake: Vec<u8>) -> Option<Self> {
        let same = mask.len() == masked.len() && masked.len() == fake.len();
        let it = Self { mask, masked, fake };
        (same && it.len() >= SHORTEST && !it.is_at(&it.fake)).then_some(it)
    }

    /// Hides a secret behind a mask of random bytes.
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

    /// Puts the fake over every secret in `bytes`, and says where.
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

/// Something with bytes at places: a file, or the memory of a process.
struct Search<'a> {
    pairs: &'a [Pair],
    piece: Vec<u8>,
}

impl Search<'_> {
    /// Replaces between `from` and `to`. A place that cannot be written counts as left.
    fn through(&mut self, bytes: &File, from: u64, to: u64) -> (u32, u32) {
        let overlap = self.pairs.iter().map(Pair::len).max().unwrap_or(1) as u64 - 1;
        let (mut at, mut done, mut left) = (from, 0, 0);
        while at < to {
            let length = self.piece.len().min((to - at) as usize);
            let part = &mut self.piece[..length];
            let Ok(got) = bytes.read_at(part, at) else { break };
            for pair in self.pairs {
                pair.replace(&mut part[..got], |place| match bytes.write_all_at(&pair.fake, at + place as u64) {
                    Ok(()) => done += 1,
                    Err(_) => left += 1,
                });
            }
            if got == 0 || at + got as u64 >= to {
                break;
            }
            // Overlap, so that one lying across two pieces is seen whole. Short reads go on where they ended.
            at += (got as u64).saturating_sub(overlap).max(1);
        }
        (done, left)
    }
}

impl Drop for Search<'_> {
    /// What was read last may end with the beginning of a secret.
    fn drop(&mut self) {
        self.piece.fill(0);
        std::hint::black_box(&self.piece);
    }
}

fn holds_files(path: &Path) -> bool {
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return false };
    // SAFETY: statfs only writes into the struct, which is ours and may be all zeros.
    let kind = unsafe {
        let mut it: libc::statfs = std::mem::zeroed();
        if libc::statfs(path.as_ptr(), &mut it) != 0 {
            return false;
        }
        it.f_type as i64
    };
    FILES.contains(&kind)
}

/// Every file below `root`, those of other filesystems too. Links are not followed: what they lead to is reached by its
/// own name.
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

/// The mappings of a process that can be read, by the text of its `/proc/PID/maps`.
fn readable(maps: &str) -> impl Iterator<Item = (u64, u64)> + '_ {
    maps.lines().filter_map(|line| {
        let mut words = line.split_ascii_whitespace();
        let (from, to) = words.next()?.split_once('-')?;
        let rights = words.next()?;
        // The kernel's own pages in every process.
        let kernels = words.nth(3).is_some_and(|name| name.starts_with("[v"));
        let range = (u64::from_str_radix(from, 16).ok()?, u64::from_str_radix(to, 16).ok()?);
        (rights.starts_with('r') && !kernels).then_some(range)
    })
}

/// The roots all processes have, each once, and the files that are open but have no name any more.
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

/// Swaps in all files first and then in all memory, again and again until nothing is found: a program that runs may
/// have copied a secret behind our back.
pub fn swap(proc: &Path, pairs: &[Pair]) -> io::Result<Swapped> {
    let mut all = Swapped::default();
    let mut search = Search { pairs, piece: vec![0; PIECE] };
    while all.passes < PASSES {
        all.passes += 1;
        all.left = 0;
        let mut found = 0;
        // This one too: it was started with the machine's environment.
        let pids: Vec<i32> = processes(proc)?.into_iter().collect();
        let (roots, nameless) = roots_and_nameless(proc, &pids);
        let mut in_file = |path: &Path| {
            // Never one that would make us wait, as a pipe that took the file's place could.
            let how = |write| OpenOptions::new().read(true).write(write).custom_flags(libc::O_NONBLOCK).open(path);
            // One that cannot be written may be a program that runs: those hold a secret only as part of an image.
            let Ok(file) = how(true).or_else(|_| how(false)) else { return };
            let length = file.metadata().map_or(0, |it| it.len());
            let (done, left) = search.through(&file, 0, length);
            (all.in_files, all.left, found) = (all.in_files + done, all.left + left, found + done + left);
        };
        roots.iter().for_each(|root| files(root, &mut in_file));
        nameless.iter().for_each(|path| in_file(path));
        for pid in pids {
            // One that has ended meanwhile needs nothing.
            let of = proc.join(pid.to_string());
            let Ok(maps) = fs::read_to_string(of.join("maps")) else { continue };
            let Ok(memory) = OpenOptions::new().read(true).write(true).open(of.join("mem")) else { continue };
            for (from, to) in readable(&maps) {
                let (done, left) = search.through(&memory, from, to);
                (all.in_memory, all.left, found) = (all.in_memory + done, all.left + left, found + done + left);
            }
        }
        if found == 0 {
            return Ok(all);
        }
    }
    // The last pass still found some. What it put a fake over is gone, but there may be more.
    all.left = all.left.max(1);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASK: &[u8] = &[0x5a; 16];
    const FAKE: &[u8] = b"FAKE-FAKE-FAKE-1";

    /// The secret of these tests, made where it is needed: written out, it would be found in this program too.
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
        assert_eq!(search.through(&file, 0, bytes.len() as u64), (places.len() as u32, 0));
        assert_eq!(search.through(&file, 0, bytes.len() as u64), (0, 0));
        places.iter().for_each(|&at| bytes[at..at + 16].copy_from_slice(FAKE));
        assert!(fs::read(&path).unwrap() == bytes, "nothing else has changed");
        let only_read = File::open(&path).unwrap();
        let other = [Pair::new(vec![0; 16], FAKE.to_vec(), secret()).unwrap()];
        let mut search = Search { pairs: &other, piece: vec![0; PIECE] };
        assert_eq!(search.through(&only_read, 0, bytes.len() as u64), (0, places.len() as u32));
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn what_can_be_read_is_searched_and_the_kernels_pages_are_not() {
        let maps = "00400000-00401000 r--p 00000000 fe:00 12 /bin/x\n00500000-00501000 ---p 00000000 00:00 0\n\
                    7ffd000-7ffe000 rw-p 00000000 00:00 0 [stack]\n7fff000-8000000 r--p 00000000 00:00 0 [vvar]\n";
        assert_eq!(readable(maps).collect::<Vec<_>>(), [(0x40_0000, 0x40_1000), (0x7ff_d000, 0x7ff_e000)]);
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
        let maps = fs::read_to_string(format!("/proc/{}/maps", child.id())).unwrap();
        let memory = OpenOptions::new().read(true).write(true).open(format!("/proc/{}/mem", child.id())).unwrap();
        let pairs = [pair()];
        let mut search = Search { pairs: &pairs, piece: vec![0; PIECE] };
        let done: u32 = readable(&maps).map(|(from, to)| search.through(&memory, from, to).0).sum();
        assert!(done > 0);
        let said = child.wait_with_output().unwrap().stdout;
        assert_eq!(said.trim_ascii_end(), FAKE);
    }
}
