// SPDX-License-Identifier: Apache-2.0
//! How long virtax would take to write a machine's memory down, asked before it does. After a point each page of hers is
//! slow to touch once more, and with a slow disk that adds up until a program that watches itself gives up. So there is no
//! division when the disk is too slow for her: [`Daemon::divide`](crate::daemon::Daemon).
//!
//! What a point has to write is what the machine has touched since the last one. virtax's host module says how much that
//! is. How fast the disk is nobody knows before something is written, so we write a little to it.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};

/// virtax's host module, for whoever may look at everything it has. We only read.
const MODULE: &str = "/dev/virtax-control";
/// Where virtax's storage server has the places of its pools.
const POOLS: &str = "/etc/virtax/storage.toml";
/// The processes of that server.
const SERVER: &str = "/sys/fs/cgroup/system.slice/virtax-storage.service/cgroup.procs";
const PAGE: u64 = 4096;
/// A place in virtax's pool, `SEGMENT` in its `cluster/src/apply.rs`.
const PLACE: u64 = 64 << 20;

/// We write as much as this at once, and wait until it is on the disk.
const PIECE: usize = 16 << 20;
/// And go on until it is so much, or has taken so long.
const ENOUGH: usize = 64 << 20;
const LONG_ENOUGH: Duration = Duration::from_millis(500);

/// One region of a machine's memory, as `Listed` in virtax's `worker/kernel/src/abi.rs`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Listed {
    region: [u8; 64],
    /// The layer that takes what the machine writes. The next point freezes it, and it is written down then.
    own: [u8; 64],
    memory: [u8; 64],
    size: u64,
    /// How many pages of the own layer are in memory, and how many are put away.
    held: u64,
    away: u64,
    taken: u32,
    mapped: u32,
}

/// What we ask with: `Regions` there.
#[repr(C)]
struct Regions {
    entries: u64,
    capacity: u64,
    from: u64,
    count: u64,
    total: u64,
}

/// `ioctl_readwrite!(regions, b'x', 16, Regions)`
const REGIONS: libc::c_ulong =
    (3 << 30) | ((size_of::<Regions>() as libc::c_ulong) << 16) | ((b'x' as libc::c_ulong) << 8) | 16;

/// `Held` there: what the module has of all machines, in bytes.
#[repr(C)]
#[derive(Default)]
struct Held {
    in_memory: u64,
    put_away: u64,
    room: u64,
    layers: u64,
    regions: u64,
}

/// `ioctl_readwrite!(held, b'x', 12, Held)`
const HELD: libc::c_ulong =
    (3 << 30) | ((size_of::<Held>() as libc::c_ulong) << 16) | ((b'x' as libc::c_ulong) << 8) | 12;

/// What of a machine's memory no point has yet.
pub struct Unwritten {
    /// How many bytes virtax would write if a point were taken of her now.
    pub bytes: u64,
    /// The layers that take what she writes. She has others as soon as virtax has frozen her memory for a point.
    pub layers: BTreeSet<Vec<u8>>,
}

/// What virtax's module says of a machine's memory at this moment.
pub fn unwritten(machine: &str) -> Result<Unwritten> {
    hers(machine, &listed(&module()?)?).with_context(|| format!("virtax's module has no memory of {machine}"))
}

/// How much memory virtax will count as being under all machines here once two more points have been taken of one of them,
/// which has written `unwritten` bytes since the last: what points have left there, each layer once. A division takes two.
pub fn under_machines(unwritten: u64) -> Result<u64> {
    let (module, mut held) = (module()?, Held::default());
    // SAFETY: the module writes a `Held`, and it lives until it is done.
    let done = unsafe { libc::ioctl(module.as_raw_fd(), HELD, &raw mut held) };
    ensure!(done >= 0, "what the module holds: {}", io::Error::last_os_error());
    let own = listed(&module)?;
    let bytes: u64 = own.iter().map(|it| (it.held + it.away) * PAGE).sum();
    let under = (held.in_memory + held.put_away).saturating_sub(bytes);
    Ok(in_places(under + unwritten, held.layers.saturating_sub(own.len() as u64) + 2))
}

/// The most that so many bytes in so many layers count for. virtax counts the places of its pool that a layer has, and a
/// layer with one page has a whole one. The module does not say how the bytes are spread over the layers.
fn in_places(bytes: u64, layers: u64) -> u64 {
    (bytes / PLACE + layers) * PLACE
}

fn module() -> Result<File> {
    OpenOptions::new().read(true).write(true).open(MODULE).context(MODULE)
}

/// Every region of every machine.
fn listed(module: &File) -> Result<Vec<Listed>> {
    let nothing =
        Listed { region: [0; 64], own: [0; 64], memory: [0; 64], size: 0, held: 0, away: 0, taken: 0, mapped: 0 };
    let mut all = Vec::new();
    loop {
        let mut some = vec![nothing; 1024];
        let mut asked = Regions {
            entries: some.as_mut_ptr() as u64,
            capacity: some.len() as u64,
            from: all.len() as u64,
            count: 0,
            total: 0,
        };
        // SAFETY: the module writes at most `capacity` entries to `entries`, and both live until it is done.
        let done = unsafe { libc::ioctl(module.as_raw_fd(), REGIONS, &raw mut asked) };
        ensure!(done >= 0, "what machines hold: {}", io::Error::last_os_error());
        let count = some.len().min(asked.count as usize);
        all.extend_from_slice(&some[..count]);
        if count == 0 || all.len() as u64 >= asked.total {
            break;
        }
    }
    Ok(all)
}

