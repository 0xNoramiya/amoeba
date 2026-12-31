<!-- SPDX-License-Identifier: Apache-2.0 -->
# Laboratory notebook

This file records the measurements behind the [README](../README.md) and the [evaluation](evaluation.md), each with its command, commit, server, date and raw output. Earlier series, runs that failed and runs that do not count are here too. **The way in is [`evaluation.md`](evaluation.md)**: it has the results of the released version, v0.4.1. This file is for looking up a number or repeating a run.

Some measurements have their own page: [the pause](pause.md), [Postgres](postgres.md), [watchers](watchers.md), [one world](one-world.md), [Minecraft](minecraft.md), [two servers](two-servers.md) and [virtax's Move](move.md). What each directory of raw output contains is in [`evidence/README.md`](evidence/README.md).

<a id="every-run-on-the-final-code"></a>
## Contents

The newest version comes first. Each part has the results, and then a list of every run in order of time.

| Part | virtax | Measured on | Server | Every run |
|---|---|---|---|---|
| [**Amoeba v0.5.0**](#next) | 0.1.26 | 30 December 2026 | `amoeba` | [with virtax 0.1.26](#next-26), [on the way to it](#next-25), with 0.1.25 |
| [Amoeba v0.4.1](#v041) | 0.1.24 | 29 December 2026 | `amoeba-2` | [with the code of v0.4.1](#v041-runs), [on the way to it](#v041-before) |
| [Amoeba v0.4.0](#v040) | 0.1.24 | 28 and 29 December | `amoeba-2` | [with the code of v0.4.0](#v040-runs), [on the way to it](#v040-before), also with virtax 0.1.23 and on `amoeba` |
| [Amoeba v0.3.0](#v030) | 0.1.23 | 27 December | `amoeba-2` | [list](#v030-runs) |
| [Amoeba v0.2.1](#v021) | 0.1.21 | 27 December | `amoeba-2` | [list](#v021-runs), also on `amoeba` |
| [Amoeba v0.1.0 to v0.2.0](#v010) | 0.1.21 | 26 December | `amoeba` | |

After them: [conditions of tests that were changed](#conditions), and [how to see the demo](#seeing-the-demo).

Not every workload was measured again with each version. The last series of each:

| Workload | Last series with | Where |
|---|---|---|
| The pause, 200 callers connected | v0.4.1, virtax 0.1.24 | [v0.4.1](#v041-pause) |
| The pause, 2,000 callers connected | code before v0.3.0, virtax 0.1.23 | [v0.3.0](#v030-pause) |
| The demo, 2,000 players, from 1 machine to 8 | v0.4.1, virtax 0.1.24 | [v0.4.1](#the-demo) |
| 1,000 divisions | v0.4.1, virtax 0.1.24 | [v0.4.1](#v041-rest) |
| Members that hibernate | v0.4.1, virtax 0.1.24 | [v0.4.1](#v041-rest) |
| Four Minecraft worlds | v0.4.0, virtax 0.1.24 | [runs](#v040-runs) |
| One world in several machines, 2,000 players | v0.4.0, virtax 0.1.24, one run. Three runs with virtax 0.1.23 | [v0.4.0](#v040-rest), [v0.3.0](#v030-rest) |
| Postgres | v0.4.0, virtax 0.1.24, two divisions. 48 divisions with virtax 0.1.23 | [v0.4.0](#v040-rest), [v0.3.0](#v030-rest) |
| 4,000 watchers | code before v0.4.0, virtax 0.1.24 | [runs](#v040-before) |
| Callers from outside, over the internet | code before v0.3.0, virtax 0.1.23 | [v0.3.0](#v030-rest) |
| virtax's Move between two servers | virtax 0.1.21 | [v0.2.1](#v021-rest) |

## How to read it

**Servers.** Both are boxd machines in Frankfurt with kernel 6.18.0-boxd6. Both are virtual machines themselves, so virtax's machines are nested. **No table mixes the two servers, or two versions of virtax, without saying so in its rows.**

| | Processors | Memory | virtax's pool |
|---|---|---|---|
| `amoeba` | 8 | 32 GiB | a file |
| `amoeba-2` | 16 | 32 GiB | a file |

The callers were machines on the same server, unless a line says that they came from outside.

**Words.** The *mother* is the machine that is divided, the *daughter* is the machine started from its snapshot, and each of them is a *half*. A *family* is a machine and all that descend from it, and a *member* is one of them. A *point* is virtax's snapshot of a running machine. The *gate* holds the packets of every connection of the mother while it is divided. A *newcomer* is a caller that opens a connection. A caller *moves* when its connection belongs to the daughter afterwards, and *stays* otherwise.

**Quantities.**

- A *silence* is a time in which a caller receives nothing. The tables give the longest one of each caller, for each division.
- *p50* is the median. *p99* is the value that 99 of 100 values do not exceed. *Worst* is the largest value. With fewer than 100 values p99 is the worst one. The pause with 200 callers and 20 divisions has 2,000 values for the callers that move, 2,000 for those that stay, and 20 for the gate.
- *Gate shut* is the time from the shutting of the gate until it opens, by the daemon's clock.
- *Ticks a second* are the steps of the game that the players received. The game aims at 30. In the demo it is the mean of ten seconds.
- *Lost* is a connection that ended when it should not. *Hanging* is one that no longer receives an answer.
- *Missing* processors: the time that the server's host gave to others although this server asked for it ("steal").

**What became of a run.**

- *Passed* and *failed* are the verdict of the test, by its own conditions. *Went through* is said of a measurement that has none.
- *Stopped* is by the [rule for a quiet host](../e2e/quiet.py), which was written down before the runs of 27 December: too much of the processors was missing. A stopped run does not count, but it is listed. The runs of 26 December came before that rule.
- *Called off*, *given up* or *refused* is said of a division. The mother goes on as before, and no connection is lost by it.
- *By the test's purpose* a run fails when the test is run on code that still has the fault it looks for.

All times are UTC. A single time is when the run began. Some raw outputs of 26 December name commits by an older hash: [`commits.md`](evidence/commits.md) has the new ones.

<a id="next"></a>
## Amoeba v0.5.0, virtax 0.1.26

All of it was measured on `amoeba`, which has 8 processors. The series of v0.4.1 come from `amoeba-2`, which has 16, so no number here belongs beside one of those.

<a id="next-26"></a>
### Every run with virtax 0.1.26

All on `amoeba`, 30 December 2026 ([what the upgrade changed](virtax-notes.md#the-upgrade-to-0126)). The first rows are the same tests with 0.1.25, on the same day, to compare with. **Nobody was cut off in any of them, except in `e2e/disk.py fast`, in the last rows, and by the tests that kill machines on purpose**, and there only callers of the machine that was killed or was just getting them.

| When, UTC | virtax, rules | What | |
|---|---|---|---|
| 11:23 to 11:27 | 0.1.25, 13 | `e2e/broken.py` `shut`, `shut half` and `deaf` with a daemon that has both faults of v0.4.1 | **failed**, all three, as they were meant to ([`m46/broken.txt`](evidence/m46/broken.txt)) |
| 11:27 to 11:30 | 0.1.25, 13 | the same with the daemon that is repaired | passed, all three |
| 11:30 to 12:19 | 0.1.25, 13 | `e2e/asked.py` `paused`, `hibernated`, `late`, `turn`, `grow` and `often`, `e2e/room.py`, `e2e/fits.py`, and `e2e/touch.py 256` and `e2e/pause.py 20` three times each | passed, all 14 ([`m46`](evidence/m46)) |
| 13:25 to 13:27 | 0.1.25, 13 | `e2e/asked.py turn` and `e2e/broken.py shut some`, both changed that day ([how](#conditions)) | passed, both |
| 13:28 | 0.1.25, 13 | the upgrade to 0.1.27 | **refused by its installer** before it changed anything: the kernel lacks a module ([more](virtax-notes.md#the-upgrade-to-0126)). `e2e/smoke.sh` with 0.1.25 passed after it |
| 13:37 to 13:42 | 0.1.26, 13 | the upgrade to 0.1.26, and `e2e/smoke.sh` | passed. The upgrade took 94 seconds |
| 13:42 to 14:30 | 0.1.26, 13 | the 14 runs of 11:30 again | passed, all 14 ([`m46`](evidence/m46)) |
| 14:29 to 14:33 | 0.1.26, 13 | `e2e/pads.py` with [Etherpad](etherpad.md), eight runs | **failed**, all eight, by faults of the tests: four could not write their files into the machine and connected nobody, two ran into Etherpad's limit for exports, and in two two pages typed at the same place ([`m47`](evidence/m47)) |
| 14:36 to 14:46 | 0.1.26, 13 | the same, repaired: people twice, pages in a browser twice, without `--group-by`, and without the proxy | passed, all six ([`m47`](evidence/m47)) |
| 14:47 to 14:54 | 0.1.26, 13 | `e2e/deaths.py daemon 1 20` and `command 1 25`, which [kill the daemon or the command](deaths.md) in the middle of a division | passed, both: 27 deaths and nobody cut off ([`m48/before.txt`](evidence/m48/before.txt)) |
| 14:54 to 15:05 | 0.1.26, 14 | `e2e/deaths.py daughter 1 12`, which kills the daughter | **failed** in 18 of 19 deaths. One that was dead before the gate opened got the callers behind it all the same, no answer said that it had died, and its machine and disk stayed ([`m48/before.txt`](evidence/m48/before.txt)) |
| 15:06 to 15:10 | 0.1.26, 14 | `e2e/state.py died`, before and after a repair | the first **failed** as it was meant to, the second passed ([`m48/before.txt`](evidence/m48/before.txt), [`m48/repairs.txt`](evidence/m48/repairs.txt)) |
| 15:10 to 15:14 | 0.1.26, 14 | `e2e/deaths.py daughter 85 12` after the repair | stopped by us after four deaths: the answer still did not say that the daughter had died ([`m48/repairs.txt`](evidence/m48/repairs.txt)) |
| 15:14 to 15:21 | 0.1.26, 14 | the same after the next repair, and `both 85 12`, which kills the daughter and the daemon | passed, both ([`m48/repairs.txt`](evidence/m48/repairs.txt)) |
| 15:22 to 15:24 | 0.1.26, 14 | `both 85 12` with the daemon before the repairs, to see it fail | it did not, in the five deaths that we waited for ([`m48/late-before.txt`](evidence/m48/late-before.txt)) |
| 15:24 to 15:32 | 0.1.26, 14 | `late 85 24`, in which that daemon comes back only when virtax has removed the daughter | **failed** in all 12 deaths: up to 20 of 60 callers hung ([`m48/late-before.txt`](evidence/m48/late-before.txt)) |
| 15:32 to 15:33 | 0.1.26, 14 | the same with the repaired daemon | **failed** in two of three deaths: the repair did nothing right after a start of the daemon ([`m48/late-before.txt`](evidence/m48/late-before.txt)) |
| 15:36 to 16:09 | 0.1.26, 14 | the full run of `e2e/deaths.py` with the daemon that is repaired: `late 85 24`, `late 86 3` and `both 85 3` | the first two passed. The third **failed** in one of 70 deaths, call 292, by a fault of the test ([what it was](deaths.md#what-happened), [`m48/both.txt`](evidence/m48/both.txt)) |
| 16:09 to 16:49 | 0.1.26, 14 | the same run: `daughter 74 1` | **failed** in six of 220 deaths, calls 289 to 294, by the same fault of the test ([`m48/daughter.txt`](evidence/m48/daughter.txt)) |
| 16:49 to 18:03 | 0.1.26, 14 | the same run: `command 1 4` and `daemon 1 1` | passed, both: 366 deaths and nobody cut off ([`m48/command.txt`](evidence/m48/command.txt), [`m48/daemon.txt`](evidence/m48/daemon.txt)) |
| 18:03 to 18:08 | 0.1.26, 14 | `daughter 284 1` and `both 284 1` with the test corrected | passed, both: 18 deaths |
| 18:08 to 18:13 | 0.1.26, 14 | `daughter 86 1 12` with the daemon before the repairs, to see it fail with the corrected test | **failed** in six of 12 deaths, as it was meant to ([`m48/before-open.txt`](evidence/m48/before-open.txt)) |
| 18:13 | 0.1.26, 14 | `e2e/broken.py often`, in which the daemon dies eight times in a row, with the service file before its repair | **failed**, as it was meant to: after the sixth death nothing started the daemon again ([`m48/often.txt`](evidence/m48/often.txt)) |
| 18:13 to 18:16 | 0.1.26, 14 | the same with the repaired file, three times | passed, all three |
| 18:23 to 18:28 | 0.1.26, 14 | v0.5.0 as it was at 2e825b8, here and below: `e2e/smoke.sh`, `e2e/asked.py silent`, `e2e/helped.py silent` and `e2e/unreachable.py` | passed, all four ([`m50/silent.txt`](evidence/m50/silent.txt)) |
| 18:29 to 18:43 | 0.1.26, 14 | the rest of what [an upgrade asks for](virtax-notes.md#before-an-upgrade): `make decide`, `e2e/by-hand.py` in three ways, `e2e/twins.py` in two, `e2e/family.py layers`, `e2e/disk.py slow` and `make demo`, on 8 processors: 2,000 players, 17.3 ticks a second in one machine, 30.0 in eight | passed, all nine ([`m50/upgrade.txt`](evidence/m50/upgrade.txt)) |
| 18:43 to 19:54 | 0.1.26, 14 | `make e2e`, 68 tests, on a quiet server | 64 passed and **four failed**, with no connection lost. `much`: the server could not look up the name of the image registry. `disk sudden`: the test allowed the disk 1 s for 545 MB, and the daemon refused. `divide no-room`: the test sent a command into the mother just when virtax had paused it. `asked late`: five packets came late in one of four divisions. `disk fast` passed without a division, so it says nothing ([`m50/list.txt`](evidence/m50/list.txt)) |
| 19:54 to 20:11 | 0.1.26, 14 | `e2e/touch.py 256` and `e2e/pause.py 20`, three times each | passed, all six ([`m46/times.txt`](evidence/m46/times.txt)) |
| 20:11 | 0.1.26, 14 | blocks 4 and 5 of "Run it" in the README, word for word | passed ([`m50/blocks.txt`](evidence/m50/blocks.txt)) |
| 20:11 to 20:30 | 0.1.26, 14 | the failed tests again, two of them [changed](#conditions): `much`, `disk sudden` twice, `divide no-room` three times, `asked late` four times. And `disk fast` | the first four passed each time. In the eight divisions of `asked late` no packet came late. **`disk fast` failed: 20 of 40 callers were cut off**, because the daughter's program ended itself ([`m50/again.txt`](evidence/m50/again.txt)) |
| 31 December, 14:23 to 14:31 | 0.1.26, 14 | `e2e/disk.py turns`, new, a measurement: three times with 512 MiB and twice with 1,024 | both halves are slow for 2.3 to 2.8 times as long as after a point alone ([`m50/halves.txt`](evidence/m50/halves.txt), [what follows](evaluation.md#what-v050-adds)) |
| 31 December, 14:31 to 14:32 | 0.1.26, 14 | `e2e/disk.py fast` again, waiting for both halves | **failed**: the programs of both halves ended themselves after 46 s, and with them all connections ([`m50/halves.txt`](evidence/m50/halves.txt)) |
| 31 December, 20:13 to 20:15 | 0.1.26, 14 | `e2e/disk.py fast` with [33 s for its program and 512 MiB](#conditions), and 2 s for the disk | **not tested**: seven orders in two minutes, and the disk was too slow for each ([`m51/two-seconds.txt`](evidence/m51/two-seconds.txt)) |
| 31 December, 20:15 to 20:19 | 0.1.26, 14 | the same with what the manual leaves for the disk, 3 to 5 s, three times | passed, all three, each with a division ([`m51/fast.txt`](evidence/m51/fast.txt)) |
| 31 December, 20:19 to 21:39 | 0.1.26, 14 | `make e2e`, 68 tests, at faec7ca | **65 passed, two failed and one was not tested.** Nobody was cut off but callers of machines that the tests end on purpose. `much`: virtax's disk took 339 MB a second when the division was ordered and 37 after that, and the daemon gave up before anybody had to wait. `disk fast`: nine orders, and the disk was too slow for each. `divide removed`: a mistake of the test. It waits for a line in the daemon's log, and took that of another test's division, which ran beside it, for its own. So it stopped its machine before that had a daughter, and all 100 callers of it were lost, not the 50 that the test wants to lose ([`m51/list.txt`](evidence/m51/list.txt), [`m51/removed.txt`](evidence/m51/removed.txt)) |
| 31 December, 21:39 to 21:40 | 0.1.26, 14 | `disk fast` again | passed, with a division ([`m51/again.txt`](evidence/m51/again.txt)) |
| 31 December, 21:54 to 22:00 | 0.1.26, 14 | `divide removed` three times, [now alone](#conditions), and then `much` once, at 9ab931d | passed, all four. In `divide removed` 50 callers were lost each time, those of the machine that the test removes. `much` was close: writing its memory took 111 s, and 120 is the limit ([`m51/again.txt`](evidence/m51/again.txt)) |

The runs on [free runners of GitHub](build.md#on-a-free-runner-of-github) on the same day are in [`m49`](evidence/m49): the workflow passed twice and hung once. Then it ran on eight runners at once, up to five times on each: three of them hung at the first try, and none after the repair. The workflow with the repair passed.

<a id="next-25"></a>
### Every run with virtax 0.1.25

All on `amoeba`, 28 December 2026 ([what the upgrade changed](virtax-notes.md#the-upgrade-to-0125)). No connection was lost in any of them. "Rules" are the cluster's: 12 for about an hour after the upgrade, then 13.

| When, UTC | Rules | What | |
|---|---|---|---|
| 17:31 | 12 | `e2e/room.py`, with a daemon that does not ask for room | **failed** as it was meant to: virtax said that there is no room when the gate had been shut, and callers waited 0.37 s for nothing ([`m40/room.txt`](evidence/m40/room.txt)) |
| 17:32 | 12 | the same, with a daemon that asks | passed: refused after 0.4 s with the gate open |
| 17:32 to 17:37, 18:00 to 18:13 | 12 | `e2e/fits.py`, five sizes ([how many fit](virtax-notes.md#the-upgrade-to-0125)) | passed. The disk had stopped the first try with 4 and with 8 GiB, at 6 and 118 MB a second, so those were done again |
| 17:37 to 17:43 | 12 | `e2e/asked.py paused` | **failed**. One of its three failures was **a fault that came with 0.1.25**: 49 of 710 newcomers that dialed for a paused member were served 69 to 73 seconds after it resumed ([`m40/paused-before.txt`](evidence/m40/paused-before.txt)). The other two were the test's: it wanted newcomers served in the rooms of the daughter that the first pause had left behind |
| 17:43 to 18:00 | 12 | `hibernated`, `late`, `turn`, `grow` and `often` | passed, all five. `often` divided the first machine 50 times beside an older daughter: its gate was shut for 424 ms at p50 and 515 at worst, and its clock moved 397 ms against the daughter's ([`m40/clocks.txt`](evidence/m40/clocks.txt)) |
| 18:13 | 12 | `e2e/much.py`, 8 GiB | **failed**: called off because the disk wrote 27 MB a second |
| 18:15 to 18:18 | 12 | the same | **failed**, by the test's own: in one of four processes the moment of the copy was no longer among the numbers that the program keeps ([what was changed](#conditions)) |
| 18:19 to 18:23 | 12 | `e2e/asked.py paused`, with newcomers kept from a member that is paused | passed ([`m40/paused.txt`](evidence/m40/paused.txt)) |
| 18:25 to 18:48 | 12, then 13 | `e2e/touch.py 256` and `e2e/pause.py 20`, three times each, while the host was quiet | went through: [beside 0.1.24](virtax-notes.md#the-upgrade-to-0125) |
| 18:48 | 13 | `e2e/room.py` | passed: refused after 0.1 s with the gate open |
| 18:48 to 19:02 | 13 | `e2e/fits.py`, five sizes | **failed** with 2 GiB: the fourteenth member was refused behind the gate, because our daemon counted bytes where virtax counts places of 64 MiB ([`m40/fits-before.txt`](evidence/m40/fits-before.txt)) |
| 19:02 | 13 | `e2e/much.py 4 512` | passed ([`m40/much.txt`](evidence/m40/much.txt)) |
| 19:03 to 19:06 | 13 | `e2e/much.py`, 8 GiB in a machine of 11 | **failed**: there was no room for a daughter, and that came out behind the gate. Nobody was cut off. The daemon [asks twice](virtax-notes.md#the-upgrade-to-0125) since |
| 19:06 to 19:16 | 13 | `e2e/asked.py paused` and `hibernated` | passed, both ([`m40/paused.txt`](evidence/m40/paused.txt), [`m40/clocks-rules13.txt`](evidence/m40/clocks-rules13.txt)) |
| 19:16 to 19:21 | 13 | `e2e/asked.py late` | **failed**: in none of its six divisions did the minute turn while the gate was shut, which it needs to say anything. The last one missed it by 26 ms. Every call was served in all six |
| 19:21 to 19:27 | 13 | `e2e/asked.py paused` with the daemon of v0.4.0, which was not made for this release | **failed**, as expected: 260 of 710 newcomers that dialed for a paused member had their answer more than 65 s after it resumed, the last after 89. The callers it had before were not cut off ([`m40/paused-v040.txt`](evidence/m40/paused-v040.txt)) |
| 19:27 to 19:31 | 13 | `e2e/fits.py` with 2 GiB, and once with 11 GiB, before the repair | **failed** with 2 GiB, as before ([`m40/fits-before.txt`](evidence/m40/fits-before.txt)). With 11 GiB a daughter fitted and there was nothing to see |
| 19:32 to 19:42 | 13 | the same and four more sizes, with the daemon that counts places and asks twice | passed, all of them, and as many members fit ([`m40/fits.txt`](evidence/m40/fits.txt)) |
| 19:42 | 13 | `e2e/room.py` | passed |
| 19:42 to 19:45 | 13 | `e2e/room.py later`, first with a daemon that asks for room once, then with one that asks twice | **says nothing**: virtax still had room, so the first divided. The second refused a daughter that would just have fitted. The sizes were wrong, and we changed them ([`m40/room-later.txt`](evidence/m40/room-later.txt)) |
| 19:45 to 19:47 | 13 | `make decide`, `e2e/by-hand.py --public --bulk 100` and `--twice --bulk 100` | passed, all three ([`m40/rest.txt`](evidence/m40/rest.txt)) |
| 19:47 | 13 | `e2e/by-hand.py --restart-worker` | **failed**, by the test's own: it gave the restarted worker 4 seconds, and it answered after 8. With 0.1.24 the same took between 2 and 9 ([what was changed](#conditions)) |
| 19:47 to 20:00 | 13 | `e2e/family.py layers`, `e2e/disk.py slow`, `e2e/twins.py`, the same with `--service`, `make demo` | passed, all five |
| 20:00 to 20:04 | 13 | `e2e/room.py later` with the right sizes, first with a daemon that asks once, then with one that asks twice | the first **failed** as it was meant to: virtax refused the daughter when the gate had been shut. The second passed: given up with the gate open ([`m40/room-later.txt`](evidence/m40/room-later.txt)) |
| 20:04 to 20:05 | 13 | `e2e/by-hand.py --restart-worker`, three times | passed, all three. Nobody was cut off while the worker was started again |
| 20:07 to 20:13 | 13 | `e2e/fits.py` with 2 and 4 GiB, and `overcommit = 2.0` in virtax's `cluster.toml` | passed, both ([how many](virtax-notes.md#the-upgrade-to-0125)) |
| 20:13 to 20:20 | 13 | `e2e/much.py`, 8 GiB, with the same | the first **did not divide**: the mother's last point ahead of the gate took 6.3 s to write, so nothing was done to it. The second passed: gate shut 2,283 ms ([`m40/much.txt`](evidence/m40/much.txt)) |
| 20:20 to 20:21 | 13 | `e2e/asked.py silent`, `e2e/helped.py silent`, `e2e/unreachable.py` | **do not count**: the guest service they need was not installed, by a mistake in a script of ours |
| 20:22 to 21:28 | 13 | `make e2e`, all 57 | 52 passed and **five failed**, with 0.05 of 8 processors missing at most and nobody cut off ([`m40/list.txt`](evidence/m40/list.txt)). `asked words`: refused before anything was done, because the disk wrote 15 MB a second while seven other tests ran beside it. `divide no-room`: it filled the server by a promise of twice the memory, which 0.1.25 does not make ([what was changed](#conditions)). `room later`: given up, but because the last point ahead of the gate took 5.0 s, and **that point was left over**, which is [a fault](divide.md#when-the-disk-is-slow). `much`: given up because the last point ahead of the gate took 5.9 s, on a disk that wrote 222 MB a second. `asked late`: in none of six divisions did the minute turn at the right moment ([what was changed](#conditions)) |
| 21:30 to 21:34 | 13 | `e2e/asked.py late` with its new aim | passed: the minute turned at the right moment in the fourth division, the third that aimed at it ([`m40/clocks-rules13.txt`](evidence/m40/clocks-rules13.txt)) |
| 21:34 to 21:46 | 13 | back to 0.1.24, `e2e/smoke.sh` and `e2e/asked.py grow` there, forth to 0.1.25, the same two again | passed, all four. Back took 27 seconds and forth 12, with no machine running ([`m40/way-back.txt`](evidence/m40/way-back.txt)) |
| 21:48 to 21:51 | 13 | `e2e/asked.py silent`, `e2e/helped.py silent` and `e2e/unreachable.py`, with the guest service they need | passed, all three ([`m40/silent.txt`](evidence/m40/silent.txt)) |
| 21:54 to 21:58 | 13 | the tests for a point that is left over, with the daemon before the repair | `helped.py hooks` and `isolate.py` **failed** as they were meant to: a point was left over in each ([`m40/left-over.txt`](evidence/m40/left-over.txt)). `disk.py changes` **failed**, by the test's own: the mother did not change enough while a point was written, and was divided |
| 21:59 to 22:03 | 13 | the same three with the repair | `hooks` and `isolate` passed. `changes` **failed** in the same way, and we changed it |
| 22:03 to 22:09 | 13 | `e2e/room.py later`, three times, with the disk at 200 MB a second | **failed**, all three, by the test's own: the memory was written before the program had written its GiB, there was room, and the machine was divided ([what was changed](#conditions)) |
| 22:09 to 22:25 | 13 | what the repair touches: `e2e/room.py`, `e2e/disk.py` `fast`, `slow`, `sudden` and `watch`, `e2e/divide.py` `plain`, `gone`, `removed`, `killed` and `no-room`, `e2e/helped.py captured`, `e2e/asked.py` `hard`, `grow` and `words` | passed, all of them ([`m40/after-left-over.txt`](evidence/m40/after-left-over.txt)) |
| 22:26 to 22:38 | 13 | `e2e/much.py`, 8 GiB, three times | **failed**, all three, with the gate open and nobody cut off. Once the disk was too slow from the start, twice the last point took 6.0 and 5.2 s. By virtax's log that was the pool waiting for the disk: once the first 9 GB were written, it took between 43 and 130 MB a second. Before the upgrade it was no faster: 50 to 214 ([`m40/much-disk.txt`](evidence/m40/much-disk.txt)) |
| 22:40 to 22:43 | 13 | `e2e/disk.py changes` and `e2e/room.py later` with a disk that is slow for long enough, each with a daemon it is to fail with | both **failed** as they were meant to: a point was left over, and virtax refused the daughter when the gate had been shut ([`m40/left-over-2.txt`](evidence/m40/left-over-2.txt)) |
| 22:43 to 22:50 | 13 | the same with the repair, `later` three times | `later` passed, all three. `changes` found nothing left over and the gate never shut, and then **ended with an error of its own**, as it had before the repair too |
| 20:06, 21:28, 21:54, 22:50 | 13 | what becomes of commands under `vx machine exec`, by scripts that are not in the repository | went through ([what came of it](divide.md#the-daughter-differs-from-the-mother-in-the-following-ways), [`m40/command.txt`](evidence/m40/command.txt)) |
| 22:53 to 22:57 | 13 | `e2e/disk.py changes` with that error repaired, first with the daemon before the repair and then with it | the first **failed** as it was meant to, the second passed: given up with the gate open, nothing left over, the program lives and nobody was cut off ([`m40/left-over-2.txt`](evidence/m40/left-over-2.txt)) |

<a id="v041"></a>
## Amoeba v0.4.1 with virtax 0.1.24: the released version

All on `amoeba-2`, 29 December 2026, at e1f7269. The daemon, the guest service and the eBPF programs of the tag v0.4.1 are the same as at that commit. The host was quiet by our rule in every run that gives a result below.

<a id="v041-pause"></a>
### v0.4.1: the pause

`python3 e2e/pause.py 20`, 23:28 to 23:32: 200 callers connected, 100 of them moving, 20 divisions ([`m42/pause.txt`](evidence/m42/pause.txt), and every step of each division in [`m44/steps.txt`](evidence/m44/steps.txt)).

| Milliseconds | p50 | p99 | worst |
|---|---|---|---|
| Silence of a caller that moves | 405 | 451 | 464 |
| Silence of a caller that stays | 50 | 81 | 84 |
| Silence when nothing divides | 15 | 34 | 35 |
| Gate shut | 390 | 436 | 436 |

With 2,000 callers the pause was not measured with virtax 0.1.24. The last such series is [with virtax 0.1.23](#v030-pause).

<a id="the-demo"></a>
### v0.4.1: the demo

`python3 demo/demo.py 2000 16`, which is what `make demo` runs: 2,000 players in 16 rooms. The machine divides by itself until there are 8. Three runs, 23:33 to 23:43 ([1](evidence/m42/demo-1.txt), [2](evidence/m42/demo-2.txt), [3](evidence/m42/demo-3.txt)).

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 13.5 | 12.9 | 14.7 |
| Ticks a second in the eight it became | 30.1 | 30.0 | 30.1 |
| Longest silence of any player | 1,832 ms | 1,723 ms | 2,045 ms |

No player was cut off, and no room was split. The silences are longer than those in the table of the pause, because that uses a small test server and not the game.

Demo runs with older code: [v0.4.0](#v040-demo) with virtax 0.1.24, [v0.3.0](#v030-demo) with 0.1.23, [v0.2.1](#v021-demo) with 0.1.21, and [v0.1.0](#v010-demo) with 0.1.21 on `amoeba`.

<a id="v041-rest"></a>
### v0.4.1: the rest

Until 30 December 2026 the rows about 1,000 divisions, here and in the older series below, said "800 connections and 726,118 short ones", as if 800 had stayed open throughout. They did not. In `e2e/soak.py` 800 callers are connected at a time, and each hangs up after 1 to 3 seconds and dials again.

| What | Result |
|---|---|
| 1,000 divisions and retirements, four families at once | 726,918 connections, 800 at a time and each open for 1 to 3 s: none lost, none hanging, no wrong answer. Gate shut p50 567 ms, p99 923, worst 1,020, and the longest silence of any caller was 1.2 s. No division was called off. The server's disk stopped twice, for 1.6 and 0.8 s (`make soak`, [`m42/soak.txt`](evidence/m42/soak.txt). The gate times of 987 of the 1,000 divisions, one by one: [`m44/gates.txt`](evidence/m44/gates.txt)) |
| Every test, `make e2e` | all 54 passed in one run ([`m42/list-3.txt`](evidence/m42/list-3.txt)). Three runs of the list with the same daemon failed before it, with 1, 5 and 22 tests, by faults of the tests or a slow disk: see [the runs](#v041-runs) |
| A member that hibernates while 320 play | no player was cut off. After the first machine had slept, the last players were back 69 and 84 s after it woke (`e2e/asked.py hibernated` and `hibernated 130`, [`m42/hibernated.txt`](evidence/m42/hibernated.txt), [`m42/hibernated-130.txt`](evidence/m42/hibernated-130.txt)) |

<a id="v041-runs"></a>
### Every run with the code of v0.4.1

All on `amoeba-2` with virtax 0.1.24, on 29 December and, where the row says so, on 30 December or on `amoeba`. The commits differ in tests, comments and documents only: the daemon, the guest service and the eBPF programs are those of the tag in all of them.

| When, UTC | What | Result |
|---|---|---|
| 00:13 to 01:09 | `make e2e`, 54 tests, at a0848ba, the branch `v041`, on a quiet server | 53 passed and **one failed**: `much`. virtax had not written 8 GiB after 120 s, the most that test allows, and the division was given up before any caller had to wait. No connection was cut off that should not be ([`m41/list-v041.txt`](evidence/m41/list-v041.txt)) |
| 18:01 to 18:04 | `e2e/disk.py sudden` with a disk that is slow for Amoeba's daemon from the start, so that it refuses: with the test as it was, and with the one that notices | the first **waited without end**, until we ended it after two minutes. The second **failed** as it should, with the reason, 7 seconds after the order. Six other places in the tests waited for a daughter in the same way and are repaired too. No time limit was changed ([`m42/refused.txt`](evidence/m42/refused.txt)) |
| 18:05 to 18:14 | how fast the disk is, before the whole list: one point of a machine with 8 GiB, twice | **too slow** for `much`, so the list was not begun and the server was put to sleep. virtax wrote at 84 MB a second, then at 50 to 67. A look like the daemon's had just found 561 to 2,507 ([`m42/disk.txt`](evidence/m42/disk.txt)) |
| 18:46 to 19:58 | the same in the third, fourth and fifth try, points of 3 and 8 GiB | **too slow** again, or not fast enough to begin: 8 GiB at 86, 73, 107 and 145 MB a second, 3 GiB at 198 to 432. The disk itself is not slow: a program of ours that writes past the page cache reached 580 to 810 at 19:45, also in pieces of 28 kB. While virtax writes, the disk is idle in most moments, and virtax's writers wait for the lock of the pool file. Memory that is slow at its first touch is not the reason either, or only a part of it. We have not found the cause. At 20:00 it was over: 1,031 for 3 GiB, and 260 for 8 at 20:03 ([`m42/disk.txt`](evidence/m42/disk.txt)) |
| 20:04 to 20:55 | `make e2e`, 54 tests, at 5f3388a, the branch `v041`, on a quiet server | 49 passed and **five failed**. `much` passed, its 9 GB written in 11.0 s. Two failed by a fault of the test: `disk sudden` missed a line in the daemon's journal, because following it began too late, and `asked late` retired a daughter before its last caller's connection was over. Three failed because the disk stood still for a second or two: in `divide no-room` and `asked flood` the division was refused at 19 and 17 MB a second, and in `asked grow` a newcomer waited 2.3 s at a gate, where the limit is 2, because virtax needed 1.6 s to write 33 kB. No connection was cut off that should not be. Both faults of the tests are repaired, and no limit was changed ([`m42/list-1.txt`](evidence/m42/list-1.txt)) |
| 21:02 to 21:33 | the same with both repaired, at 85322de | 32 passed and **22 failed**, all by one fault of a test. `divide frozen` copies the daemon's directory into a small file system, with all that was ever recorded of isolated daughters, and after two days of tests that was more than fits. The test ended without starting the daemon again, which it had stopped, and the 21 after it found none. Repaired, it passed with the same recordings there. No connection was cut off that should not be ([`m42/list-2.txt`](evidence/m42/list-2.txt)) |
| 21:40 to 22:36 | the same with that repaired, at e1f7269. The daemon is the same in all three lists of this evening | **passed, all 54 in one run** ([`m42/list-3.txt`](evidence/m42/list-3.txt)) |
| 22:37 to 22:52 | `e2e/asked.py hibernated` and `hibernated 130`, at e1f7269 | passed, both. No player was cut off. After the first machine had slept, the last players were back 69 and 84 s after it woke. Callers that dialed for a group of a member that slept were served or refused, as [`limits.md`](limits.md#virtax-and-the-server) says ([`m42/hibernated.txt`](evidence/m42/hibernated.txt), [`m42/hibernated-130.txt`](evidence/m42/hibernated-130.txt)) |
| 22:53 to 23:24 | `make soak`, at e1f7269 | passed. None of 1,000 divisions was called off, and of 726,918 connections, 800 at a time, none was lost. Gate shut 567 ms at p50, 923 at p99 and 1,020 at worst, and the longest silence of any caller was 1.2 s. The disk stopped twice, for 1.6 and 0.8 s ([`m42/soak.txt`](evidence/m42/soak.txt)) |
| 23:28 to 23:32 | `e2e/pause.py 20`, at e1f7269 | passed. Callers that moved were silent for 405 ms at p50 and 464 at worst, those that stayed for 50 and 84 ([`m42/pause.txt`](evidence/m42/pause.txt)) |
| 23:33 to 23:43 | `demo/demo.py 2000 16`, three times, at e1f7269 | passed, all three: from 13.5, 12.9 and 14.7 ticks a second in one machine to 30.1, 30.0 and 30.1 in eight, no player cut off, and the longest silence 1,832, 1,723 and 2,045 ms ([1](evidence/m42/demo-1.txt), [2](evidence/m42/demo-2.txt), [3](evidence/m42/demo-3.txt)) |
| 30 December, 06:33 to 06:59 | how fast the disk is, before the whole list | **too slow** at 06:35 and 06:42, so the list was not begun: 8 GiB at 104 and 142 MB a second, where 150 are needed. At 06:54 3 GiB were written at 65, a minute later at 824, and 8 GiB at 157. Then it began ([`m45/list.txt`](evidence/m45/list.txt)) |
| 30 December, 06:43 to 06:45 | "Run it" in the README, blocks 2, 4 and 5 word for word in an empty home directory, at 5163128 | **failed** in block 4: it dialed the echo server when virtax said that the machine runs, and the program did not listen yet. Of eight machines started the same way after it, one did that again ([`m45/first-run.txt`](evidence/m45/first-run.txt)) |
| 30 December, 06:47 to 06:48 | the same at 03af078, where the README waits until the server listens | passed |
| 30 December, 06:58 to 07:04 | "Run it", all five blocks, on `amoeba`, from which virtax, Amoeba and Rust had been taken off, at 03af078 | **failed** in block 3: an SSH connection broke while `virtax-install` wrote its settings. Its second run did not restart the control node, which so did not know the guest service. After a restart of `virtax-control` blocks 4 and 5 passed ([`m45/first-run.txt`](evidence/m45/first-run.txt)). In a try before it, a setting of git on that server fetched an old commit, which does not count |
| 30 December, 07:04 to 07:08 | the same from the beginning | **passed**, all five in one go, in 4 minutes and 26 seconds ([`m45/first-run.txt`](evidence/m45/first-run.txt)) |
| 30 December, 06:59 to 07:52 | `make e2e`, 54 tests, at 03af078, the branch `clean` after all tests had been reformatted, on a quiet server | 53 passed and **one failed**, `asked grow`: a newcomer waited 2.5 s at a gate, where the limit is 2. One of the seven gates was shut for 2,404 ms, and virtax needed 1,979 of them for a point with 21 MB. Its log says that it waited 1,947 ms for its pool file (`pool_wait_ms`). The same happened on 29 December. No connection was cut off that should not be ([`m45/list.txt`](evidence/m45/list.txt)) |
| 30 December, 07:53 to 07:57 | `asked grow` alone, three times, at 03af078 | passed, all three. A newcomer waited 739, 791 and 894 ms at most ([`m45/grow.txt`](evidence/m45/grow.txt)) |

<a id="v041-before"></a>
### On the way to v0.4.1

All on `amoeba` with virtax 0.1.24, on 28 December, while its host was often busy. These runs asked whether something works, not how fast it is, and most of them did not wait for a quiet host. They began with the finding that v0.4.0 loses the callers of a member that hibernates. The daemon is named in each row.

| When, UTC | What | Result |
|---|---|---|
| 11:28 to 11:30, 12:01 to 12:06 | `e2e/asked.py paused`, new, twice, with v0.4.0 | **failed**, both, by what the test asked for and not by what happened: first by a mistake in it, and then because every newcomer had to be served, also those that dial for a member that stands still ([`m39/paused.txt`](evidence/m39/paused.txt)) |
| 11:30 to 11:32, 12:12 to 12:19 | `e2e/asked.py hibernated`, new, twice, with v0.4.0. One start did not count, the host was busy | **failed**, both. **160 of 320 players were cut off** when a daughter hibernated, and then the first machine's hibernation ended the family ([`m39/hibernated-before.txt`](evidence/m39/hibernated-before.txt)) |
| 11:33 to 12:32 | `e2e/asked.py often`, new, six times, with v0.4.0 | **none counts**: twice the test had a mistake, four times the host was busy. The third had 32 good divisions behind it when it stopped |
| 12:36 to 12:48 | `e2e/asked.py hibernated` and `hibernated 130` with a daemon that keeps the member and its callers, and has it answer newcomers as soon as it is back | **failed**, both. No player was cut off, but newcomers were: 39 of 1,200 and 4 of 51, then 378 of 1,800. The second was ended by us halfway ([`m39/hibernated-between.txt`](evidence/m39/hibernated-between.txt)) |
| 12:42 to 12:47, 13:06 to 13:12, 13:47 to 13:52 | `e2e/asked.py paused` with three daemons after that | passed, all three ([`m39/paused.txt`](evidence/m39/paused.txt)) |
| 12:53 to 13:06 | `hibernated` and `hibernated 130` with a daemon that sends no newcomer to a member whose clock is too far back | **failed**, both, by two conditions of the test that asked too much. No player was cut off, and all newcomers of the other members were served ([`m39/hibernated.txt`](evidence/m39/hibernated.txt)) |
| 13:12 to 13:17, 14:03 to 14:28 | `e2e/asked.py late`, with v0.4.0 and the daemon after it in turn, three times each, and once before with the daemon after it alone | every call was served in all 32 divisions. With v0.4.0 **two of three failed** because the minute never turned when the test wanted it to. With the daemon after it **three of four failed**: in one division of each, 3, 1 and 2 packets were sent that were older than what their caller had received ([`m39/late.txt`](evidence/m39/late.txt)) |
| 13:17 to 13:19 | `e2e/asked.py turn` and `trouble` | passed, both ([`m39/rest.txt`](evidence/m39/rest.txt)) |
| 13:18 | `e2e/asked.py silent` | **failed**: it was started without the guest service it needs |
| 13:19 | `e2e/asked.py often` | **failed**: the disk wrote 19 MB a second, and the daemon refused to divide. The test now asks again ([`m39/rest.txt`](evidence/m39/rest.txt)) |
| 13:19 to 13:27 | `hibernated` again, with a test that knows what the runs of 12:53 showed | **failed**. 56 of 740 newcomers were served too late, the last 107 s after the wake, and 7 of 100 were refused wrongly: they were let in before the clock of the woken member was known. No player was cut off ([`m39/hibernated.txt`](evidence/m39/hibernated.txt)) |
| 13:34 to 13:39 | `hibernated` with a daemon that lets newcomers wait until that clock is known | passed ([`m39/hibernated.txt`](evidence/m39/hibernated.txt)) |
| 13:39 to 13:47 | `hibernated 130` with it | **failed**. 13 newcomers received nothing for 150 s: they had been passed on to the member in the last second before it slept. No player was cut off ([`m39/hibernated.txt`](evidence/m39/hibernated.txt)) |
| 13:53 to 14:03 | `e2e/asked.py often`: 50 divisions beside an older daughter | passed. The gate was shut 971 ms at p50 and 1,928 at worst, on a busy host. The first machine's clock was 444 ms behind the daughter's at the start and 440 at the end, so the difference does not add up ([`m39/rest.txt`](evidence/m39/rest.txt)) |
| 14:41 to 15:06 | `e2e/pause.py 20`, three times | **none counts**, the host was busy each time, nine tries in all |
| 15:07 to 15:34 | divisions like those of `asked late`, with every packet recorded, v0.4.0 and the daemon after it in turn, 14 each in two runs | went through. One old packet in 28 divisions, and that with v0.4.0. It has nothing to do with the newcomers ([`m39/old-packet.txt`](evidence/m39/old-packet.txt), and what it is stands in [`divide.md`](divide.md)) |
| 15:34 to 15:48 | `hibernated 130` and `hibernated` with a daemon that takes back callers that were passed on to a member that then slept | passed, both. No player was cut off, and every caller was served or refused ([`m39/hibernated.txt`](evidence/m39/hibernated.txt)) |
| 15:51 to 15:54 | `e2e/asked.py silent`, `e2e/helped.py silent` and `e2e/unreachable.py` with it, and with the guest service they need | passed, all three ([`m39/rest.txt`](evidence/m39/rest.txt)) |
| 15:56 to 16:51 | `make e2e`, 53 tests, at 0ea3600, the daemon with the whole repair. It did not wait for a quiet host | **2 of 53 failed** ([`m39/list-failed.txt`](evidence/m39/list-failed.txt)): `divide removed`, where 2 of 50 callers of a daughter that was removed on purpose were not told that it is gone, and `much`, where the numbers of one of four processes did not look as they should. No other connection was cut off |
| 16:52 | `divide removed` three times at once, v0.4.0 | **failed**, all three, and does not count: the three clean up after each other. In it two callers of a removed daughter were not told either ([`m39/two-of-53.txt`](evidence/m39/two-of-53.txt)) |
| 16:53 to 17:04 | `divide removed` beside two other tests, v0.4.0 and that daemon in turn, five times each | passed, all ten ([`m39/two-of-53.txt`](evidence/m39/two-of-53.txt)) |
| 17:04 to 17:12 | `much` twice | **failed**, both, because of the disk: one point was not ready 5 s after the gate was shut, and in the second 8 GiB were not written in 120 s. Both were called off, and no connection was cut off ([`m39/two-of-53.txt`](evidence/m39/two-of-53.txt)) |
| 17:13 to 17:19 | `much` with 512 MiB in each process, six times | passed five times and **failed once**, by a mistake of the test's own that explains the first one too ([`m39/two-of-53.txt`](evidence/m39/two-of-53.txt)) |

<a id="v040"></a>
## Amoeba v0.4.0 with virtax 0.1.24

All on `amoeba-2`, 28 and 29 December 2026. The daemon, the guest service and the eBPF programs of the tag v0.4.0 (1c94634) are the same as at 8330936. The first series was made at 130152f, before the last two repairs of the daemon.

<a id="v040-pause"></a>
### v0.4.0: the pause

`python3 e2e/pause.py 20`: 200 callers connected, 100 of them moving, 20 divisions.

| Milliseconds | 130152f, 28 December, 05:53 | 8330936, 28 December, 10:58 |
|---|---|---|
| Silence of a caller that moves | p50 411, p99 445, worst 459 | p50 416, p99 476, worst 482 |
| Silence of a caller that stays | p50 51, p99 78, worst 79 | p50 56, p99 82, worst 87 |
| Silence when nothing divides | p50 15, p99 31, worst 33 | p50 16, p99 22, worst 23 |
| Gate shut | p50 401, worst 432 | p50 405, worst 452 |
| Output | [`m36/first-pause.txt`](evidence/m36/first-pause.txt) | [`m36/pause.txt`](evidence/m36/pause.txt) |

<a id="v040-demo"></a>
### v0.4.0: the demo

`demo/demo.py 2000 16`: 2,000 players in 16 rooms, from 1 machine to 8. In none of these runs was a player cut off or a room split.

| Run | Code | Began | Ticks a second in one machine | In the eight it became | Longest silence of any player | Output |
|---|---|---|---|---|---|---|
| 1 | 130152f | 28 December, 05:57 | 13.6 | 30.1 | 1,701 ms | [`m36/first-demo-1.txt`](evidence/m36/first-demo-1.txt) |
| 2 | 130152f | 06:00 | 17.5 | 30.0 | 1,716 ms | [`m36/first-demo-2.txt`](evidence/m36/first-demo-2.txt) |
| 3 | 130152f | 06:02 | 15.8 | 30.0 | 2,134 ms | [`m36/first-demo-3.txt`](evidence/m36/first-demo-3.txt) |
| 4 | 8330936 | 11:02 | 12.5 | 30.0 | 2,332 ms | [`m36/demo-1.txt`](evidence/m36/demo-1.txt) |
| 5 | 8330936 | 11:05 | 11.7 | 30.1 | 2,325 ms | [`m36/demo-2.txt`](evidence/m36/demo-2.txt) |
| 6 | 8330936 | 11:07 | 12.5 | 30.2 | 2,236 ms | [`m36/demo-3.txt`](evidence/m36/demo-3.txt) |
| 7 | the tag v0.4.0 | 11:16 | 12.1 | 30.1 | 2,034 ms | [`m37/demo.txt`](evidence/m37/demo.txt) |
| 8 | f863432, the daemon of v0.4.0 | 29 December, 12:39 | 11.1 | 30.4 | 2,339 ms | [`m44/ticks-1.txt`](evidence/m44/ticks-1.txt) |
| 9 | f863432 | 12:43 | 11.2 | 30.4 | 2,295 ms | [`m44/ticks-2.txt`](evidence/m44/ticks-2.txt) |
| 10 | f863432 | 12:49 | 12.2 | 30.2 | 1,957 ms | [`m44/ticks-3.txt`](evidence/m44/ticks-3.txt) |

Runs 4 to 6 were the ones in the README of v0.4.0. Their silences are longer than those of runs 1 to 3 and of the [three with v0.4.1](#the-demo), and we do not know why. In them the gate was shut for 563 to 752 ms in the 21 divisions, about as long as [with 2,000 callers](#v030-pause) in the pause, so most of the silence is an overloaded game that catches up. These gate times were noted at the time and are not in the raw outputs. The host was quiet by our rule in all of these runs ([`m36`](evidence/m36)).

Fourteen more demos with virtax 0.1.24, made for a comparison before v0.4.0, are in [the runs on the way to it](#v040-before).

<a id="v040-rest"></a>
### v0.4.0: the rest

| What | Result |
|---|---|
| 1,000 divisions and retirements, four families at once, at 8330936 | 734,531 connections, 800 at a time and each open for 1 to 3 s: none lost, none hanging, no wrong answer. Gate shut p50 602 ms, p99 1,037, worst 1,247, and the longest silence of any caller was 1.3 s. No division was called off, and the disk never stood still ([`m36/soak.txt`](evidence/m36/soak.txt)). The series at 130152f is in [the runs](#v040-before) |
| Every test, `make e2e`, at 8330936 | all 53 passed in one run on a quiet server ([`m36/list.txt`](evidence/m36/list.txt)) |
| One world with 2,000 players, all in one room, from 1 machine to 4, one run from the tag | 16.7 ticks a second in one machine, 24.3 in two and 30.0 in four. The longest silence of any player was 2,785 ms (`e2e/one_world.py grow 2000 4`, [`m37/world.txt`](evidence/m37/world.txt)) |
| A Postgres that divides twice, one run from the tag | passed. The longest wait of a writer was 1,459 ms at p50, that of a reader 752 (`e2e/postgres.py follow 2`, [`m37/postgres.txt`](evidence/m37/postgres.txt)) |
| Four Minecraft worlds with 1,200 cows each and 24 players, 768 or 384 MiB of heap | **two of six runs failed**, both with 384 MiB, and 6 and 24 players were cut off ([`m38/heap.txt`](evidence/m38/heap.txt), [`minecraft.md`](minecraft.md#a-smaller-heap-does-not-help)) |

<a id="v040-runs"></a>
### Every run with the code of v0.4.0

All on `amoeba-2` with virtax 0.1.24. Runs of v0.4.0 on `amoeba`, beside newer daemons, are in [the runs on the way to v0.4.1](#v041-before).

| When, UTC | What | Result |
|---|---|---|
| 28 December, 08:47 to 09:35 | `make e2e`, 53 tests, at 8330936 | **stopped, does not count**. In the 52nd test the host kept 1.19 processors to itself for a minute, and 0.96 may be missing. The 51 before it had passed |
| 09:36 to 10:26 | the same, on a quiet server | **passed, all 53 in one run** ([`m36/list.txt`](evidence/m36/list.txt)) |
| 10:26 to 10:57 | `make soak`, at 8330936 | passed. None was called off, and of 734,531 connections, 800 at a time, none was lost. Gate shut 602 ms at p50, 1,037 at p99 and 1,247 at worst, and the longest silence of any caller was 1.3 s. virtax's disk never stood still ([`m36/soak.txt`](evidence/m36/soak.txt)) |
| 10:58 to 11:02 | `e2e/pause.py 20` | passed. Callers that moved were silent for 416 ms at p50 and 482 at worst, those that stayed for 56 and 87 ([`m36/pause.txt`](evidence/m36/pause.txt)) |
| 11:02 to 11:09 | `demo/demo.py 2000 16`, three times | passed, all three: from 12.5, 11.7 and 12.5 ticks a second in one machine to 30.0, 30.1 and 30.2 in eight, no player cut off, and the longest silence 2,332, 2,325 and 2,236 ms ([1](evidence/m36/demo-1.txt), [2](evidence/m36/demo-2.txt), [3](evidence/m36/demo-3.txt)) |
| 11:16 to 11:25 | from the tag, each once: `make demo`, four scenes of `demo/scenes.py`, `e2e/one_world.py grow 2000 4`, `e2e/postgres.py follow 2` | passed, all ([`m37`](evidence/m37)) |
| 11:29 to 12:34 | `e2e/minecraft.py ports 6 1200` with 768 or 384 MiB of heap, three times each in turn. Four starts did not begin: the disk was slow, 422 to 483 MB a second | 768: passed, all three. 384: **two of three failed**. In one a server ended itself after the division, and **6 players were cut off**. In the other all four did before there was one, and **all 24 were cut off** ([`m38/heap.txt`](evidence/m38/heap.txt)) |
| 12:35 to 12:40 | virtax alone: `e2e/stand.py 512 copy 1`, `e2e/stand.py 1024 disk 0 100` and `e2e/left.py 1` | went through, but the first ended with an error after its last measurement: the script removed a machine that had not stopped yet. That is repaired in it. After a point a program that uses 1 GiB needed 32 to 33 s to touch all of it, on a fast disk and on a slow one ([`m38/alone.txt`](evidence/m38/alone.txt)) |
| 29 December, 12:39 to 12:51 | `demo/demo.py 2000 16`, three times, at f863432, recorded for the video | passed, all three: runs 8 to 10 [above](#v040-demo) ([1](evidence/m44/ticks-1.txt), [2](evidence/m44/ticks-2.txt), [3](evidence/m44/ticks-3.txt)) |
| 13:44 to 14:49 | `make e2e`, 53 tests. The commit, 38f5d74, has three other scripts of the demo and nothing else | 51 passed and **two failed**, both on a slow disk. `much` was refused: 9,010 MB at 68 MB a second take 132 s, and 120 is the limit. In `disk sudden` the disk was slow before the test made it slow, 125 MB a second, so the division was refused at once, and the test **waited without end** for one of its steps. We ended that wait by hand after 10 minutes. It is a fault of the test. No connection was cut off that should not be ([`m41/list-v040.txt`](evidence/m41/list-v040.txt)) |

<a id="v040-before"></a>
### On the way to v0.4.0

The daemon changed between these runs, and **so do the server and the version of virtax: the second column names both**. Runs that belong together stand together, and both servers worked at the same time, so the order is not strictly that of time.

Two comparisons were made with a third command, `after_capture`, which came with v0.4.0 and lets a program go on as soon as its machine is copied. Both on `amoeba-2` with virtax 0.1.23, on 27 December, with the command and without it in turn:

| What | Result |
|---|---|
| One world while its first machine divides for the first time, 15:49 to 17:29 | 2,000 players, four runs each: those that stay were silent for 1.3 s instead of 2.1, those that move for 2.6 instead of 3.1, at p50. 400 players, five runs each: 0.3 instead of 0.9, and 1.5 instead of 1.6. The worst of all 24 runs with the command was 3.4 s, when a point was slow. One more series with 400 was stopped by hand and does not count ([`m31/world-waits.txt`](evidence/m31/world-waits.txt)) |
| The writers of a Postgres that divides, 17:29 to 17:46 | longest wait p50 1.4 s, worst 1.8 in 18 divisions, instead of 1.8 and 2.1 in 12 (`e2e/postgres.py follow 6` and `late 6`). One of the three runs without the command **ended with its first division**, which was called off: virtax's point took 4.9 s ([`m31/postgres-waits.txt`](evidence/m31/postgres-waits.txt)) |

27 December:

| When, UTC | Server, virtax | What | Result |
|---|---|---|---|
| 22:14 to 23:01 | `amoeba`, 0.1.24 | `make e2e`, 45 tests, on a host that was busy most of the time | 43 passed and **two failed**: `much` and `asked grow` ([`m34/list.txt`](evidence/m34/list.txt)). Each passed alone on the quiet server at 23:04 and 23:06. In `much` the first point took 104.8 s, and after 120 a division is called off ([`m34/again.txt`](evidence/m34/again.txt)) |
| 22:53, 23:02, 23:23 | `amoeba-2`, 0.1.23 | `e2e/minecraft.py ports 6 1200`. The times are the ends of the runs | **failed**, three times: the disk was slow, and Minecraft ended its own servers. In the second and the third run **all 24 players were cut off**. The first ended with an error of the test, which had no player left to ask ([`m30/watchdog.txt`](evidence/m30/watchdog.txt)) |
| 23:44 to 00:29 | `amoeba-2`, 0.1.23 | `e2e/minecraft.py ports 6 400`, `e2e/touch.py 256` and `e2e/watched.py 50 4000 3`, three times each | passed, all nine ([Minecraft](evidence/m34/minecraft-0123.txt), [watchers](evidence/m34/watched-0123.txt)) |
| 23:51, 23:55 | `amoeba`, 0.1.23 and 0.1.24 | `asked grow` after the way back, and after the way forth again | passed with 0.1.23. **Failed** with 0.1.24: a newcomer waited 2.8 s, and 2 is the limit. It was not checked whether the server was quiet ([`m34/way-back.txt`](evidence/m34/way-back.txt)) |

28 December:

| When, UTC | Server, virtax | What | Result |
|---|---|---|---|
| 00:00 to 01:25 | `amoeba`, 0.1.24 | what [an upgrade asks for](virtax-notes.md#before-an-upgrade) beside the list | passed, `asked grow` on the quiet server among them. The 1,000 divisions did not begin six times, and were **stopped** five times after 50 to 100: too much of the processors was missing ([`m34/rest.txt`](evidence/m34/rest.txt)) |
| 00:44 to 01:57 | `amoeba-2`, 0.1.24 | the same as at 23:44 with 0.1.23 | `touch.py` went through three times. Of four runs of Minecraft **one was called off**, because the disk had become slow. Of nine of `watched.py` **one failed**, narrowly: 29.0 ticks a second, where more than 29.1 is asked for ([Minecraft](evidence/m34/minecraft-0124.txt), [watchers](evidence/m34/watched-0124.txt)) |
| 02:01 to 02:21 | `amoeba-2`, 0.1.24 | `e2e/asked.py late` with the daemon as it was and as it is now, three times each in turn. One start did not begin: the disk was slow, 353 MB a second | **failed** three times as it was, by the test's purpose, and passed three times ([`m32/late.txt`](evidence/m32/late.txt)) |
| 02:26 to 03:25 | `amoeba-2`, 0.1.24 | `demo/demo.py 2000 16`, 14 times: without a third command in the code, with it and not asked for, and asked for. One start did not begin: 314 MB a second | passed, all 14 ([`m31/demo.txt`](evidence/m31/demo.txt)) |
| 03:29 to 03:41 | `amoeba-2`, 0.1.24 | `e2e/minecraft.py ports 6 400`, before Amoeba looked at the disk | **failed**: the disk was slow, all four servers ended themselves, and **all 24 players were cut off** ([`m35/ended.txt`](evidence/m35/ended.txt)) |
| 03:44 to 03:49 | `amoeba-2`, 0.1.24 | virtax alone: one point of a machine that works on 1 GiB, on the disk as it is and on one slowed to 100 MB a second, twice each | went through ([`m35/cause.txt`](evidence/m35/cause.txt)) |
| 03:56 to 04:57 | `amoeba-2`, 0.1.24 | `e2e/minecraft.py ports 6 1200` with three, one and no point ahead of the gate, and `point 6 1200`, on the disk as it is and on one slowed to 150 MB a second, once each. One start did not begin: 427 MB a second | six went through. On the slowed disk **one ended a server and cut off 6 players** (three points ahead), and **one was called off** (one point ahead) ([`m35/cause.txt`](evidence/m35/cause.txt)) |
| 03:59 to 04:07 | `amoeba`, 0.1.24 | `e2e/disk.py slow`, with the daemon as it was | **failed**, by the test's purpose: a program ended itself, and 40 connections with it, three times. The test itself had to be corrected in between: twice it did not notice that the program had ended ([`m35/before.txt`](evidence/m35/before.txt)) |
| 04:08 to 04:15 | `amoeba`, 0.1.24 | `e2e/disk.py` `slow`, `sudden`, `watch` and `fast`, with the daemon that looks at the disk | passed, all four ([`m35/disk.txt`](evidence/m35/disk.txt)) |
| 04:17 to 04:19 | `amoeba`, 0.1.24 | `make e2e` with the look at the disk, 49 tests | **stopped** after 8 tests, which had passed: 0.97 of 8 processors were missing, and 0.96 may be. Nine minutes later it did not begin, for the same reason |
| 04:28 to 05:18 | `amoeba`, 0.1.24 | `make e2e` with everything that is new, 52 tests, without waiting for a quiet server | 50 passed and **two failed**. In `disk sudden` **a program ended itself** in an ordinary division ([`m35/patience.txt`](evidence/m35/patience.txt)). `much` was refused: 9 GB at 109 MB a second is more than the new limit allows. The test has its own limit now |
| 04:59 to 05:21 | `amoeba-2`, 0.1.24 | `e2e/minecraft.py ports 6 1200` with the look at the disk: slowed before the order, slowed after the look, as it is | passed, all three, and no player was cut off ([`m35/minecraft.txt`](evidence/m35/minecraft.txt)) |
| 05:20 to 05:26 | `amoeba`, 0.1.24 | virtax alone: one point and two of a machine that works on 512 MiB, with a copy beside it and without, twice each. The first start broke off: the script had left out the copy's network | went through ([`m35/cause.txt`](evidence/m35/cause.txt)) |
| 05:29 to 05:34 | `amoeba`, 0.1.24 | `e2e/disk.py` `fast` and `sudden` again, with the default limit of 10 s | **failed**, both: **three programs ended themselves** in two ordinary divisions, in which the disk took 6.2 and 3.9 s ([`m35/patience.txt`](evidence/m35/patience.txt)) |
| 05:35 to 05:37 | `amoeba`, 0.1.24 | `e2e/disk.py sudden` with the limit that an operator of that program would set, 3 s | no program ended itself, but the test **failed**: it wanted a division within three tries, and virtax needed more than 3 s each time ([`m35/patience.txt`](evidence/m35/patience.txt)) |
| 05:41 to 05:48 | `amoeba`, 0.1.24 | virtax alone: how fast it writes a second point, and whether a look at the disk right before tells | went through, nine rounds. It does not ([`m35/patience.txt`](evidence/m35/patience.txt)) |
| 05:49 to 06:02 | `amoeba`, 0.1.24 | `e2e/disk.py`: `fast` three times, `sudden` twice, `slow` and `watch` once, with that limit | passed, all seven ([`m35/patience.txt`](evidence/m35/patience.txt)) |
| 05:22 to 05:53 | `amoeba-2`, 0.1.24 | `make soak`: 1,000 divisions and retirements, at 130152f | passed. None was called off, and of 735,037 connections, 800 at a time, none was lost. Gate shut 589 ms at p50, 976 at p99 and 2,386 at worst, and the longest silence of any caller was 2.4 s. virtax's disk stood still once, for 2.9 s ([`m36/first-soak.txt`](evidence/m36/first-soak.txt)) |
| 05:53 to 05:57 | `amoeba-2`, 0.1.24 | `e2e/pause.py 20`, at 130152f | passed. Callers that moved were silent for 411 ms at p50 and 459 at worst, those that stayed for 51 and 79 ([`m36/first-pause.txt`](evidence/m36/first-pause.txt)) |
| 05:57 to 06:05 | `amoeba-2`, 0.1.24 | `demo/demo.py 2000 16`, three times, at 130152f | passed, all three: from 13.6, 17.5 and 15.8 ticks a second in one machine to 30 in eight, no player cut off, and the longest silence 1,701, 1,716 and 2,134 ms ([1](evidence/m36/first-demo-1.txt), [2](evidence/m36/first-demo-2.txt), [3](evidence/m36/first-demo-3.txt)) |
| 06:07 to 06:55 | `amoeba-2`, 0.1.24 | `make e2e`, 52 tests, at 7921947, on a quiet server | 50 passed and **two failed**. `divide stalled`: a division was refused because of the disk, and the disk was not slow, virtax had not begun yet. `asked late`: the last newcomer behind a gate was served 199 ms after it could have been, and 195 is the limit. Most likely that was the test's own program, see 06:59. No connection was cut off that should not be ([`m36/list-failed.txt`](evidence/m36/list-failed.txt)) |
| 07:05 to 07:08 | `amoeba-2`, 0.1.24 | `e2e/divide.py stalled` alone, three times, with the same daemon | passed, all three. virtax puts a machine off only now and then in this test |
| 07:09 to 07:28 | `amoeba-2`, 0.1.24 | `e2e/divide.py waits`, new, in which virtax does so every time, with the same daemon | **failed**, four times out of four, by the test's purpose. In the first two the test itself also looked for virtax's message in the wrong way ([`m36/waits.txt`](evidence/m36/waits.txt)) |
| 07:29 to 07:31 | `amoeba-2`, 0.1.24 | the same test, three times, with a daemon that judges the disk only from when virtax has begun | passed, all three |
| 07:31 to 07:37 | `amoeba-2`, 0.1.24 | `e2e/divide.py stalled` with that daemon, five times | passed four times and **failed once**: virtax did not begin with a point for 20 seconds, and the daemon did not wait longer |
| 07:54 to 07:57 | `amoeba-2`, 0.1.24 | virtax alone: points removed while they were being taken, three rounds with eight machines | went through. The next point took 20 to 28 seconds in 7 of 24 cases |
| 07:57 | `amoeba-2`, 0.1.24 | `divide.py waits` with a longer wait, 30 seconds, and the same daemon | **failed**, which is what the longer wait is for |
| 07:58 to 08:01 | `amoeba-2`, 0.1.24 | the same with a daemon that waits up to two minutes, as v0.3.0 did, twice | passed, both ([`m36/waits.txt`](evidence/m36/waits.txt), for all six rows from 07:09 on) |
| 08:08 to 08:12 | `amoeba-2`, 0.1.24 | `e2e/divide.py stalled` with the same daemon, four times | passed, all four |
| 06:59 to 08:18 | `amoeba-2`, 0.1.24 | the newcomers of `asked late` in 51 divisions, most of them in fresh families, with what each packet did. Two starts did not count, because processors were missing | went through. In three of them the last one was served 136 to 202 ms late, and it was the test's own program that stood still ([`m36/late.txt`](evidence/m36/late.txt), also for the four rows below) |
| 08:18 to 08:26 | `amoeba-2`, 0.1.24 | the same in turn, eight times each, with the memory of the callers' machine never used before and used once | went through. The program stood still four to eight times a run, or at most once |
| 08:26 to 08:30 | `amoeba-2`, 0.1.24 | `e2e/asked.py late` with that memory used once, and an older daemon whose newcomers wait too long, twice | **failed**, both, by the test's purpose |
| 08:30 to 08:37 | `amoeba-2`, 0.1.24 | the same with the daemon as it is, four times | passed three times and **failed once**. The newcomers were in time in all eight divisions, 42 to 72 ms, but in one the minute did not turn when the test wanted it to |
| 08:39 to 08:45 | `amoeba-2`, 0.1.24 | the same, with a division that is made again when it missed that minute, three times | passed, all three. None had to be made again |

<a id="v030"></a>
## Amoeba v0.3.0 with virtax 0.1.23

All on `amoeba-2`, 27 December 2026. The results were measured before the tag: at 96ef236, and one world at ad6a584. Three changes to the daemon and the guest service came between 96ef236 and the tag: `--stateful`, one world in several machines, and the repair of the fault that `asked grow` showed at 14:52. The whole list of tests passed with the code of the tag. The server had not slept since virtax was started on it. That matters: [once it has](virtax-notes.md#found-on-the-way), more of the points take half a second longer.

<a id="v030-pause"></a>
### v0.3.0: the pause

| | 200 callers connected, 100 moving, 20 divisions | 2,000 connected, 1,000 moving, 6 divisions |
|---|---|---|
| Silence of a caller that moves | p50 414 ms, p99 456, worst 460 | p50 939 ms, p99 1,245, worst 1,258 |
| Silence of a caller that stays | p50 55 ms, p99 109, worst 111 | p50 413 ms, p99 715, worst 756 |
| Silence when nothing divides | p50 16 ms, p99 29, worst 29 | p50 119 ms, p99 225, worst 230 |
| Gate shut | p50 401 ms, worst 443 | p50 650 ms, worst 677, and 653 and 721 in the other run |
| Command and output | `python3 e2e/pause.py 20`, [`m25/pause-200.txt`](evidence/m25/pause-200.txt) | `python3 e2e/pause.py 6 2000`, the slower of two runs, [`m25/pause-2000.txt`](evidence/m25/pause-2000.txt) |

2,000 callers that send requests without a pause are more than the machine's one processor keeps up with, so callers that stay wait long too.

<a id="v030-demo"></a>
### v0.3.0: the demo

`make demo`: 2,000 players in 16 rooms, from 1 machine to 8 by itself ([`m25/demo.txt`](evidence/m25/demo.txt)).

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 12.3 | 12.6 | 15.5 |
| Ticks a second in the eight it became | 30.0 | 30.1 | 30.1 |
| Longest silence of any player | 1,854 ms | 1,730 ms | 1,671 ms |

No player was cut off, and no room was split. The longest silence is longer than the 1,258 ms above, which were measured with a small test server and not with the game.

<a id="v030-rest"></a>
### v0.3.0: the rest

| What | Result |
|---|---|
| 1,000 divisions and retirements, four families at once | 723,202 connections, 800 at a time and each open for 1 to 3 s: none lost, none hanging, no wrong answer. Gate shut p50 567 ms, p99 1,000, worst 1,738, and the longest silence of any caller was 1.9 s. No division was called off. The server's disk stopped once, for 1.3 s (`make soak`, [`m25/soak.txt`](evidence/m25/soak.txt)) |
| Callers from outside: a runner of GitHub Actions, over the internet and raw TCP forwards | 100 connections, three divisions: none lost, none hanging, no wrong byte, longest silence 445 ms. All 100 begin with the same sequence numbers at both ends, both ways. So nothing in between ended TCP, and it was the callers' own connections that were divided (`e2e/outside.py`, the workflow `outside`, [`m25/outside.txt`](evidence/m25/outside.txt)) |
| Sixteen rooms behind one port, with callers from outside the same way, that join while the machine divides three times | 320 players and at most 9,801 packets a second: longest silence 0.66 s. 1,060 and 14,198, which is more than the server lets out: 12.0 s. In both no room was split, no player was lost, and every short call into the machine beside them was served. [`pause.md`](pause.md#rooms-with-callers-from-outside) has the table (`e2e/outside.py rooms`, [`m25/outside-rooms.txt`](evidence/m25/outside-rooms.txt)) |
| Rooms behind one port, from 1 machine to 8 while 480 players join, three times in a row | no room was split, and no player was lost. Newcomers waited for 884, 828 and 863 ms at most (`e2e/asked.py grow`, [`m25/asked-grow.txt`](evidence/m25/asked-grow.txt)) |
| A Postgres with 8 writers and 40 readers, set up for it | 48 divisions, in each of which 20 readers moved: no connection was lost, and both halves had the same rows afterwards. 2,372 reads a second in one half and 4,320 in two, in the middle one of three runs. The copy was 3 ms behind at p50 and 1.4 s at worst. A writer waited 3.4 s at worst, and a reader 1.9 ([`postgres.md`](postgres.md#numbers), `e2e/postgres.py`, `m25/postgres-*.txt`) |
| One room with 50 players and 4,000 watchers, in a program that helps | 22.5 ticks a second in one machine and 29.9 in the four it became, in the middle one of three runs, all of which passed. No connection was lost. The longest silence of a watcher was 3.4 s, and of a player 0.9 s ([`watchers.md`](watchers.md#what-was-tried), `e2e/watched.py 50 4000 3`, [`m25/watched.txt`](evidence/m25/watched.txt)) |
| One world with 2,000 players, all in one room, in a program that helps | 17.9, 18.2 and 19.7 ticks a second in one machine, 29.4, 29.9 and 29.3 in the two it became, 30 in four and in eight. No player was lost, and all were sent the same world in the same tick. The longest it stood still for any player: 2.8, 4.1 and 3.4 s. [`one-world.md`](one-world.md) has the table (`e2e/one_world.py grow`, [`m27/grow.txt`](evidence/m27/grow.txt)) |

One world and Postgres were also measured with virtax 0.1.23 with and without the third command, which came with v0.4.0: see [on the way to v0.4.0](#v040-before).

<a id="v030-runs"></a>
### Every run on the way to v0.3.0

All with virtax 0.1.23, on 27 December, and on `amoeba-2` unless the first column says `amoeba`.

| When, UTC | What | Result |
|---|---|---|
| 10:12, 10:16 | `e2e/pause.py 20` and `6 2000`, before the new release had raised its rules | went through: [what the release changed](pause.md#with-virtax-0123) |
| 10:32 to 11:07 | `e2e/watched.py 50 4000 3`, ten times, in turn with a daemon that was [dropped](watchers.md#why-watchers-wait-so-long) | nine passed. One **failed**, with that other daemon, narrowly: 29.1 ticks a second at the median, where the test wants more than 29.1 ([`m25/watched-told-earlier.txt`](evidence/m25/watched-told-earlier.txt)) |
| 11:07 to 11:40, on `amoeba` | every test, at 96ef236, without waiting for a quiet host | **three failed**. In `rooms grow` a newcomer waited 2,786 ms at a gate, and 2,000 is the limit: the host kept much of the processors to itself. `divide no-room` failed by a fault of the test, whose callers had hung up before the division. In `asked grow` the seventh division was called off, because the server's disk had stood still. No connection was lost ([`m25/rules12.txt`](evidence/m25/rules12.txt)) |
| 11:41 to 11:48, on `amoeba` | those three again, at b330045: the test repaired, the daemon the same | `rooms grow` and `divide no-room` passed. `asked grow` passed twice and **failed** the third time: a newcomer waited 2,961 ms, and right after it 30% of the processors were missing. No connection was lost ([`m25/rules12.txt`](evidence/m25/rules12.txt)) |
| 11:10, 11:12 | `e2e/watched.py 50 4000 3`, final code. The first run of the three was at 10:32 | passed, twice |
| 11:14, 11:17, 11:19 | `make demo` | passed, three times |
| 11:22, 11:28 | `e2e/postgres.py follow`, each time two side by side | passed |
| 11:34, 11:35, 11:37 | `e2e/postgres.py rates` | passed, three times |
| 11:38 | `make soak` | passed, none of 1,000 divisions called off |
| 11:50 to 11:56, on `amoeba` | `e2e/one_world.py grow 1000 4`, and `grow` with 2,000 players, on a host that became busier: 30% of the processors were missing at 11:49, and 54% at 11:55 | the first passed, from 23.2 ticks a second in one machine to 29.7 in four. The second **failed**: 22.9 in one machine and 17.7 in eight, so the world did not get faster. No player was lost ([`m27/busy.txt`](evidence/m27/busy.txt)) |
| 12:09, 12:14, 12:19 | `e2e/pause.py 20`, then `6 2000` twice, with the release's own rules | went through: [both tables](pause.md#with-virtax-0123) |
| 12:16, 12:18 | `e2e/watched.py 50 4000 3` as it was before it counted every silence | passed, twice ([what that shows](watchers.md#what-was-tried)) |
| 12:21, 12:23, 12:24 | `e2e/asked.py grow` | passed, three times in a row. A newcomer waited 884 ms at a gate at most ([`m25/asked-grow.txt`](evidence/m25/asked-grow.txt)). On `amoeba` it had failed twice that day, [once by the disk and once while the host was busy](evidence/m25/rules12.txt) |
| 12:26, 12:28, 12:30 | `e2e/one_world.py grow`, before the world stood still in a division | passed, three times ([`m27/grow-before.txt`](evidence/m27/grow-before.txt)) |
| 12:56, on `amoeba` | `e2e/one_world.py trouble`, the other test of the same program, in a list of every test | **failed**: 200 players were sent another world than the rest for 23 ticks, right after the first division. That is a fault of the example program, whose copy played on by itself until it knew that it is a copy, and not of the daemon. Repaired since ([why](one-world.md#what-was-tried), [`m27/apart.txt`](evidence/m27/apart.txt)). The list ended there, two tests before its end ([`m25/rules12.txt`](evidence/m25/rules12.txt)) |
| 12:33 | the workflow `outside`, 100 connections | passed ([`m25/outside.txt`](evidence/m25/outside.txt)) |
| 12:36 | the same with rooms, 320 players | passed ([`m25/outside-rooms.txt`](evidence/m25/outside-rooms.txt)) |
| 12:46 | the same, 1,060 players | **cut short by us**: our script against forgotten servers ended it after 7 minutes, when three divisions had gone through |
| 12:58 | the same, 1,060 players | passed: no player was lost. The server's way out was full |
| 13:26, 13:29, 13:31 | `e2e/one_world.py grow` | passed, three times ([`m27/grow.txt`](evidence/m27/grow.txt)) |
| 13:38, on `amoeba` | `make e2e`, all 43 tests | **failed** at the ninth, `asked words`, and stopped there: the lost bytes of a caller were repeated after 420 ms, and 400 is the limit. The probable cause is the server's busy host, which kept about half of the processors' time to itself. **That is not proven** ([`m29/busy.txt`](evidence/m29/busy.txt)) |
| 13:54 to 14:34, on `amoeba` | the 31 tests that were not reached, each whatever the others did, and `asked words` three times more | 28 of the 31 passed, and `asked words` all three times. **Three failed**: in `asked grow` a newcomer waited 2.9 s at a gate, in `watched` the callers received 25.3 ticks a second instead of 29.1, both probably for the same reason, **not proven** either. `asked before` counted 1,699 closed connections and wanted 1,700, but no more had been made: a fault of the test ([`m29/rest.txt`](evidence/m29/rest.txt)). Repaired since: it makes exactly 1,700 calls and compares, and fails when the machine forgets one ([`m29/before.txt`](evidence/m29/before.txt)) |
| 14:52 to 15:36 | `make e2e` with the tests repaired, all 43 | 41 passed and **two failed**, with 0.00 of 16 processors missing. In `asked grow` one of 480 newcomers was reset: **a fault of ours**, since proven with a test that fails without the repair ([`m29/turn.txt`](evidence/m29/turn.txt)). `divide no-room` asked virtax for a machine of 22 GiB when the server had less free, so it did not get as far as our code ([`m29/no-room.txt`](evidence/m29/no-room.txt)). The whole run is in [`m29/e2e-1452.txt`](evidence/m29/e2e-1452.txt) |
| 19:38, on `amoeba` | the same with that fault repaired, 44 tests | **stopped** after a minute and a half: 1.25 of 8 processors were missing |
| 19:42 to 20:18 | the same, all 44 | 43 passed and **one failed**, with 0.01 of 16 processors missing. In `asked grow` a newcomer waited 2.1 s at a gate, and 2 is the limit ([`m29/e2e-1942.txt`](evidence/m29/e2e-1942.txt)). Two of its seven copies took 0.6 and 0.8 seconds instead of 0.05. **That is the server's memory**: some of it is slow at the first touch, above all after boxd has put the server to sleep, as we do to save money ([`m29/slow-points.txt`](evidence/m29/slow-points.txt)) |
| 20:55 to 21:31 | the same again, all 44, after all the server's memory had been read once | 43 passed, `asked grow` among them, and **one failed**, with 0.01 of 16 processors missing: `one-port two` ([`m29/e2e-2055.txt`](evidence/m29/e2e-2055.txt)). **A fault of the test**: it read the members' clocks in steps of 64 ms, and took the wrong one of two that were closer than that ([`m29/tie.txt`](evidence/m29/tie.txt)) |
| 21:44 to 22:20 | the same with that test repaired, all 44 | **passed, all 44**, with 0.00 of 16 processors missing ([`m29/e2e-2144.txt`](evidence/m29/e2e-2144.txt)). This is what v0.3.0 is tagged on. All memory in use was read once before it, because some of it is slow at the first touch, and that had made `asked grow` fail at 19:42. This is about the server and not about what is tested, but a repetition without that reading may show the same failure. The reading did not even help for the whole run: 25 of its 252 points were slow all the same. None of them was in `asked grow`, where a newcomer waited 1.1 s at most |

<a id="v021"></a>
## Amoeba v0.2.1 with virtax 0.1.21

All on `amoeba-2`, 27 December 2026, because the host of `amoeba` was busy ([`pause.md`](pause.md#what-is-left)). The daemon, the guest service and the eBPF programs of v0.2.0 and v0.2.1 are the same.

<a id="v021-pause"></a>
### v0.2.1: the pause

| | 200 callers connected, 100 moving, 20 divisions | 2,000 connected, 1,000 moving, 6 divisions |
|---|---|---|
| Silence of a caller that moves | p50 417 ms, p99 488, worst 491 | p50 842 ms, p99 991, worst 1,021 |
| Silence of a caller that stays | p50 48 ms, p99 105, worst 106 | p50 351 ms, p99 513, worst 533 |
| Silence when nothing divides | p50 17 ms, p99 51, worst 51 | p50 93 ms, p99 160, worst 162 |
| Gate shut | p50 399 ms, worst 459 | p50 593 ms, worst 614 |
| Command and output | `e2e/pause.py 20`, the second of two runs, [`m21/pause-200.txt`](evidence/m21/pause-200.txt) | `e2e/pause.py 6 2000`, [`m21/pause-2000.txt`](evidence/m21/pause-2000.txt) |

2,000 callers that send requests without a pause are more than the machine's one processor keeps up with, so callers that stay wait long too. Both runs with 200, and the older code measured in turn with them, are in [`pause.md`](pause.md#with-virtax-0121-older-and-newer-code-in-turn).

<a id="v021-demo"></a>
### v0.2.1: the demo

`make demo`: 2,000 players in 16 rooms, from 1 machine to 8 by itself ([`m21/demo.txt`](evidence/m21/demo.txt)).

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 12.7 | 13.6 | 16.4 |
| Ticks a second in the eight it became | 30.5 | 30.1 | 30.0 |
| Longest silence of any player | 1,638 ms | 1,756 ms | 1,629 ms |

No player was cut off, and no room was split. The longest silence is longer than the 1,021 ms above, which were measured with a small test server and not with the game.

<a id="v021-rest"></a>
### v0.2.1: the rest

| What | Result |
|---|---|
| 1,000 divisions and retirements, four families at once | 727,819 connections, 800 at a time and each open for 1 to 3 s: none lost, none hanging, no wrong answer. Gate shut p50 565 ms, p99 920, worst 1,077, and the longest silence of any caller was 1.1 s. No division was called off. The server's disk stopped once, for 2.1 s, and no gate had to wait for all of it (`make soak`, [`m21/soak.txt`](evidence/m21/soak.txt)) |
| Callers from outside: a runner of GitHub Actions, over the internet and raw TCP forwards | 100 connections, three divisions: none lost, none hanging, no wrong byte, longest silence 525 ms, gates shut for 356, 370 and 367 ms. All 100 begin with the same sequence numbers at both ends, both ways. So nothing in between ended TCP, and it was the callers' own connections that were divided (`e2e/outside.py`, the workflow `outside`, [`m21/outside.txt`](evidence/m21/outside.txt)) |
| Sixteen rooms behind one port, with callers from outside the same way, that join while the machine divides three times | 240 players and at most 7,405 packets a second: longest silence 0.73 s. 320 and 9,844: 0.56 s. 1,060 and 14,667, which is more than the server lets out: 15.8 s. In all three no room was split, no player was lost, and all short calls beside them were served. [`pause.md`](pause.md#rooms-with-callers-from-outside) has the table (`e2e/outside.py rooms`, [`m21/outside-rooms.txt`](evidence/m21/outside-rooms.txt)) |
| Rooms behind one port, from 1 machine to 8 while 480 players join, three times in a row | no room was split, and no player was lost. Newcomers waited for 1,034, 1,025 and 926 ms at most (`e2e/asked.py grow`, [`m21/asked-grow.txt`](evidence/m21/asked-grow.txt)). On `amoeba`, on a busy evening, it had **failed** once: they waited for 3,062 ms, and the test allows 2,000 ([`m20/e2e-again.txt`](evidence/m20/e2e-again.txt)) |
| A Postgres with 8 writers and 40 readers, set up for it | 48 divisions, in each of which 20 readers moved: no connection was lost, and both halves had the same rows afterwards. 2,384 reads a second in one half and 4,229 in two, in the middle one of three runs. The copy was 3 ms behind at p50 and 681 at worst. A writer waited 2.6 s at worst, except for one moment in which the server's disk stood still: then it was 8.0 s ([`postgres.md`](postgres.md#numbers), `e2e/postgres.py`, `m22/postgres-*.txt`) |
| One room with 50 players and 4,000 watchers, in a program that helps | 21.7 ticks a second in one machine and 30.0 in the four it became, in the middle one of three runs. No connection was lost. The longest silence of a watcher was 3.3 s, and of a player 0.5 s. One of the three **failed**: it had 29.1, and the test wants more than that ([`watchers.md`](watchers.md#what-was-tried), `e2e/watched.py 50 4000 3`, [`m22/watched-half.txt`](evidence/m22/watched-half.txt)) |
| virtax's own Move between the two servers, 20 times, with 100 callers | no caller was lost, none hung, and none received a wrong byte. Longest silence of a caller p50 164 ms, p99 238, worst 441. The machine was held still for 68 ms at p50, 73 at worst, by virtax's own journal ([`move.md`](move.md), `e2e/servers.py move 20 100`, [`m23/move.txt`](evidence/m23/move.txt)) |

<a id="v021-runs"></a>
### Every run with the code of v0.2.1

All with virtax 0.1.21. **The second column names the server.**

| When, UTC | Server | What | Result |
|---|---|---|---|
| 26 December, 23:47 | `amoeba` | `e2e/pause.py 6 2000` | went through. Slower than ever: callers that moved were silent for 967 ms at p50, 1,349 at worst |
| 23:49 | `amoeba` | `e2e/pause.py 20` | went through. Slower too: 491 and 676 |
| 23:53 | `amoeba` | `make demo` | **stopped** by hand after three divisions: about half of the processors was missing. No player was lost until then, longest silence 6.5 s |
| 27 December, 00:46 | `amoeba` | `e2e/pause.py 20`, older code | **stopped** after 5 of 20 divisions |
| 01:40 | `amoeba` | the same | **stopped** after 13 of 20 |
| 02:31 to 02:51 | `amoeba-2` | `e2e/pause.py 20` four times and `6 2000` twice, older code and final code in turn | went through: [both tables](pause.md#with-virtax-0121-older-and-newer-code-in-turn) |
| 02:53, 02:55, 02:58 | `amoeba-2` | `make demo` | passed, three times |
| 03:01, 03:02, 03:03 | `amoeba-2` | `e2e/asked.py grow` | passed, three times |
| 03:05 | `amoeba-2` | `make soak` | passed |
| 03:38 | `amoeba-2` | `e2e/outside.py 100`, callers from outside | passed |
| 03:41 | `amoeba-2` | `e2e/outside.py rooms 80 160`, callers from outside | passed |
| 03:50 | `amoeba-2` | the same with `96 224` | passed |
| 03:59 | `amoeba-2` | the same with `320 740`, above what the server lets out | passed, with long silences |
| 04:41, 04:42 | `amoeba-2` | `e2e/postgres.py follow` and `rates` | **failed**: with Docker running on the server, virtax's machines reached nothing outside, and Postgres' image fetches PgBouncer from there ([`m22/postgres-no-network.txt`](evidence/m22/postgres-no-network.txt)) |
| 04:44 | `amoeba-2` | `e2e/postgres.py follow` twice side by side | passed, with one wait of 8.0 s |
| 04:51 to 04:55 | `amoeba-2` | `e2e/postgres.py rates` | passed, three times |
| 04:56 to 05:02 | `amoeba-2` | `e2e/watched.py 50 4000 3`, the watchers with 4 processors | the first passed, two **failed**: the watchers could not follow ([why](watchers.md#what-got-worse-and-why), [`m22/watched.txt`](evidence/m22/watched.txt)) |
| 05:02 | `amoeba-2` | `e2e/postgres.py follow` twice side by side, with `e2e/freeze.py` | passed |
| 05:03 to 05:15 | `amoeba` | `e2e/watched.py 50 4000 3`, the final code three times and the code of 26 December twice | passed, five times ([`m22/watched-amoeba.txt`](evidence/m22/watched-amoeba.txt)) |
| 05:10, 05:12, 05:14 | `amoeba-2` | the same with the watchers on half of the processors | passed, **failed** narrowly, passed ([`m22/watched-half.txt`](evidence/m22/watched-half.txt)) |

The runs on `amoeba` from 23:47 to 01:40 are in [`m21/busy.txt`](evidence/m21/busy.txt). The tests of the same code, `make check`, `make decide` and `e2e/all.sh`, are in [`m20`](evidence/README.md), with those that failed first. The soak **failed** on `amoeba` on the evening of 26 December, with older code: 22 of 1,000 divisions were called off, and no connection was lost ([`m19/soak-busy-host.txt`](evidence/m19/soak-busy-host.txt), [`pause.md`](pause.md#what-is-left)).

<a id="v010"></a>
## Amoeba v0.1.0 to v0.2.0 with virtax 0.1.21

All on `amoeba`, 26 December 2026, with the code of that day. `m12` is the code of v0.1.0, `m8` is older, and `m13` to `m17` are on the way to v0.2.0. The files are under `docs/evidence/`. These runs came before the rule for a quiet host.

<a id="v010-pause"></a>
### v0.1.0: the pause

| | 200 callers connected, 100 moving, 20 divisions | 2,000 connected, 1,000 moving, 6 divisions |
|---|---|---|
| Silence of a caller that moves | p50 378 ms, p99 416, worst 418 | p50 851 ms, p99 990, worst 1,028 |
| Silence of a caller that stays | p50 49 ms, p99 65, worst 66 | p50 363 ms, p99 551, worst 568 |
| Silence when nothing divides | p50 14 ms, p99 27, worst 27 | p50 107 ms, p99 151, worst 205 |
| Gate shut | p50 362 ms, worst 399 | p50 594 ms, worst 607 |
| Command and output | `e2e/pause.py 20`, `m12/pause-200.txt` | `e2e/pause.py 6 2000`, `m12/pause-2000.txt` |

Series differ, mostly in the tail. Three earlier ones had 433, 449 and 569 ms at worst for callers that move with 200 connected, and 1,017, 1,029 and 1,075 with 2,000 (`m12/pause-with-open.txt`, `m10/pause.txt`, `m11/pause.txt`, `m12/pause-2000-earlier.txt`, `m7/2000-callers.txt`). The 569 are one of 20 divisions, in which virtax took 488 ms to start the machine instead of 276.

<a id="v010-rest"></a>
### v0.1.0 to v0.2.0: the rest

| What | Result |
|---|---|
| 1,000 divisions and retirements, four families at once | 749,800 connections, 800 at a time and each open for 1 to 3 s: none lost, none hanging, no wrong answer. Gate shut p50 687 ms, p99 1,359, worst 2,210, and the longest silence of any caller was 7.2 s. **One division was called off** after 5 s, while the server's disk stood still, and `make soak` counted that as a **failure** then. Since, up to 1 in 100 may be called off, and the number is always printed (`make soak`, [`m12/soak.txt`](evidence/m12/soak.txt)) |
| The game, from 1 machine to 8 | 2,000 players, none cut off, in each of three runs with one room (`m8/demo.txt`) and three with 16, none of which was split (`make demo`, `m12/demo.txt`). The longest silence of any player in those three was 2,021, 1,702 and 1,731 ms. That is longer than the 1,028 above, which were measured with a small test server and not with the game |
| Eight rooms, from 1 machine to 8 while 480 players join | no tick in which a room was not whole. Gate shut 456 to 540 ms (`e2e/rooms.py grow`, `m12/e2e.txt`) |
| Callers from outside: a runner of GitHub Actions, over the internet and raw TCP forwards | 100 connections, three divisions: none lost, none hanging, no wrong byte, longest silence 717 ms. An earlier run of that day had 450 ms. All 100 begin with the same sequence numbers at both ends, both ways. So nothing in between ended TCP, and it was the callers' own connections that were divided (`e2e/outside.py`, the workflow `outside`, [`m12/outside.txt`](evidence/m12/outside.txt)) |
| Sixteen rooms behind one port, with callers from outside the same way | 1,060 players, 740 of which joined while the machine divided three times, over 6 changes of the minute. No room was split, and no player was lost. Of 3,701 short calls beside them all were served: p50 0.8 s, p99 4.0, slowest 47.6. The same calls to a program on the server itself, without a machine: 6 of 3,701 reset, p50 0.9 s, p99 3.0, slowest 5.2. The gates were shut for 0.6, 2.6 and 3.3 s, and the longest silence of any player was 27 s. The game sends more than the server's way out passes, and [`pause.md`](pause.md#what-is-left) says what that does (`e2e/outside.py rooms`, [`m13/outside.txt`](evidence/m13/outside.txt)) |
| The same with callers on the server itself | 37,001 of 37,001 short calls served, 100 a second: p50 6 ms, p99 18, slowest 1.4 s. The gates were shut for 771, 461 and 469 ms, and all 1,060 players played on (`e2e/asked.py minutes`, `m13/e2e.txt`) |
| A Postgres with 8 writers and 40 readers, set up for it | 24 divisions, in each of which 20 readers moved: no connection was lost, and both halves had the same rows afterwards. 2,512 reads a second in one half, 4,017 in two. The copy was 3 ms behind at p50 and 600 at worst (`e2e/postgres.py`, `m16/follow-1.txt`, `follow-2.txt`, `rates.txt`) |
| One room with 50 players and 4,000 watchers, in a program that helps | 20.5 ticks a second in one machine, 30.0 in the four it became. No connection was lost. The longest silence of a watcher was 2.5 s, and of a player 0.5 s (`e2e/watched.py 50 4000 3`, `m17/watched-4000.txt`). A run before it **failed** by a condition that asked too much ([`m17/watched-4000-first.txt`](evidence/m17/watched-4000-first.txt)) |
| The model of the gate | 195,777 states, no broken connection (`make model`, `m12/model.txt`) |

<a id="v010-demo"></a>
### v0.1.0: the first demos

The game aims at 30 ticks a second. With 2,000 players one machine makes about 16, and the eight it becomes make about 30. Ticks a second that the players received, in three runs (`make demo`, [`m8/demo.txt`](evidence/m8/demo.txt), 26 December 2026):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| One machine | 16.58 | 15.30 | 16.25 |
| The eight it became | 29.67 | 30.37 | 29.61 |

Each of these is the value of one second, and on one machine they vary. All players were in one room then, and it was split with the machine. The demo has 16 rooms now, none of them is split, and it takes the mean of ten seconds: 18.5, 16.3 and 15.1 on one machine in three runs, and 30.0, 30.0 and 30.2 on eight ([`m12/demo.txt`](evidence/m12/demo.txt)).

<a id="v010-rooms"></a>
### v0.1.0 to v0.2.0: rooms that are not split

`e2e/rooms.py` shows it with the game. In every tick a player receives the number of players in its room, and the load generator counts the players whose room was not complete. With eight rooms that are not named, all 200 players are among them after one division. With the same rooms named there are none, from 1 machine to 8, while 480 players join ([`m14/apart.txt`](evidence/m14/apart.txt), [`m14/e2e.txt`](evidence/m14/e2e.txt)). The demo checks it too, with 16 rooms and 2,000 players.

<a id="conditions"></a>
## Conditions that were changed

These are the tests whose conditions were changed after a run had failed by them or could not meet them.

**27 December 2026 (2593a81), `e2e/one_world.py grow`.** The test wants the world to be more than 1.2 times as fast in several machines as in one. Since this change it no longer asks for that when one machine alone makes 25 ticks a second or more. Then it wants more than 28 in several.

The game makes 30 ticks a second and no more. With 400 players one machine makes all 30, so there is nothing to gain and the old condition cannot be met: the first run with so few **failed** by it, with 30.0 ticks in one machine and 30.0 in four. We wanted those runs all the same, to see [how long the world stands still](one-world.md#what-it-was-measured-to-do) while it divides.

- With 400 players the new condition judged all 22 runs that came after, those of [`m31`](evidence/m31/world-waits.txt): 29.9 to 30.1 ticks in one machine, and 30.0 in four. They show that a division leaves the world as fast as it was, and nothing about a gain.
- With 2,000 players nothing has changed. One machine made 9.5 to 23.6 ticks in the 26 runs of that series, so the old condition judged each of them, and all passed. The run from the tag v0.4.0 after them had 16.7.
- `make e2e` has only `one_world.py trouble`, which never had that condition.

**After the whole list of 28 December**, two more:

- `e2e/divide.py gone` and `removed` wanted every caller of a daughter that is gone to be told. Now one may be left that has nothing to send and nothing to repeat: the request was acknowledged, and the reply never came. The callers ask their kernel for it (`SIOCOUTQ`), and one that still has a byte to repeat fails the test as before. No daemon could have told them without guessing at the numbers of the connection, and the same happens with any server that dies ([`divide.md`](divide.md#a-family-that-keeps-something)).
- `e2e/much.py` looked for the copy at the longest gap in the daughter's clock, and wanted all numbers before it to be the same in both halves. A daughter may draw a fresh number before its clock is put right, and then a good daughter failed. Now the copy is where the first line differs, time or number. What the test wants after that has not changed: at most the first 200 numbers are the same, and none after the first that is not.

**29 December**, the order of the list: `much` and the tests of `e2e/disk.py` come first, right after the disk was measured. They need a disk that is fast, and ours turned slow within minutes. No test and no limit is different for it.

**28 December, with virtax 0.1.25.** Seven more, without a change to what passes:

- The machine of `e2e/much.py` has 9.5 GiB and not 11. The program in it holds 8 GiB as before. With 0.1.25 a server of 32 GiB [has no room](virtax-notes.md#the-upgrade-to-0125) for two of 11 and what is under them.
- `rig/much.c` keeps the last 32,768 numbers and not 8,192. At about 840 a second the moment of the copy was no longer kept in one of four processes, and the test mistook the oldest number left for it.
- `e2e/asked.py late` divides until the minute turns between the mother's clock and the daughter's at the opening of the gate, six times at most. It aimed at the middle of the time the gate is shut. But only the last part of that counts, as long as the daughter's clock is behind, 150 to 450 ms, and so it often missed six times in a row. Now it aims at the middle of that part, by how long the divisions before it took. What it wants to see is the same.
- `e2e/divide.py no-room` filled the server before the division, with more than 0.1.25 promises. And since the daemon looks whether there is room, it would have been refused before the gate, which `e2e/room.py` is about. Now others start machines after the daemon has looked and before the gate shuts, so that virtax refuses behind it. That the division is called off, that nothing is left over and that nobody is cut off is asked for as before, and besides that virtax's reason is in the answer.
- `e2e/room.py later` slows the disk to 60 MB a second until the program has written its GiB, and then no more. Before that it was 100 all the time, and once the last point ahead of the gate took 5.0 seconds, for which a division is given up before anybody asks for room again. We tried 200 first, and then the program was not done before the gate and there was room. The family's limit is 90 seconds in it and not 60.
- `e2e/by-hand.py --restart-worker` waited 4 seconds after virtax's worker was restarted, and then asked it for something. Now it waits until the worker answers, a minute at most, and says how long that took. A worker took 2 to 9 seconds, with 0.1.24 and with 0.1.25. That all machines run on, that both programs are still attached and that nobody is cut off is asked for as before.
- In `demo/arena/one-world.test.js` the players of the second machine call from another address. They dial another port than the first machine's, and in 102 of 12,179 tries the kernel gave two of them the same port. Then the world, which knows a player by address and port, took two for one. In a family all dial the same address and port, and it cannot be.

**30 and 31 December, with virtax 0.1.26.** Nine more. **One limit is different, the first of the list:**

- **`e2e/disk.py fast` gives its program more time, since the test had failed.** The program ended itself when a turn took more than 2.2 times what one took after a point alone. With 0.1.26 that was 23 s for 512 MiB and 46 to 50 for 1,024, and a division took 25 to 27 and 49 to 57. Now it is 33 s for 512 MiB, the least that it had been with 0.1.24, where it was 33 to 45. How long the disk may take is what the manual tells an operator to allow: what is left of the 33 s after 2.4 times the turn after a point, and 3 s more. That was 3 to 5 s.
- `e2e/disk.py fast` passed when the disk was too slow for each of its three orders. Now it orders a division again for two minutes, and if there is none it ends with 77. The list counts that as "not tested", and does not pass with it.
- `e2e/divide.py removed` runs alone in the list. It removes a machine at a certain step of its division, and waits for that step in the daemon's log, which does not say to which division a step belongs. Beside other tests it took a step of another division for its own ([`m51/removed.txt`](evidence/m51/removed.txt)). What it asks for is the same.

- `e2e/deaths.py` wanted the answer of `divide` to say in every round that the daughter had died. If it dies when the division is over and only the answer is still to be sent, no answer can say so, and seven of 737 rounds failed by that. Now the test asks it only of a daughter that dies while the division is going on. That the callers are told and that the daemon logs the death is asked in every round, as before ([more](deaths.md#what-happened)).
- `e2e/asked.py` reads a machine's clock in its kernel's own ticks. It took them for 1,000 a second, and since 0.1.26 they are 250. Now it asks each machine's kernel how fast it counts.
- `e2e/broken.py shut half`, a new test, let every second system call of the daemon to the programs' tables fail. Nearly every try to lift a gate failed as a whole, and the test is there for a gate that is lifted in part. Now one call in ten fails, and it is called `shut some`.
- `e2e/disk.py` measures how long its program is slow after a point alone, and derives from that how long the disk may take. With 0.1.26 the first is shorter, and 1 s was left for 545 MB, where it had been 2. No division was possible, so `sudden` failed and `fast` passed without one. In `sudden` the formula is the same, and the program holds 1,024 MiB instead of 512, which leaves 4 s for 1,090 MB, the same speed as before. `fast` did so too for a day, until it got its 33 s.
- The same test asked the family's address whether a program answers again after a division. That leads to one member only, and so it said that a daughter had not ended itself which did so eight seconds later. Now it waits for each half.
- `e2e/divide.py no-room` asks the mother again when virtax refuses a command because it has just paused it. It still has to get its answer within 30 seconds.

## Seeing the demo

![Recording of the demo: one machine with 2,001 connections becomes eight, and the marked connection stays open throughout.](dish.webp)

*A recording of `make demo` at twice its speed: a game server with 2,000 players becomes eight. A cell is a machine, a dot is a player's connection, a cluster is one room of the game. The red dot is the browser in which this was recorded.*

The page is at `http://127.0.0.1:8090` on the server. From your own computer: `ssh -L 8090:127.0.0.1:8090 -L 30000:ADDRESS:7000 SERVER`, with the address the demo prints, and open `http://127.0.0.1:8090/?player=30000`. Then you play too, and are the red grain. The connection that moves from machine to machine is then the one that ssh opens on the server for you.

To have your own connection moved, use `make demo DISH=ADDRESS:8090` with an address of the server that others reach, and open `http://ADDRESS:8090/?player=30000`. Everyone who reaches that address then sees the page.
