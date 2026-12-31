<!-- SPDX-License-Identifier: Apache-2.0 -->
# Changelog

Each version runs on one release of virtax only. Every test and every run of each version is in the [laboratory notebook](docs/numbers.md).

## [0.5.0](https://github.com/0xNoramiya/amoeba/releases/tag/v0.5.0), 31 December 2026

For virtax 0.1.26. Compared with v0.4.1 on the same server, [what the newer virtax changes](docs/virtax-notes.md#the-upgrade-to-0126).

- Changed: the daemon asks whether the server has room for a daughter before it shuts the gate. Since 0.1.25 virtax promises a server's memory once and not twice, so about half as many members fit ([how many](docs/virtax-notes.md#the-upgrade-to-0125)).
- Changed: newcomers with `--group-by` are kept from a member that is paused. Since 0.1.25 the clock of a machine stands still during a pause, and such newcomers were served up to 73 seconds late.
- Changed: the manual's rule for how long a program has to be patient. With virtax 0.1.26 both halves of a division are slow for up to 2.4 times as long as after a point alone, and not 1.9 ([measured](docs/evaluation.md#what-v050-adds)).
- Changed: **a limit of a test, after the test had failed.** `disk fast` divides a program that ends itself when it stands still for too long. It allowed the program 2.2 times what a snapshot alone costs it. With virtax 0.1.26 it failed in both divisions it had, and callers were cut off: a snapshot alone costs over a third less than with 0.1.24, but a division only a quarter less, so 2.2 times had become too little. Now the program may stand still for 33 seconds with 512 MiB, the least it had with 0.1.24. How long the disk may take is reckoned by the corrected rule of the manual. The failed runs [are kept](docs/evaluation.md#runs-that-failed), and a program that waits only 2.2 times as long as a snapshot takes [can still end itself](docs/limits.md).
- Fixed: `disk fast` passed when the disk was too slow for any division. That now counts as "not tested", and the list of tests does not pass with it.
- Fixed: the test `divide removed` could take a step of another test's division for its own, and failed by that. Now it runs alone.
- **The full list of 68 tests ran twice with virtax 0.1.26 and did not pass as a whole either time.** 64 passed, and then 65 ([why the others failed, and what happened when they were repeated](docs/evaluation.md#runs-that-failed)).
- Fixed: when the daemon's task that holds packets ended, the daemon ran on, and newcomers with `--group-by` hung. Now the daemon ends, and systemd starts it again.
- Fixed: a division that was called off said that nobody lost a connection even when the gate could not be lifted. Now it says how many callers are still behind the gate, and the daemon goes on trying to lift it.
- Fixed: a daughter that died just before the gate opened was given the callers that waited behind it. Now the division is called off, and the mother keeps them.
- Fixed: when a daughter and the daemon died together during a division, and the daemon came back only after virtax had removed the daughter, the callers that had moved hung on old copies in the mother. Now they are reset.
- Fixed: in a family adopted with `--stateful`, the next division deleted the disks of a daughter that had died, which could hold the only copy of what its rooms wrote. Now they stay until you remove them. Without `--stateful` they are removed at once.
- Fixed: a daemon that died more than five times within ten seconds was not started again. The line in the service file that should prevent this was in the wrong section.
- Added: a test that kills the daemon, the command and the daughter [at every step of a division](docs/deaths.md), and an answer that says when the daughter died before the division was over.
- Fixed: the watchers' swarm counted a lost watcher twice, so a run could begin before all had arrived. No published number is affected: `e2e/watched.py` fails when a watcher is lost.

- Added: an example with a well known program that nobody changed, [Etherpad](docs/etherpad.md): people who share a text stay together when its machine divides, and every word is there once. For browsers it needs a small proxy, and the [limits](docs/limits.md) say why.
- Added: a public page on which visitors divide a machine that they are connected to ([`site/`](site/README.md)).
- Added: a design document, an evaluation, an index of the evidence by claim, and figures that `make figures` draws from the raw outputs.
- Fixed: the README, the evaluation and the notebook said that 800 connections stayed open through 1,000 divisions. There were 800 callers at a time, each of which hangs up after 1 to 3 seconds and dials again: 726,918 connections, none lost. The documents of the older versions still have the wrong sentence.
- Fixed: the README said that we found no earlier use of a division of open connections between a machine and its copy. A US patent filed in 2010 describes the idea ([related work](docs/related-work.md)). The documents of the older versions still have the old sentence.
- Added: the eight known faults of v0.4.1, which are repaired here, in the [limits](docs/limits.md#known-faults).
- Fixed: the README said that there is a recovery at every step, and that the mother keeps every connection if anything fails before the gate opens. Because of these faults neither was true for v0.4.1. The documents of the older versions still have the wrong sentences.
- Fixed: "Run it" in the README waits until the example server listens. Before, its first call was refused now and then.
- Added: a [workflow](docs/build.md#on-a-free-runner-of-github) with which anybody can divide a machine on a free runner of GitHub, without a server.
- Fixed: comments in the tests said that the callers compare every byte. They compare the number and the hash in each answer, not its padding, as the evaluation says.
- Changed: all sources are formatted with standard tools, and `make check` checks format, line length, links and figures.

## [0.4.1](https://github.com/0xNoramiya/amoeba/releases/tag/v0.4.1), 29 December 2026

For virtax 0.1.24. **Take this instead of 0.4.0.**

- Fixed: hibernating a member by hand cut off all its callers, 160 of 320 players in each of two runs. They now wait until it is woken, and continue.
- Fixed: hibernating the first machine ended the whole family. The family now stays, and continues when the machine does.
- Fixed: when a division was called off after the mother's memory had been written ahead, that snapshot could stay behind and hold memory of the server until the next division.

## [0.4.0](https://github.com/0xNoramiya/amoeba/releases/tag/v0.4.0), 28 December 2026

For virtax 0.1.24.

- Added: before a division the daemon measures how fast the disk is, and refuses if writing the mother's memory would take longer than `--written-within`, 10 seconds by default. Before this, a slow disk made Minecraft servers end themselves.
- Added: a third command for programs that want help, `after_capture`, which runs in the mother as soon as it has been copied.
- Fixed: newcomers that connect during a division are answered sooner.

## [0.3.0](https://github.com/0xNoramiya/amoeba/releases/tag/v0.3.0), 27 December 2026

For virtax 0.1.23.

- Added: `--stateful`, for families whose daughters must not be removed by mistake.
- Added: the example of one world in several machines.
- Changed: a daughter's program learns where the first machine is before the strays are reset.
- Fixed: a SYN cookie of the coming minute was taken for a refusal.

## [0.2.1](https://github.com/0xNoramiya/amoeba/releases/tag/v0.2.1), 27 December 2026

For virtax 0.1.21. Measurements on two servers. The daemon is that of 0.2.0.

## [0.2.0](https://github.com/0xNoramiya/amoeba/releases/tag/v0.2.0), 27 December 2026

For virtax 0.1.21.

- Added: `--group-by`, for groups that share one port and are named in the first request.
- Added: commands before and after a division, for programs that want help, with Postgres and the watchers as examples.

## [0.1.0](https://github.com/0xNoramiya/amoeba/releases/tag/v0.1.0), 26 December 2026

For virtax 0.1.21. The first version: `adopt`, `divide`, `retire`, `watch`, `isolate`, and groups by port.
