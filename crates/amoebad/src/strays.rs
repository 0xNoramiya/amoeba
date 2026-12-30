// SPDX-License-Identifier: Apache-2.0
//! Resets every stray the programs report.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use aya::maps::{MapData, RingBuf};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;

use crate::programs::{Member, Stray};
use crate::wire::Wire;

/// Limit of resets per second for each tap, so that a machine that floods us with nonsense costs next to nothing.
const AT_MOST: u32 = 4000;

/// Counts the resets granted to each tap in the current second.
#[derive(Default)]
struct Allowance(HashMap<u32, (Instant, u32)>);

impl Allowance {
    fn grant(&mut self, tap: u32, now: Instant) -> bool {
        let (since, given) = self.0.entry(tap).or_insert((now, 0));
        if now.duration_since(*since) >= Duration::from_secs(1) {
            (*since, *given) = (now, 0);
        }
        *given += 1;
        *given <= AT_MOST
    }
}

/// Reads the programs' reports in an endless loop. `member` looks up the member behind a tap.
pub async fn reset(
    strays: RingBuf<MapData>,
    wire: Arc<Wire>,
    resets: Arc<AtomicU64>,
    member: impl Fn(u32) -> Option<Member>,
) -> Result<()> {
    // SAFETY: the ring buffer owns its descriptor, which stays open and the same for as long as the ring buffer lives.
    let mut strays = unsafe { AsyncFd::register_with_interest(strays, Interest::READABLE) }?;
    let mut allowance = Allowance::default();
    loop {
        let mut ready = strays.readable_mut().await?;
        let mut taken = 0;
        while let Some(report) = ready.get_inner_mut().next() {
            taken += 1;
            if report.len() < size_of::<Stray>() {
                continue;
            }
            // SAFETY: the report is at least as long as a Stray, which is plain numbers, and the read needs no
            // alignment.
            let stray: Stray = unsafe { report.as_ptr().cast::<Stray>().read_unaligned() };
            if !allowance.grant(stray.member, Instant::now()) {
                continue;
            }
            let Some(member) = member(stray.member) else { continue };
            match wire.reset(stray.member, member.hardware, &stray.flow, stray.acknowledged) {
                Ok(()) => drop(resets.fetch_add(1, Ordering::Relaxed)),
                // The tap may be gone by now, and its machine too.
                Err(error) => println!("resetting a stray at tap {}: {error}", stray.member),
            }
            if taken == 256 {
                break;
            }
        }
        if taken < 256 {
            ready.clear_ready();
        }
        drop(ready);
        tokio::task::yield_now().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_that_floods_uses_up_its_own_allowance_only() {
        let (mut allowance, now) = (Allowance::default(), Instant::now());
        assert_eq!((0..2 * AT_MOST).filter(|_| allowance.grant(1, now)).count() as u32, AT_MOST);
        assert!(allowance.grant(2, now));
        assert!(allowance.grant(1, now + Duration::from_secs(1)));
    }
}