/// The own layers of a machine and what is in them, if she has any. A layer is named after her: `MACHINE.NUMBER`.
fn hers(machine: &str, all: &[Listed]) -> Option<Unwritten> {
    let of_her = |it: &&Listed| it.own.strip_prefix(machine.as_bytes()).is_some_and(|rest| rest[0] == b'.');
    let hers: Vec<_> = all.iter().filter(of_her).collect();
    (!hers.is_empty()).then(|| Unwritten {
        bytes: hers.iter().map(|it| (it.held + it.away) * PAGE).sum(),
        layers: hers.iter().map(|it| it.own.to_vec()).collect(),
    })
}

/// How many bytes virtax's storage server has written since it started, for whomever.
pub fn written() -> Option<u64> {
    let of = |process: &str| -> Option<u64> {
        let all = fs::read_to_string(format!("/proc/{process}/io")).ok()?;
        all.lines().find_map(|line| line.strip_prefix("write_bytes: "))?.parse().ok()
    };
    let processes = fs::read_to_string(SERVER).ok()?;
    processes.lines().map(of).sum()
}

/// How many bytes a second the disk under virtax's pools takes right now, found out with as little as serves for `much`.
/// With several disks, the slowest.
pub fn speed(much: u64) -> Result<f64> {
    let written = fs::read_to_string(POOLS).context(POOLS)?;
    let mut disks: Vec<(u64, PathBuf)> = Vec::new();
    for file in files(&written) {
        let place = file.parent().with_context(|| format!("{} is no file", file.display()))?;
        let disk = fs::metadata(place).with_context(|| place.display().to_string())?.dev();
        if disks.iter().all(|(known, _)| *known != disk) {
            disks.push((disk, place.to_owned()));
        }
    }
    ensure!(!disks.is_empty(), "no pool of this server is a file");
    let speeds: Result<Vec<f64>> = disks.iter().map(|(_, place)| speed_at(place, much)).collect();
    Ok(speeds?.into_iter().fold(f64::INFINITY, f64::min))
}

/// The files that hold pools: `file = "PATH"` in a table `[pools.NAME]`.
fn files(written: &str) -> Vec<PathBuf> {
    let (mut found, mut in_pool) = (Vec::new(), false);
    for line in written.lines().map(str::trim) {
        if line.starts_with('[') {
            in_pool = line.starts_with("[pools.");
        } else if let Some((name, value)) = line.split_once('=')
            && in_pool
            && name.trim() == "file"
        {
            found.push(value.trim().trim_matches('"').into());
        }
    }
    found
}

/// Writes to a file there that has no name, so nothing of it is left whatever happens.
fn speed_at(place: &Path, much: u64) -> Result<f64> {
    let failed = || format!("writing in {}", place.display());
    let mut file: File =
        OpenOptions::new().write(true).custom_flags(libc::O_TMPFILE).mode(0o600).open(place).with_context(failed)?;
    // Not all the same, for a disk that leaves out what is.
    let piece: Vec<u8> = (0..PIECE as u64).map(|at| (at.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56) as u8).collect();
    let (start, mut written) = (Instant::now(), 0);
    while written < ENOUGH.min(much.max(1) as usize) && start.elapsed() < LONG_ENOUGH {
        file.write_all(&piece).with_context(failed)?;
        file.sync_data().with_context(failed)?;
        written += piece.len();
    }
    Ok(written as f64 / start.elapsed().as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(own: &str, held: u64, away: u64) -> Listed {
        let mut name = [0; 64];
        name[..own.len()].copy_from_slice(own.as_bytes());
        Listed { region: [0; 64], own: name, memory: [0; 64], size: 1 << 30, held, away, taken: 1, mapped: 1 }
    }

    #[test]
    fn only_her_own_layers_count() {
        let all = [listed("mch_a.18f5", 10, 2), listed("mch_ab.18f5", 100, 0), listed("mch_a.18f6", 1, 0)];
        let bytes = |machine| hers(machine, &all).map(|it| it.bytes);
        assert_eq!(bytes("mch_a"), Some(13 * PAGE));
        assert_eq!(bytes("mch_ab"), Some(100 * PAGE));
        assert_eq!(bytes("mch_b"), None);
        let layers = |all: &[Listed]| hers("mch_a", all).unwrap().layers;
        assert_eq!(layers(&all).len(), 2);
        assert_ne!(layers(&all), layers(&[listed("mch_a.18f7", 0, 0)]), "after a point she has another");
        assert_eq!((size_of::<Listed>(), REGIONS), (224, 0xC028_7810), "as virtax 0.1.24 has them");
    }

    #[test]
    fn a_layer_with_one_page_has_a_whole_place() {
        assert_eq!(in_places(0, 2), 2 * PLACE);
        assert_eq!(in_places(PAGE, 1), PLACE);
        // One of 100 MiB has two places, and the two small ones beside it have one each. We say one more than that at most.
        assert_eq!(in_places(102 << 20, 3), 4 * PLACE);
    }

    #[test]
    fn a_pool_is_found_by_its_file() {
        let written = "node = \"worker-0\"\nfile = \"/no\"\n\n[pools.local]\nfile = \"/var/lib/virtax/pool.img\"\nsize = 6\n[other]\nfile = \"/no\"\n";
        assert_eq!(files(written), [PathBuf::from("/var/lib/virtax/pool.img")]);
    }

    #[test]
    fn a_disk_has_a_speed() {
        assert!(speed_at(&std::env::temp_dir(), 1).unwrap() > 0.0);
    }
}
