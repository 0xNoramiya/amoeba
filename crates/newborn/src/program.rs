// SPDX-License-Identifier: Apache-2.0
//! The machine's own program, which virtax's init runs in a pid and a mount namespace of its own. A guest service is
//! outside both. It finds the program, leaves files for it, and runs commands in its namespaces.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::sockets::processes;

/// Whether this is the first process of the pid namespace directly below ours, from its `/proc/PID/status`.
fn is_first_below(status: &str) -> bool {
    status.lines().find_map(|line| line.strip_prefix("NSpid:")).is_some_and(|pids| {
        let pids: Vec<_> = pids.split_ascii_whitespace().collect();
        pids.len() == 2 && pids[1] == "1"
    })
}

/// The pid of the machine's program in our namespace.
pub fn find(proc: &Path) -> Option<i32> {
    let mut pids = processes(proc).ok()?;
    pids.sort_unstable();
    pids.into_iter()
        .find(|pid| fs::read_to_string(proc.join(format!("{pid}/status"))).is_ok_and(|status| is_first_below(&status)))
}

/// Where we find `path`, an absolute path as the program sees it.
pub fn sees(program: Option<i32>, path: &str) -> PathBuf {
    match program {
        Some(pid) => PathBuf::from(format!("/proc/{pid}/root{path}")),
        None => PathBuf::from(path),
    }
}

/// Runs `words` in the pid and mount namespaces of `pid`, and returns the exit code. Call it only in a process made for
/// this: the process stays in these namespaces.
pub fn within(pid: i32, words: &[OsString]) -> io::Result<i32> {
    let (command, rest) = words.split_first().ok_or_else(|| io::Error::other("no command"))?;
    let root = File::open(format!("/proc/{pid}/root"))?;
    let done = |result: libc::c_int| if result < 0 { Err(io::Error::last_os_error()) } else { Ok(()) };
    // SAFETY: the descriptors are our own, the path is constant, and no memory is passed.
    unsafe {
        let space = libc::syscall(libc::SYS_pidfd_open, pid, 0) as libc::c_int;
        done(space)?;
        let space = OwnedFd::from_raw_fd(space);
        done(libc::setns(space.as_raw_fd(), libc::CLONE_NEWPID | libc::CLONE_NEWNS))?;
        done(libc::fchdir(root.as_raw_fd()))?;
        done(libc::chroot(c".".as_ptr()))?;
    }
    // Only a child gets into the new pid namespace, so this starts a child instead of calling exec.
    let status = Command::new(command).args(rest).status()?;
    Ok(status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_the_first_of_the_namespace_below() {
        assert!(is_first_below("Name:\tnode\nNSpid:\t95\t1\n"));
        assert!(!is_first_below("Name:\tsh\nNSpid:\t120\t14\n"), "a command run beside it");
        assert!(!is_first_below("Name:\tpostgres\nNSpid:\t300\t40\t1\n"), "one in a container of its own");
        assert!(!is_first_below("Name:\tnewborn\nNSpid:\t90\n"), "a guest service");
    }

    #[test]
    fn a_file_for_the_program_goes_through_its_root() {
        assert_eq!(sees(Some(95), "/run/amoeba"), Path::new("/proc/95/root/run/amoeba"));
        assert_eq!(sees(None, "/run/amoeba"), Path::new("/run/amoeba"));
    }
}
