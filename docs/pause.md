<!-- SPDX-License-Identifier: Apache-2.0 -->
# The pause

While a machine divides, the callers who move hear nothing from the moment the gate shuts until their new machine speaks to them. This is how long that takes, what it is made of, and what was tried to shorten it.

**The figures in the README are in [With virtax 0.1.23](#with-virtax-0123), from the server `amoeba-2`.** What comes before is how it got there, with virtax 0.1.21 and mostly on `amoeba`.

All numbers are from `e2e/pause.py`. `amoeba` has 8 processors and 32 GiB, `amoeba-2` has 16 and as much memory. Both are virtual machines themselves, so virtax's machines run one level deeper than they would on a server of your own. 200 callers in a machine on the same server ask without a pause, and the server says something of its own on each connection four times a second; in each of 20 divisions 100 of them move. Milliseconds, over all callers of all runs, 25 December 2026.

| | | p50 | p99 | worst |
|---|---|---|---|---|
| Silence, those who moved | before | 482 | 1,078 | 1,083 |
| | after | 364 | 561 | 563 |
| Silence, those who stayed | before | 48 | 238 | 241 |
| | after | 53 | 201 | 218 |
| Longest wait for an answer, those who moved | before | 778 | 1,034 | 1,074 |
| | after | 355 | 552 | 554 |
| Gate shut | before | 424 | 714 | 714 |
| | after | 348 | 539 | 539 |

A connection nothing happens to is silent too, between one answer and the next. How long was not measured then, and is in the last table of this section. Two measurements of the same code differ, mostly in the tail: an earlier one of "before" had 452, 786 and 793 (`docs/evidence/m7/before-first.txt`). Nobody was lost in any run on this page.

The same measurement on the finished code, a day later: those who moved were silent for 372 ms at p50, 444 at p99 and 449 at worst, those who stayed for 49, 124 and 129, and the gate was shut for 359, 395 and 395 (`docs/evidence/m10/pause.txt`). Nothing was done to the pause in between: the difference is the server's.

A program that holds 2 GiB of memory could not be divided at all before: her daughter took longer than the 10 seconds a gate may stay shut. Now those who move are silent for 406 ms at p50 and 473 at worst, over 6 divisions.

With 2,000 connected and 1,000 of them moving, over 6 divisions, those who move are silent for 841 ms at p50, 1,019 at p99 and 1,029 at worst (`python3 e2e/pause.py 6 2000`, 25 December 2026, `docs/evidence/m7/2000-callers.txt`). The gate is shut for 571 ms at p50 and 603 at worst. The rest is the program's: 2,000 callers who ask without a pause are more than it keeps up with on its one processor, and those who stay are silent for 380 ms at p50, 540 at p99 and 555 at worst.

Since then a division also looks after groups (`docs/divide.md`). Measured once more with that, on 26 December (`docs/evidence/m11/pause.txt`):

| | | p50 | p99 | worst |
|---|---|---|---|---|
| 200 connected, 100 moving, 20 divisions | moved | 368 | 569 | 569 |
| | stayed | 49 | 88 | 91 |
| | gate shut | 348 | 558 | 558 |
| 2,000 connected, 1,000 moving, 6 divisions | moved | 812 | 1,033 | 1,075 |
| | stayed | 340 | 571 | 593 |
| | gate shut | 568 | 600 | 600 |

The 569 are one slow division of the 20, in which virtax took 488 ms to start the daughter instead of 276. Without it the worst is 410.

And with the code of `v0.1.0`, on the same day. From here on the test also has 10 runs (3 with 2,000 connected) that are as long as one with a division, and in which nothing divides (`docs/evidence/m12/pause-200.txt`, `pause-2000.txt`):

| | | p50 | p99 | worst |
|---|---|---|---|---|
| 200 connected, 100 moving, 20 divisions | moved | 378 | 416 | 418 |
| | stayed | 49 | 65 | 66 |
| | nothing divides | 14 | 27 | 27 |
| | gate shut | 362 | 399 | 399 |
| 2,000 connected, 1,000 moving, 6 divisions | moved | 851 | 990 | 1,028 |
| | stayed | 363 | 551 | 568 |
| | nothing divides | 107 | 151 | 205 |
| | gate shut | 594 | 607 | 607 |

### With virtax 0.1.21, older and newer code in turn

27 December 2026, on `amoeba-2`, since the host of `amoeba` was busy. The final code and the older `b8eeff6` were measured in turn, because one run on `amoeba` the night before had been slower ([below](#what-is-left)). Before each run and during it [`e2e/quiet.py`](../e2e/quiet.py) looked whether the host left the server its processors: none was missing. All output is in [`m21`](evidence/m21).

200 connected, 100 moving, 20 divisions each, in the order in which they ran:

| | | p50 | p99 | worst |
|---|---|---|---|---|
| `b8eeff6` | moved | 419 | 484 | 491 |
| | stayed | 44 | 65 | 66 |
| | nothing divides | 16 | 27 | 28 |
| | gate shut | 406 | 457 | 457 |
| final code | moved | 407 | 483 | 484 |
| | stayed | 46 | 86 | 94 |
| | nothing divides | 15 | 29 | 30 |
| | gate shut | 395 | 464 | 464 |
| final code, again | moved | 417 | 488 | 491 |
| | stayed | 48 | 105 | 106 |
| | nothing divides | 17 | 51 | 51 |
| | gate shut | 399 | 459 | 459 |
| `b8eeff6`, again | moved | 406 | 470 | 471 |
| | stayed | 44 | 98 | 101 |
| | nothing divides | 15 | 30 | 31 |
| | gate shut | 390 | 447 | 447 |

2,000 connected, 1,000 moving, 6 divisions each:

| | | p50 | p99 | worst |
|---|---|---|---|---|
| `b8eeff6` | moved | 857 | 1,026 | 1,053 |
| | stayed | 333 | 525 | 526 |
| | nothing divides | 106 | 149 | 150 |
| | gate shut | 609 | 624 | 624 |
| final code | moved | 842 | 991 | 1,021 |
| | stayed | 351 | 513 | 533 |
| | nothing divides | 93 | 160 | 162 |
| | gate shut | 593 | 614 | 614 |

Between the two versions there is no difference that the next run would not turn around. With 200 connected `amoeba-2` is some 30 ms slower than `amoeba` was: virtax starts the daughter in 327 ms there and in 294 here. The README had the second run of the final code, the slower of the two, until the upgrade.

### With virtax 0.1.23

The same day, on the same server and under the same rule, after the upgrade. virtax changed how a point is written and how a machine is started from one. A cluster that is upgraded keeps the older release's [rules](virtax-notes.md#the-upgrade-to-0123) for an hour, so it was measured with both. The daemon is the same in all of them.

200 connected, 100 moving, 20 divisions each ([`m25/pause-200-plain.txt`](evidence/m25/pause-200-plain.txt), [`m25/pause-200.txt`](evidence/m25/pause-200.txt)):

| | | p50 | p99 | worst |
|---|---|---|---|---|
| rules 10 | moved | 433 | 517 | 520 |
| | stayed | 46 | 78 | 79 |
| | nothing divides | 16 | 31 | 37 |
| | gate shut | 420 | 498 | 498 |
| rules 12 | moved | 414 | 456 | 460 |
| | stayed | 55 | 109 | 111 |
| | nothing divides | 16 | 29 | 29 |
| | gate shut | 401 | 443 | 443 |

2,000 connected, 1,000 moving, 6 divisions each ([`m25/pause-2000-plain.txt`](evidence/m25/pause-2000-plain.txt), [`m25/pause-2000.txt`](evidence/m25/pause-2000.txt)):

| | | p50 | p99 | worst |
|---|---|---|---|---|
| rules 10 | moved | 1,026 | 6,409 | 6,410 |
| | stayed | 399 | 1,843 | 1,848 |
| | nothing divides | 103 | 131 | 136 |
| | gate shut | 784 | 3,842 | 3,842 |
| rules 12 | moved | 939 | 1,245 | 1,258 |
| | stayed | 413 | 715 | 756 |
| | nothing divides | 119 | 225 | 230 |
| | gate shut | 650 | 677 | 677 |
| rules 12, again | moved | 916 | 1,156 | 1,176 |
| | stayed | 411 | 623 | 637 |
| | nothing divides | 120 | 180 | 182 |
| | gate shut | 653 | 721 | 721 |

With 200 connected nothing is gained and nothing lost: 414 ms at p50 against 407 and 417 [with 0.1.21](#with-virtax-0121-older-and-newer-code-in-turn). The point is ready a little sooner, 49 ms after the capture and not 58 to 60, and the machine starts a little later, 335 ms and not 327 to 329.

With 2,000 it is slower: 939 and 916 ms against 857 and 842. Most of that is the start of a machine from the point, 572 and 576 ms and not 531 and 508. But the callers of the machine that nothing divides also waited longer, 119 and 120 ms and not 106 and 93, and that is not in a division at all. So part of it is the server or the hour. We did not run the old release again beside the new one, so we cannot say how much is virtax's.

The 6.4 s with rules 10 are one division of six, in which the point was ready only after 3.3 s. That is [the disk](#what-is-left), and it happened with 0.1.21 too.

## What it is made of

Of the 348 ms the gate is shut at p50, 273 are virtax starting the daughter and 54 are virtax writing the point to its pool. Everything of ours together is about 10: opening the gate and saying what was held takes 4, the daughter's first steps 5, writing her down 1.

## One at a time

Each line adds to the one above it, and was measured before the next was begun. The first is commit `0ea3e53`, `both-held.txt` is `a18e92e`, `written-ahead.txt` is `8274966`, and `after.txt` the commit after that. All files are in `docs/evidence/m7/`.

| | p50 | p99 | worst | |
|---|---|---|---|---|
| Before | 482 | 1,078 | 1,083 | `before.txt` |
| What callers say behind the gate is held, and said to the daughter when it opens | 446 | 962 | 972 | `hold.txt` |
| Her programs are attached while she is still being started, which took 40 ms afterwards | 420 | 808 | 931 | `early.txt` |
| What the daughter says behind the gate is held too | 412 | 639 | 640 | `both-held.txt` |
| The mother's memory is written to the pool once before the gate, so that behind it only what changed since is written | 406 | 463 | 472 | `written-ahead.txt` |
| The mother's memory is searched for generators before the gate; the daughter only writes at the places found | 364 | 561 | 563 | `after.txt` |

Holding what the callers say was the first idea, and by itself did little: the silence of the slowest ended with the daughter's retransmission timer, not with theirs. She lives, and answers, before the gate is open. What she says then was dropped, and she says it again only after 200 ms, then 400. Holding both is what helps. Leaving out the callers' half again made no difference to the silence, but to how long they wait for an answer: 853 ms at worst instead of 631 (`hers-held.txt`). So both stay.

### Opening by itself

The table above adds five changes up. What it is worth today to pass on what was held was measured by itself on 26 December: 20 divisions with the daemon as it was then, and 20 right after with one that throws all of it away when the gate opens (`cargo build --release -p amoebad --features without-open`, `docs/evidence/m12/pause-with-open.txt` and `pause-without-open.txt`).

| | | p50 | p99 | worst |
|---|---|---|---|---|
| Longest wait for an answer, those who moved | passed on | 367 | 422 | 423 |
| | thrown away | 415 | 424 | 446 |
| Silence, those who moved | passed on | 380 | 430 | 433 |
| | thrown away | 383 | 463 | 467 |
| Gate shut | passed on | 366 | 411 | 411 |
| | thrown away | 345 | 377 | 377 |

Thrown away, a question is asked again when the caller's timer runs out, and those run out about 415 ms after it was first asked. The gate now opens shortly before that, so little is lost by waiting. With a gate that is shut for longer than that, the next timer runs out much later. One series of each: differences of a few milliseconds mean nothing.

What a daughter says is let out by handing the packet to the kernel as if it had just come in at her tap (`BPF_PROG_TEST_RUN` with live frames). It passes our program and virtax's own like everything else she says.

The last line has one slow run of 20 in it, in which virtax took 471 ms to start the daughter instead of 273. Without that run the worst is 411. The same step measured with less priority for the search had 484 at worst (`searched-19.txt`).

## What it costs

- **A second point for each division**, for the second or so it takes. It holds what the mother changes meanwhile. From then on each page of her memory is slow to touch once, and a program that touches gigabytes all the time feels that more than the gate. The Minecraft worlds made 2 to 9 ticks a second for the 4 to 8 seconds in which the memory of their machine of 6 GiB was written down.
- **The search reads all memory of every process.** For 2 GiB that is 0.7 seconds of the mother's processor the first time. Right after a capture it is 22, because each page is then slow to touch once (`e2e/memory.py`, `docs/evidence/m7/memory.txt`). It takes a quarter of the processor while the program wants all of it, so a division right after another begins later: up to 62 seconds in the runs with 2 GiB. No gate is shut meanwhile, but a program that uses its memory all the time goes slower: four [Minecraft worlds](minecraft.md) made 16 to 19 ticks a second instead of 20 while they were searched. With the lowest priority a busy program starves it, and that is just when machines divide.
- **A division that is called off** takes longer to be forgotten than the others. What the mother says behind her gate is not held, since her daughter says all of it herself. If there is no daughter in the end, the callers wait for the mother's own timer: after a gate that was shut for 10 seconds they had heard nothing for 13.3. It has been 5 seconds at most since.
- **Between the search and the capture a program may make a new generator**, in a process or a thread that starts just then. Its copy in the daughter draws the same numbers until a second search in the background has found it.

## Rooms with callers from outside

Sixteen rooms behind one port, divided three times in four minutes, while players from a runner of GitHub's come and stay. Each player is told 30 times a second where they are, so the number of players sets the number of packets. The first line is from 26 December, when nobody had looked at that number. The next three ran one after the other in the night to 27 December, with virtax 0.1.21, and the last two at noon with 0.1.23 ([`m13/outside.txt`](evidence/m13/outside.txt), [`m21/outside-rooms.txt`](evidence/m21/outside-rooms.txt), [`m25/outside-rooms.txt`](evidence/m25/outside-rooms.txt)).

| Server | Players | Packets a second out, most | Dropped before the card | Gates shut for, ms | The longest any player heard nothing |
|---|---|---|---|---|---|
| `amoeba` | 1,060 | 13,300, in other runs with as many | not counted | 600, 2,600, 3,306 | 27 s |
| `amoeba-2` | 240 | 7,405 | 0 | 570, 533, 462 | 0.73 s, in a division |
| `amoeba-2` | 320 | 9,844 | 0 | 470, 442, 471 | 0.56 s, in a division |
| `amoeba-2` | 1,060 | 14,667 | 267,061 | 657, 1,674, 1,821 | 15.8 s, almost two minutes after the last division |
| `amoeba-2`, 0.1.23 | 320 | 9,801 | 0 | 500, 497, 451 | 0.66 s, in a division |
| `amoeba-2`, 0.1.23 | 1,060 | 14,198 | 229,395 | 821, 1,596, 2,220 | 12.0 s, more than two minutes after the last division |

Nobody was lost in any of them, and no room was split.

**Below what the server lets out, the silence is the division's own**: a gate that is shut for half a second, and the way there and back. **Above it, packets are dropped before the card**, with or without a division, and whoever loses some waits for the kernel to send them again, each time twice as long. The long silences are not those of the gates: both times the longest one began when nothing had divided for almost two minutes or longer.

Short calls went on beside the players, ten a second to a program in the machine and ten to the same program on the server itself, with no machine and no Amoeba before it. In the runs on `amoeba-2` every call into the machine was served. Of those to the server itself 19 of 3,702 were reset in the last run, with 1,060 players, and we do not know by whom:

| Players | In the machine, p50, p99, slowest | On the server itself |
|---|---|---|
| 240 | 362, 392, 1,307 ms | 361, 384, 399 ms |
| 320 | 298, 319, 949 ms | 299, 319, 379 ms |
| 1,060 | 660, 3,087, 64,241 ms | 715, 2,531, 3,967 ms |
| 320, 0.1.23 | 288, 307, 910 ms | 287, 306, 352 ms |
| 1,060, 0.1.23 | 861, 3,862, 16,980 ms | 917, 3,044, 6,264 ms |

## What is left

Starting a machine from a point, and waiting for the point to be ready, is virtax's. On a server that is not a virtual machine itself both are probably shorter. Two waits that virtax took out in 0.1.22 (2137 and 2160), and a point that no longer waits for the server's disk (2140), are in the numbers above. On our server they gained nothing that we could measure.

virtax's live Move holds a machine still for 31 ms at the median, by its own figures. Why that is another thing, and measured in another way, is in [`move.md`](move.md).

**Traffic from outside slows the server's disk.** In two runs with callers from outside a probe wrote 4 KiB and synced it, over and over. In 124 stretches of five seconds `eth0` passed more than 5,000 packets a second each way, and `fsync` took 105 ms: that is the middle one of their medians, and 138 the highest. In 167 stretches without traffic the highest was 4.0 ([`m13/disk.txt`](evidence/m13/disk.txt)). virtax writes a point down before the gate can open, so gates that are shut for half a second among callers on the same server were shut for up to 3.3 there ([`m13/outside.txt`](evidence/m13/outside.txt)). Why network and disk get in each other's way is below what we can see from inside a boxd machine.

**The server's way out is narrow.** `eth0` of `amoeba` never passed more than 13,300 packets a second (`m13/disk.txt`), and that of `amoeba-2` 14,667. What came faster waited 75 ms in its queue, and when that was full it was dropped. [What that does to players](#rooms-with-callers-from-outside) is above.

**A server that shares its processors.** `amoeba` is a virtual machine, and on the evening of 26 December its host gave much of it to others. From 19:03 UTC on up to 85% of the processors' time was missing ("steal"), and one read of 4 KiB from the disk took 23.9 seconds. A soak was under way ([`m19/soak-busy-host.txt`](evidence/m19/soak-busy-host.txt)). Its first 400 divisions were as always. Of all 1,000, 22 were called off since the daughter was not ready within 5 seconds, two never began since virtax did not answer or the machine still stood paused, and five had a step afterwards that took too long. By the rule of the test that is a failure. None of its 800 connections was lost, nor of 916,626 short ones, and nobody was told a wrong byte. The longest silence was 11.2 seconds.

The pause with 2,000 connected was longer that evening too, and to see whether that was our doing it was measured with the older version of `v0.1.0` in turn (`python3 e2e/pause.py 6 2000`, `m19/pause-2000-busy-host.txt`, `m19/busy-host-*.txt`). It was not:

| UTC | Version | Silence of those who moved, p50 | p99 | Gate shut, p50 |
|---|---|---|---|---|
| 18:48 | `b8eeff6` | 970 | 1,711 | 724 |
| 19:32 | `9eefe47`, which is `v0.1.0` | 1,094 | 1,523 | 933 |
| 19:35 | `b8eeff6` | 894 | 1,102 | 647 |
| 19:37 | `9eefe47` | 1,019 | 1,208 | 687 |
| 19:38 | `b8eeff6` | 1,024 | 1,859 | 832 |

**The server's disk sometimes stops.** In a soak on 26 December it did so twice in half an hour, and `e2e/freeze.py` saw it (`docs/evidence/m10/freezes.txt`). The disk had 67 to 151 writes to do, finished none of them for up to 4 seconds, and then all at once. The rest of the server went on: programs ran, sleeps ended in time, virtax's control node answered. Not the causes:

- Too much to write: 2 to 4 MiB were dirty, and 13 to 15 in writeback.
- virtax's module: no task waited in it.
- Memory or processors: nothing waited for memory, and the server above took at most 1% of the processors.

Whoever needed the disk waited: virtax, its storage server, and our probe, which reads and writes a file of its own. The requests had left the kernel of `amoeba`, so what held them is below it, in the disk that boxd gives the machine. Whether that is a fault or a limit cannot be seen from inside.

Without virtax's machines it did not happen, but that proves little. Four programs wrote 13 MiB each, synced it and rested for about a second, over and over, for 12 minutes: no freeze, and the slowest fsync of the probe took 143 ms (`docs/evidence/m10/writes.txt`). At two in 31 minutes, 12 quiet minutes come up almost every second time by chance. So we cannot say whether the disk also stops by itself, or only under what a soak does to it.

What it does to callers: the gate opens once the point is on the disk. One that was shut during the second stop opened after 4.8 seconds. Another reached 5 seconds, so that division was called off, and its callers had heard nothing for 7.6 seconds at worst. A division that has not shut its gate yet waits before it, and nobody notices.

Two more soaks on the same day saw it again, three times and twice for more than a second, and again no task waited in virtax's module. In the first of them a gate stayed shut for 8.8 seconds, and that was our own doing (`docs/evidence/m12/soak-before.txt`). The daughter was born after 0.7. Then the daemon wrote down that she is a member, in a file on the same disk, and waited for `fsync`. Nothing ended that wait after 5 seconds. The families are written down in `/run` now, which is memory. They are good for as long as the pinned maps are, and those go when the server starts anew. `e2e/divide.py frozen` stops the disk below the daemon for 12 seconds: its callers heard nothing for 11.8 seconds before, and the gate is shut for 0.5 now (`frozen-before.txt`, `frozen.txt`).

In the second the disk stopped while a point was being written, and that is virtax's. The division was called off after 5 seconds, and its callers had heard nothing for 7.2 at worst. Writing her down took 2.7 ms at most in 1,000 divisions (`docs/evidence/m12/soak.txt`).

The five times on 25 December, of 5 to 12 seconds, looked the same from outside (`docs/evidence/m7/soak-stalled.txt`). Nothing recorded the disk then, so we do not know that it was the same.
