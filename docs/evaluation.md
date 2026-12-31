<!-- SPDX-License-Identifier: Apache-2.0 -->
# Evaluation

What was measured with v0.4.1 on virtax 0.1.24, [what v0.5.0 adds](#what-v050-adds) on virtax 0.1.26 and on a smaller server, and what is older. Every number comes from a file in [`evidence/`](evidence/README.md). Most of these files name the command, the commit, the server and the time in their first lines. For the oldest, the commit is the one that added the file. The [laboratory notebook](numbers.md) lists every run, also those that failed or were stopped. Terms are defined [in the index](README.md#terms).

- [Questions and answers](#questions-and-answers)
- [Setup](#setup)
- [What the numbers mean](#what-the-numbers-mean)
- [Are connections kept?](#are-connections-kept)
- [How long do callers wait?](#how-long-do-callers-wait)
- [Does it last?](#does-it-last)
- [Does a division help a busy machine?](#does-a-division-help-a-busy-machine)
- [How does it compare with a Move?](#how-does-it-compare-with-a-move)
- [What v0.5.0 adds](#what-v050-adds)
- [Older results](#older-results)
- [Runs that failed](#runs-that-failed)
- [Threats to validity](#threats-to-validity)
- [How to repeat it](#how-to-repeat-it)

## Questions and answers

| Question | Answer with v0.4.1 | Runs |
|---|---|---|
| Does a division keep every connection? | Yes in all of these runs. None lost, hung or with a wrong answer of 2,000 players in each of three runs with seven divisions, of 6,000 callers in 20 divisions and 10 controls, and of 726,918 connections of 1 to 3 seconds each in 1,000 divisions | [soak](evidence/m42/soak.txt), [pause](evidence/m42/pause.txt), demo [1](evidence/m42/demo-1.txt), [2](evidence/m42/demo-2.txt), [3](evidence/m42/demo-3.txt) |
| How long do callers receive nothing? | Those that move: 405 ms at p50, 464 at worst. Those that stay: 50 and 84. With nothing dividing: 15 and 35 | [pause](evidence/m42/pause.txt) |
| With four divisions at a time, 1,000 in all? | The gate is shut for 567 ms at p50, 923 at p99, 1,020 at worst. None was called off | [soak](evidence/m42/soak.txt) |
| Does a busy machine gain from it? | Yes: a game with 2,000 players, which wants 30 ticks a second, makes between 12.9 and 14.7 in one machine, and 30.0 or 30.1 in eight | the same three demos |
| When is it a bad idea? | For a program that works on gigabytes all the time, on a slow disk: [four Minecraft servers ended themselves](minecraft.md#worlds-that-are-too-much-for-one-machine), with 24 players. Amoeba has looked at the disk first since v0.4.0, and that [is no promise](divide.md#when-the-disk-is-slow) | older versions |

## Setup

Two servers, both boxd machines in Frankfurt with kernel 6.18.0-boxd6 and 32 GiB of memory: `amoeba` with 8 processors, `amoeba-2` with 16. Both are virtual, so virtax's machines are nested one level deeper than on a physical server. **All results of v0.4.1 are from `amoeba-2`**, on 29 December 2026, with virtax 0.1.24 and its pool in a file. No table here mixes servers or versions without saying so in its rows.

**Quiet.** The provider's host shares its processors with others. So [`e2e/quiet.py`](../e2e/quiet.py) checks before each timed run that at most 3% of the requested processor time is missing, and stops a run in which more is missing than a fixed limit. The rule was written down before the first run it applies to. A run that is not stopped counts, whatever its result.

**Workloads.**

| Test | Machine | Callers | What they do |
|---|---|---|---|
| Pause, `e2e/pause.py 20` | 1 processor, 1 GiB, an echo server that also sends unasked four times a second | 200, on one machine of the same server | send a request as soon as the last one is answered. 100 of them move in each division. New callers for each of 20 divisions, and 10 runs of the same length without one |
| Soak, `e2e/soak.py 1000` | four families at once, each with that server | 200 at a time for each family. Each hangs up after 1 to 3 seconds and dials again, and 40 of the 200 say nothing until just before that | in each family a random member is divided, while up to two random daughters are drained. In each answer its number and a running hash of all requests are checked |
| Demo, `demo/demo.py 2000 16` | 1 processor, a game in Node with 16 rooms at 16 ports | 2,000 players in one machine | each player sends its input and receives its room's state in every tick. The daemon divides by itself any member above 50% load for 5 s |
| Test list, `make e2e` | | up to 2,000 | 54 tests of functions and failures, 68 with v0.5.0, most of them with something broken on purpose |

The callers are not TCP libraries under test but ordinary Linux sockets, `rig/callers.c` and `crates/swarm`. They know nothing of a division.

## What the numbers mean

| | |
|---|---|
| **Gate shut** | From the entry that stops the first moving connection to the last entry that gives one to the daughter. One value for each division, measured by the daemon |
| **Silence** | The longest time in which one caller received nothing, measured by the caller. One value for each caller and run |
| **Wait** | The longest time between a request of one caller and its answer |
| **Lost** | The connection was closed or reset though neither end wanted that |
| **Hung** | The connection is open, but no answer comes until the test ends |
| **Wrong** | An answer has the wrong number, or its running hash does not fit the requests that this caller sent. So a request or an answer that is lost, repeated or changed is found. The padding of an answer, 40 of its 64 bytes, is not compared |
| **Ticks a second** | How often the game computed and sent its state, as counted by the players |
| **p50, p99, worst** | Values sorted, the one at that share. With 20 divisions, p99 of the gate *is* the worst. We give no confidence intervals, because the values of one division are not independent of each other |

## Are connections kept?

In all runs of v0.4.1 listed above, yes: lost 0, hung 0, wrong 0. The runs show two different things.

- **That connections outlive several divisions** is shown by the demo. Its 2,000 players connect once and stay connected while one machine becomes eight, so a room moves up to three times. In each run 3,000 connections move.
- **That it goes well again and again, also for connections that are being opened and closed,** is shown by the soak: 1,000 divisions, four at a time, while 800 callers dial again every 1 to 3 seconds, 726,918 connections in all. None of these lives long enough to see more than a division or two. In the 987 divisions that the journal still has, 19,587 connections moved, 20 at the median and 100 at most.

So no run shows one connection that outlives a hundred divisions, and we do not claim it.

The test list goes where it is harder: callers that connect while a gate is shut, 5% packet loss, a daemon that is killed at the gate, a daughter that is removed while it starts, a disk that stops for 12 seconds, a virtax that does not answer. Callers are cut off only where the test removes the machine they are connected to. The list passed as a whole on 29 December, [all 54](evidence/m42/list-3.txt), after [three that failed](#runs-that-failed). On 30 December, when only the layout of the tests had changed, [53 passed and one failed](evidence/m45/list.txt), because a newcomer waited 2.5 s at a gate and 2 is the limit. The longer list of v0.5.0 has run twice and [did not pass as a whole](#what-v050-adds).

Why a connection survives, and what breaks without each step, is in the [design](design.md#why-each-step-is-needed).

## How long do callers wait?

<!-- figure pause -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/pause-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/pause-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/pause-dark.svg">
  <img src="figures/pause.svg" width="760" alt="p50, p99 and worst in milliseconds. Longest silence: callers that move 405, 451, 464; callers that stay 50, 81, 84; nothing divides 15, 34, 35. Longest wait for an answer: callers that move 400, 450, 450; callers that stay 11, 47, 62; nothing divides 12, 24, 25.">
</picture>

**How much callers notice of a division.** v0.4.1, virtax 0.1.24, `amoeba-2`, 16 processors, its host not busy: 20 divisions, 200 callers connected that send requests without a pause, 100 moving. Each caller reports its longest silence, the longest time in which it received nothing, and its longest wait for the answer to a request. Each row has 2,000 such values. The gray rows are the same measurement while nothing divides. Raw output: [20 divisions and 10 runs without](evidence/m42/pause.txt).

<details><summary>The numbers</summary>

| ms | p50 | p99 | worst | values |
|---|---|---|---|---|
| longest silence, callers that move | 405 | 451 | 464 | 2,000 |
| longest silence, callers that stay | 50 | 81 | 84 | 2,000 |
| longest silence, nothing divides | 15 | 34 | 35 | 2,000 |
| longest wait, callers that move | 400 | 450 | 450 | 2,000 |
| longest wait, callers that stay | 11 | 47 | 62 | 2,000 |
| longest wait, nothing divides | 12 | 24 | 25 | 2,000 |

</details>
<!-- end of figure -->

A caller that moves waits as long as the gate is shut, 390 ms at p50, and a few milliseconds more. Of that, virtax takes 341 ms to start the daughter and 33 until the snapshot is ready. Of Amoeba's own steps two can be seen beside these: 10 ms until the daughter has reported, and 9 to hand over the connections and deliver what was held. [Each step has a line in this table](design.md#the-course-of-a-division).

A caller that stays is slowed as well, 50 ms at p50 instead of 15: the mother is stopped for the capture, and then each page of its memory is slow at the first write. How long the mother itself stands still we did not measure with v0.4.1. virtax answers the capture call after 2.5 ms at p50 and 4.7 at worst, but may hold the machine for longer.

The 2,000 values behind each p50 come from 20 divisions with 100 callers each, and callers of one division wait for the same gate. So the spread is that of 20 divisions: the worst silence of each lies between 390 and 464 ms, drawn as ticks in the figure.

What shortened the pause, one change at a time, is in [pause.md](pause.md).

## Does it last?

<!-- figure gates -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/gates-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/gates-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/gates-dark.svg">
  <img src="figures/gates.svg" width="760" alt="A histogram. In half of the 1,000 divisions the gate was shut for at most 567 ms, in 99 of 100 for at most 923 ms, and in the longest for 1,020 ms. A second chart shows the same divisions over 31 minutes. Above, for comparison, 20 divisions one at a time: 390 ms at the median, 436 ms at worst.">
</picture>

**How long the gate is shut, over 1,000 divisions.** v0.4.1, virtax 0.1.24, `amoeba-2`, 16 processors, its host not busy. Four families divide concurrently and repeatedly, each with 200 callers at a time that hang up after 1 to 3 s and dial again: 726,918 connections in all. 0 of 1,000 divisions were called off, 0 connections were lost, and the longest silence of any caller was 1.244 s. The server's disk stalled twice, for 1.6 s and 0.8 s. The charts show 987 of the 1,000 divisions: the journal kept from this run starts 25 s late. p50, p99 and worst are of all 1,000, as printed by the test. Raw output: [the test](evidence/m42/soak.txt), [each gate](evidence/m44/gates.txt).

<details><summary>The numbers</summary>

| Gate shut, ms | p50 | p99 | worst | divisions |
|---|---|---|---|---|
| four families at once | 567 | 923 | 1,020 | 1,000 |
| one at a time | 390 | 436 | 436 | 20 |

</details>
<!-- end of figure -->

The gate is shut longer than with one division at a time, because four families share the disk and the processors. The medians of each 50 divisions lie between 504 and 657 ms, the last being the highest. The daemon's memory grew from 107 to 114 MiB in the first 600 divisions and did not grow after that, and nothing was left behind in virtax's pool.

When the disk stalls, as the figure marks, nothing on the server can write, neither virtax nor a probe that has nothing to do with either. Whether it also stalls without such a load [we cannot say](pause.md#what-is-left). In earlier soaks such stalls lasted up to 4 seconds and [had divisions called off](pause.md#what-is-left).

## Does a division help a busy machine?

<!-- figure ticks -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/ticks-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/ticks-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/ticks-dark.svg">
  <img src="figures/ticks.svg" width="760" alt="Three runs of about 150 seconds. With 2,000 players, one machine makes 11.8, 11.1 and 12.2 ticks a second on average; the target is 30. The family divides without intervention until it has eight machines. Over the last 30 seconds these make 30.4, 30.1 and 29.9 ticks a second on average. Ticks drop to nearly none for one or two seconds at the first divisions.">
</picture>

**Ticks a second while one machine becomes eight.** An arena game with 2,000 players in 16 rooms, in one machine with one processor. The daemon divides a member that has been more than 50% busy for 5 s. Values above 30 are ticks that the game catches up on. **These runs are of v0.4.0**, virtax 0.1.24, `amoeba-2`, 16 processors, its host not busy: they were recorded for the video, and only they were kept second by second. The same test, three times with v0.4.1: from 13.5, 12.9 and 14.7 ticks a second in one machine to 30.1, 30.0 and 30.1 in eight, no connection lost, and a longest silence of 2,045 ms. Raw output: [run 1](evidence/m44/ticks-1.txt), [run 2](evidence/m44/ticks-2.txt), [run 3](evidence/m44/ticks-3.txt), [v0.4.1, run 1](evidence/m42/demo-1.txt), [v0.4.1, run 2](evidence/m42/demo-2.txt), [v0.4.1, run 3](evidence/m42/demo-3.txt).

<details><summary>The numbers</summary>

| v0.4.1, 2,000 players | one machine, ticks a second | eight machines, ticks a second | longest silence of any player, ms | connections lost |
|---|---|---|---|---|
| run 1 | 13.5 | 30.1 | 1,832 | 0 |
| run 2 | 12.9 | 30.0 | 1,723 | 0 |
| run 3 | 14.7 | 30.1 | 2,045 | 0 |

</details>
<!-- end of figure -->

A machine that has one processor and 2,000 players makes less than half of the 30 ticks a second that the game wants. Eight machines make all of them. The daemon needs about 55 seconds and seven divisions for that, because it waits until a member has been busy for 5 seconds before each.

Two things this does not show. The eight machines have eight processors, so the game would also gain from one machine with eight processors if it could use them. It is a program with one thread, as many game servers are. And the way there costs something: just after the first division the game made 0.5 to 0.9 ticks a second, the rate falls for a second or two at each of the first divisions, and a player received nothing for up to 2.0 seconds in the runs of v0.4.1.

## How does it compare with a Move?

<!-- figure move -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/move-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/move-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/move-dark.svg">
  <img src="figures/move.svg" width="760" alt="A Move takes one machine with all its callers to another server. A division makes two machines of one, on the same server, and half of the callers go to the second. Longest silence of a caller, p50, p99 and worst in milliseconds: Move 164, 238, 441; division with virtax 0.1.21 417, 488, 491; division with virtax 0.1.24 405, 451, 464.">
</picture>

**virtax's Move and a division.** The two serve different needs, and connections survive both. The silence of a Move is less than half as long at the median, and about as long at worst: it prepares the new place while the old machine keeps running, whereas a division has to stop the moving connections before the copy is made. **The setups differ**: the Move ran between our two servers, 20 times with 100 callers; the divisions ran on `amoeba-2` alone, 20 times with 200 callers, of which 100 moved. Raw output: [Move](evidence/m23/move.txt), [division, 0.1.21](evidence/m21/pause-200.txt), [division, 0.1.24](evidence/m42/pause.txt).

<details><summary>The numbers</summary>

| Longest silence of a caller, ms | Amoeba | virtax | servers | p50 | p99 | worst | values |
|---|---|---|---|---|---|---|---|
| Move | not used | 0.1.21 | `amoeba` and `amoeba-2` | 164 | 238 | 441 | 2,000 |
| division | v0.2.1 | 0.1.21 | `amoeba-2` | 417 | 488 | 491 | 2,000 |
| division | v0.4.1 | 0.1.24 | `amoeba-2` | 405 | 451 | 464 | 2,000 |

</details>
<!-- end of figure -->

virtax's Move takes a running machine to another server with all its connections, so a connection that outlives a change of machine is nothing new and not ours. The two were not measured under equal conditions, and a Move is quicker. [What differs, and why a division takes longer](move.md).

## What v0.5.0 adds

Measured on 30 and 31 December 2026 on `amoeba`, with 8 processors, and virtax 0.1.26, except where a row names another server. Do not compare these times with the ones above, which are from `amoeba-2` with 16.

| Question | Answer | Runs |
|---|---|---|
| Does it work with a well known program that nobody changed? | Yes, with a small proxy for browsers. [Etherpad](etherpad.md) divided twice while 80 people wrote in 16 pads: 40 of 80 people moved, then 24 of 48. Everybody kept the connection, and every word was there once. The longest wait of anybody was 1.0 to 2.8 s, of which the gate was shut for 0.44 to 0.62 | [people](evidence/m47/people.txt), [pages](evidence/m47/pages.txt) |
| What is left when somebody dies in the middle of a division? | The daemon, the command and the daughter were killed 737 times, at every step. Every caller ended up with one half or was told that it was lost, and only callers that had moved to the dead daughter, or were just moving, were lost. It needed [five repairs](deaths.md#what-it-found) to get there | [the five files](deaths.md#what-happened) |
| Does it work on a server that is not ours? | Yes, on [free runners of GitHub](build.md#on-a-free-runner-of-github) with 4 processors: 63 of 63 tries that began to divide made four machines of one with 220 callers connected, and nobody was cut off. **Four tries hung before the first division**, because Amazon's registry refused to hand out the image of our test. The test now asks Docker Hub first | [every run](evidence/m49) |
| Does newer virtax change anything? | As many members fit and the clocks behave as before. The machine that is divided reads its memory at full speed afterwards. **A program that writes to all of its memory needs more patience than a snapshot alone suggests**, see below | [fits](evidence/m46/fits.txt), [clocks](evidence/m46/clocks.txt), [times](evidence/m46/times.txt), [both halves](evidence/m50/halves.txt) |
| Does the test list pass? | **Not as a whole, in two runs.** On 30 December 64 of 68 passed and four failed, by a name server, two faults of the tests and [an old packet](group-by.md#an-older-packet-that-arrives-late). Those four passed when they were repeated. Then a fifth **failed twice and cut off callers**: `disk fast`, see below. On 31 December 65 passed, two failed and one was not tested, by a slow disk and [a mistake of a test](#runs-that-failed). The one that was not tested passed when it was repeated, and the two that failed have not been repeated | [list](evidence/m50/list.txt), [repeated](evidence/m50/again.txt), [second list](evidence/m51/list.txt), [repeated](evidence/m51/again.txt) |

**The pause with virtax 0.1.25 and 0.1.26**, on the same server and day, `e2e/pause.py 20` three times in each column while the host was quiet, in ms. Rules 14 are what an operator switches a cluster to after the upgrade. No connection was lost in any of the nine runs.

| | 0.1.25, 12:06 to 12:19 UTC | 0.1.26 with rules 13, 14:17 to 14:30 | 0.1.26 with rules 14, 19:59 to 20:11 |
|---|---|---|---|
| Silence of a caller that moves, p50 | 375, 367, 382 | 407, 382, 369 | 356, 349, 365 |
| the worst | 417, 451, 433 | **704, 683, 623** | 407, 385, 396 |
| Silence of a caller that stays, the worst | 71, 73, 68 | 79, 79, 71 | 84, 95, 81 |
| Gate shut, p50 | 360, 352, 365 | 394, 370, 355 | 342, 333, 355 |
| the worst | 398, 425, 396 | **684, 655, 592** | 381, 359, 377 |

The median is the same within what differs from run to run. In 12 of the 60 divisions in the middle column some caller received nothing for 568 to 704 ms. In all others of the 180 it was 451 at most. The time was lost in the step `point ready`, in which virtax writes down the state of the snapshot: 359.0 ms at worst, against 78.9 with 0.1.25 and 50.6 in the evening. The step `written ahead`, which writes to the same disk, was slow in those three runs too, 850.1 ms at worst against 73.1 in the evening. So we suspect the server's disk, which is slow now and then, and not virtax or its rules, but we have not shown it. Our daemon had changed in between as well, by the [repairs after the deaths](deaths.md#what-it-found).

**How patient a program has to be.** The program of `e2e/disk.py` reads and writes all of its memory, over and over. After a point, or a division, every page is slow once. How long that took on `amoeba`, in seconds, each row one division:

| virtax, memory | After a point alone | The mother in a division | The daughter | of that, the disk |
|---|---|---|---|---|
| 0.1.24, 512 MiB | 16.3 | 32.2 | 29.7 | 1.6 |
| | 15.4 | 33.9 | 30.4 | 1.1 |
| | 16.5 | 34.2 | 31.3 | 1.3 |
| | 15.6 | 31.8 | 29.8 | 1.3 |
| | 18.6 | 38.9 | 36.6 | 1.8 |
| 0.1.26, 512 MiB | 11.0 | 25.2 | 27.3 | 2.5 |
| | 10.3 | 23.3 | 25.2 | 0.9 |
| | 10.3 | 24.1 | 26.6 | 1.6 |
| 0.1.26, 1,024 MiB | 20.6 | 52.5 | 57.4 | 6.4 |
| | 20.5 | 48.8 | 52.2 | 2.6 |

In seconds a division got quicker: with 512 MiB the slower half took 25 to 27 instead of 32 to 39. But that is 2.5 to 2.8 times as long as after a point alone, and it was 2.0 to 2.2 times before. The test gave its program 2.2 times, reckoned as the manual told operators to. **With 0.1.26 that is too little, and in two divisions of two callers were cut off**: in one 20 of 40, because the daughter's program ended itself, and in the other both halves did. In the first run of the whole list this did not show, because the disk was too slow for a division, the daemon refused it, and the test passed.

**So we changed the test, after it had failed.** Its program may now stand still for 33 seconds with 512 MiB, which is the least it had with 0.1.24. The disk may take what the [corrected manual](divide.md#choosing-the-limit) leaves of that, 3 to 5 seconds. And a run without a division counts as not tested. With that it passed three times of three, each time with a division, and the slower half stood still for 25.0 to 26.3 seconds ([`fast.txt`](evidence/m51/fast.txt)). With 2 seconds for the disk, which we tried first, there was no division in seven orders ([`two-seconds.txt`](evidence/m51/two-seconds.txt)). **What the old limit showed remains true:** a program that waits only 2.2 times as long as a snapshot alone makes it wait can end itself. Runs: [0.1.24](evidence/m35/patience.txt), on 28 December, and [0.1.26](evidence/m50/halves.txt), on 31 December.

## Older results

Not repeated with v0.4.1. Each is a program or a scale that the runs above do not have. Postgres and the one world also ran once each with v0.4.0 on virtax 0.1.24: two divisions with no connection lost ([`m37/postgres.txt`](evidence/m37/postgres.txt)), and from 16.7 ticks a second in one machine to 30.0 in four ([`m37/world.txt`](evidence/m37/world.txt)). Unless a row says otherwise: `amoeba-2`, quiet.

| What | Result | Amoeba, virtax | Raw output |
|---|---|---|---|
| 2,000 callers connected, 1,000 moving, 6 divisions | silence of those that move 939 ms at p50, 1,245 at p99, 1,258 at worst; of those that stay 413, 715, 756; nothing divides 119, 225, 230. One processor cannot serve 2,000 callers that ask without a pause, so all of them wait. In the same test on the same day with an older daemon, one gate of six was shut for 3.8 s and one caller received nothing for 6.4 ([`pause-2000-plain.txt`](evidence/m25/pause-2000-plain.txt)) | before v0.3.0, 0.1.23 | [`m25/pause-2000.txt`](evidence/m25/pause-2000.txt) |
| 100 callers from another network, three divisions | none lost, longest silence 445 ms, the same sequence numbers at both ends | before v0.3.0, 0.1.23 | [`m25/outside.txt`](evidence/m25/outside.txt) |
| Sixteen rooms behind one port, 320 players from another network | no room split, nobody lost, longest silence 0.66 s. With 1,060 players the server sends more packets than its network card passes, and the longest silence was [12.0 s](pause.md#rooms-with-callers-from-outside) | before v0.3.0, 0.1.23 | [`m25/outside-rooms.txt`](evidence/m25/outside-rooms.txt) |
| [Postgres](postgres.md) with 8 writers and 40 readers, set up for it | 48 divisions, no connection lost, the same rows in both halves. 2,372 reads a second in one machine, 4,320 in two, the middle one of three runs. A writer waited 3.4 s at worst | before v0.3.0, 0.1.23 | [`m25/postgres-follow.txt`](evidence/m25/postgres-follow.txt), [`postgres-rates.txt`](evidence/m25/postgres-rates.txt) |
| [One room, 50 players, 4,000 watchers](watchers.md), a program that helps | 22.5 ticks a second in one machine, 29.9 in four, the middle one of three runs. A watcher received nothing for 3.4 s at worst in these runs, and 3.9 s in later ones | before v0.3.0, 0.1.23; later 0.1.24 | [`m25/watched.txt`](evidence/m25/watched.txt), [`m34/watched-0124.txt`](evidence/m34/watched-0124.txt) |
| [One world, 2,000 players](one-world.md), a program that helps | 18.2 ticks a second in one machine, 29.9 in two, 30.0 in four, the middle one of three runs. Longest silence in that run 4.1 s | before v0.3.0, 0.1.23 | [`m27/grow.txt`](evidence/m27/grow.txt) |
| [Four Minecraft worlds](minecraft.md), not modified, too much for one machine | about 10 ticks a second before, between 17.7 and 20 after, with a fast disk. With a slow one all four servers ended themselves and 24 players were cut off | v0.3.0 and before, 0.1.23 and 0.1.24 | [`m30/load.txt`](evidence/m30/load.txt), [`m30/watchdog.txt`](evidence/m30/watchdog.txt) |
| virtax's own [memory after a snapshot](virtax-notes.md#memory-after-a-point) | the first look at each page is slow, so a program that uses much memory is slow for seconds, with or without Amoeba | none, 0.1.23 and 0.1.24 | [`m33`](evidence/m33) |

## Runs that failed

A failed run is kept, listed and explained. The complete list, with stopped runs, is [in the notebook](numbers.md#every-run-on-the-final-code).

**Runs in which callers were cut off or a program ended.** The second row is of tests that kill a machine on purpose, with a daemon that divides as that of v0.4.1 does. No other row is of v0.4.1.

| Version | What happened | Cause | Now |
|---|---|---|---|
| v0.5.0, virtax 0.1.26 | A test program with little patience ended itself in two divisions of two: once the daughter's, with 20 of 40 callers, and once in both halves ([`m50/again.txt`](evidence/m50/again.txt), [`m50/halves.txt`](evidence/m50/halves.txt)) | our rule for how patient a program has to be was measured with 0.1.24, and is wrong with 0.1.26 | [the rule is corrected](divide.md#choosing-the-limit), and the test gives its program 33 s, [as it had with 0.1.24](#what-v050-adds). A program with less patience can still end itself |
| before v0.5.0, virtax 0.1.26 | A daughter was killed during its division. Dead before the gate opened, it got the callers all the same, and up to 30 of 30 were cut off for nothing. Killed together with the daemon, it left up to 20 of 60 callers hanging ([`m48/before.txt`](evidence/m48/before.txt), [`before-open.txt`](evidence/m48/before-open.txt), [`late-before.txt`](evidence/m48/late-before.txt)) | the daemon did not look whether the daughter was still alive, and after a late start it forgot too early who had owned what | repaired in v0.5.0 ([what was found](deaths.md#what-it-found)) |
| v0.4.0, virtax 0.1.24 | A daughter was hibernated by hand: 160 of 320 players cut off, twice ([`m39/hibernated-before.txt`](evidence/m39/hibernated-before.txt)) | the daemon removed a member that did not answer | repaired in v0.4.1. On the way there 39 of 1,200, 4 of 51 and 378 of 1,800 newcomers were cut off by first versions of the repair ([`m39/hibernated-between.txt`](evidence/m39/hibernated-between.txt)) |
| v0.4.0, virtax 0.1.24 | Four Minecraft servers with a heap of 384 MiB: in two of three runs servers ended themselves, once with 6 players after a division, once with all 24 before any ([`m38/heap.txt`](evidence/m38/heap.txt)) | too little memory for the game, and a slow disk | [a limit](minecraft.md#a-smaller-heap-does-not-help) |
| before v0.4.0, virtax 0.1.23 and 0.1.24 | Four Minecraft servers ended themselves in four divisions of four, with 24 players ([`m30/watchdog.txt`](evidence/m30/watchdog.txt), [`m35/ended.txt`](evidence/m35/ended.txt)). In a fifth, on a disk slowed on purpose, one server with 6 players ([`m35/cause.txt`](evidence/m35/cause.txt)) | writing the memory took over 20 s on a slow disk, and each page is slow until then | `divide` measures the disk and refuses |
| before v0.4.0, virtax 0.1.24 | A test program with little patience ended itself, once and then three times, in ordinary divisions ([`m35/patience.txt`](evidence/m35/patience.txt)) | the disk took 3.1 to 6.2 s, less than the default limit | [a limit](divide.md#when-the-disk-is-slow): the operator has to set a smaller one |
| before v0.3.0, virtax 0.1.23 | 1 of 480 newcomers to a room was reset ([`m29/e2e-1452.txt`](evidence/m29/e2e-1452.txt)) | a SYN cookie of the coming minute was taken for a refusal | repaired in v0.3.0, with a test |

**Runs that failed without a loss.**

| Version | What happened | Cause |
|---|---|---|
| v0.5.0, virtax 0.1.26, 31 December | 2 of 68 tests, and a third was not tested ([`m51/list.txt`](evidence/m51/list.txt)): `much`, `divide removed` and `disk fast`. The last one passed when repeated ([`m51/again.txt`](evidence/m51/again.txt)), the others were not repeated | the disk was slow again and again in the first five minutes. So the daemon gave `much` up before anybody had to wait, and all nine orders of `disk fast` were refused or given up. `divide removed` runs beside other tests, took a line in the daemon's log about their division for its own, and removed its machine too early ([the log](evidence/m51/removed.txt)). That test is not repaired yet: it has to run alone |
| v0.5.0, virtax 0.1.26 | 4 of 68 tests ([`m50/list.txt`](evidence/m50/list.txt)): `much`, `disk sudden`, `divide no-room` and `asked late`. All four passed when repeated ([`m50/again.txt`](evidence/m50/again.txt)) | the name of the image registry could not be looked up; the test allowed the disk only 1 s, because a point alone is quicker now; the test sent a command into a machine that virtax had just paused; five packets [came late](group-by.md#an-older-packet-that-arrives-late), which is not repaired. The two tests [were changed](numbers.md#conditions), with their limits as they were |
| v0.4.1, after the tests were reformatted, 30 December | 1 of 54 tests ([`m45/list.txt`](evidence/m45/list.txt)): a newcomer waited 2.5 s at a gate, where the test allows 2. Alone it passed three times | virtax waited 1.9 s for its pool file, on a disk that is slow now and then |
| v0.4.1, the released daemon with earlier states of the tests | 1 of 54, 5 of 54 and 22 of 54 tests ([`m41/list-v041.txt`](evidence/m41/list-v041.txt), [`m42/list-1.txt`](evidence/m42/list-1.txt), [`list-2.txt`](evidence/m42/list-2.txt)) | a slow disk in four, faults of the tests in the rest. 22 failed by one: a test filled its small file system with an old journal |
| v0.4.0 | 2 of 53 tests ([`m41/list-v040.txt`](evidence/m41/list-v040.txt)) | a slow disk, and a test that waited without end |
| before v0.4.0 | 2 of 45 and 2 of 52 tests ([`m34/list.txt`](evidence/m34/list.txt), [`m36/list-failed.txt`](evidence/m36/list-failed.txt)) | a slow disk, a busy host, a division refused though virtax had only not begun yet, a newcomer 4 ms over the limit |
| before v0.4.0 | The watchers' game made 29.0 ticks a second in 1 of 9 runs, where the test wants more than 29.1 ([`m34/watched-0124.txt`](evidence/m34/watched-0124.txt)) | not known. The limit was not changed |
| before v0.2.0 | 22 of 1,000 divisions were called off, two more never began, and in five a later step took too long. Longest silence 11.2 s ([`m19/soak-busy-host.txt`](evidence/m19/soak-busy-host.txt)) | the host of the server was busy |
| v0.4.0 and the daemon after it | In 1 of 29 and 3 of 31 divisions a caller was sent a packet older than what it had, which its kernel discards; before, 4 of 60 ([`m39/old-packet.txt`](evidence/m39/old-packet.txt)). The test counts that as a failure | [the order in which held packets are delivered](group-by.md#an-older-packet-that-arrives-late). **Not repaired** |
| v0.1.0 | 1 of 1,000 divisions was called off ([`m12/soak.txt`](evidence/m12/soak.txt)) | the disk stood still |

These are the ones that say something about Amoeba. All others, single tests included, are in the [notebook](numbers.md), each with its cause, or with the statement that we do not know it.

## Threats to validity

- **Nested virtualization.** Both servers are virtual. Page faults and starts of machines are slower than on a physical server, and we have none to compare with. The times are probably too long, but we cannot say by how much.
- **One provider, one kernel, one processor type.** Everything ran on two servers of one provider with AMD processors. That BoringSSL behaves differently on Intel is known to us and [not tried](virtax-notes.md#randomness).
- **Callers on the same server** in all timed runs of v0.4.1. They share the processors with the machines, and there is no network between them. With callers from another network only older versions were measured, and there the server's network, not the division, set the longest silences.
- **Quiet runs.** The rule excludes times at which the provider's host was busy. On such a host 22 of 1,000 divisions were called off, and the longest silence was 11.2 seconds, with no connection lost ([`m19/soak-busy-host.txt`](evidence/m19/soak-busy-host.txt)). Whoever runs this on a shared host should expect that, not the medians above.
- **Small samples.** 20 divisions for the pause, three runs for the demo. Differences of some ten milliseconds between two series [were not stable](pause.md#with-virtax-0121-older-and-newer-code-in-turn) when older and newer code were measured in turn. We draw no conclusion from such differences.
- **Few connections for each machine.** Most runs have 200, some 2,000, and the demo 2,000 in one to eight machines. The limit of the table, 262,144, was never reached with real connections.
- **Our own test programs.** The echo server, the game and the swarm were written for this. Programs of others were Postgres with PgBouncer, Minecraft, Etherpad, Node and Java. The game was also changed because of what divisions did to it ([`m11/arena-crash.txt`](evidence/m11/arena-crash.txt)).
- **Few connections cross many divisions.** Those of the soak live for 1 to 3 seconds, and those of the demo move three times at most.
- **What the detour costs is not measured.** Packets of a daughter's callers cross the first machine's tap, and one eBPF lookup more. We have no throughput or latency with and without it.
- **The authors measured their own system.** Hence the raw outputs, and tests that count what was lost at the callers and not in the daemon.
- **Ticks over time are of v0.4.0**, because only those runs were kept second by second. The three runs of v0.4.1 begin higher, with 13.5, 12.9 and 14.7 ticks a second instead of 11.8, 11.1 and 12.2, and end the same.
- **The ablation is one run for each step**, with a script that does a division by hand and not with the daemon, with virtax 0.1.21, except for the gate, which was left out six times on virtax and once in the rig.

## How to repeat it

The commands need a server set up as in [Run it](../README.md#run-it), and `source ~/virtax.env`.

```sh
make e2e                                   # the 68 tests, over an hour
python3 e2e/quiet.py 0.64 python3 e2e/pause.py 20
python3 e2e/quiet.py 0.96 python3 demo/demo.py 2000 16
python3 e2e/quiet.py 1.2 python3 e2e/soak.py 1000
make model                                 # the TLA+ model, needs Java
make rig                                   # a division in QEMU, without virtax and without KVM
make figures                               # draws the figures again from docs/evidence
```

`make check` fails when a figure, its caption or its table no longer fits the raw output. [build.md](build.md) says what each target needs.
