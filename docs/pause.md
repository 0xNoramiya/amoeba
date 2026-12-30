<!-- SPDX-License-Identifier: Apache-2.0 -->
# The pause

While a machine divides, the callers who move receive nothing from the moment the gate shuts until their new machine sends to them. These are our laboratory notes on that pause: how long it takes, what it is made of, and what was tried to shorten it.

A *silence* is a time in which a caller receives nothing. The tables give the longest one of each caller.

**The figures in the README are those of v0.4.1 with virtax 0.1.24, and are in the [evaluation](evaluation.md#how-long-do-callers-wait).** The newest here are in [With virtax 0.1.23](#with-virtax-0123), from the server `amoeba-2`. The sections before it show how the code got there, with virtax 0.1.21 and mostly on `amoeba`.

All numbers are from `e2e/pause.py`. `amoeba` has 8 processors and 32 GiB, `amoeba-2` has 16 and as much memory. Both are virtual machines themselves, so virtax's machines run one level deeper than they would on a physical server. 200 callers in a machine on the same server ask without a pause, and the program they ask sends something of its own on each connection four times a second. In each of 20 divisions 100 of them move. The numbers are milliseconds, over all callers of all runs. The first table is from `amoeba`, 25 December 2026, before and after [the changes below](#one-at-a-time):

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

A connection that no division touches is silent too, between one answer and the next. How long was not measured then. It is in the last table of this section. Two measurements of the same code differ, mostly in the tail: an earlier one of "before" had 452, 786 and 793 (`docs/evidence/m7/before-first.txt`). No caller was lost in any run on this page.

The same measurement on the finished code, a day later: those who moved were silent for 372 ms at p50, 444 at p99 and 449 at worst, those who stayed for 49, 124 and 129, and the gate was shut for 359, 395 and 395 (`docs/evidence/m10/pause.txt`). Nothing was done to the pause in between, so the difference comes from the server.

A program that holds 2 GiB of memory could not be divided at all before: the daughter took longer than the 10 seconds a gate may stay shut. Now those who move are silent for 406 ms at p50 and 473 at worst, over 6 divisions.

With 2,000 connected and 1,000 of them moving, over 6 divisions, those who move are silent for 841 ms at p50, 1,019 at p99 and 1,029 at worst (`python3 e2e/pause.py 6 2000`, 25 December 2026, `docs/evidence/m7/2000-callers.txt`). The gate is shut for 571 ms at p50 and 603 at worst. The rest is due to the program: 2,000 callers who ask without a pause are more than it keeps up with on its one processor. Those who stay are silent for 380 ms at p50, 540 at p99 and 555 at worst.

Since then a division also keeps groups together (`docs/divide.md`). This was measured with that, on 26 December (`docs/evidence/m11/pause.txt`):

| | | p50 | p99 | worst |
|---|---|---|---|---|
| 200 connected, 100 moving, 20 divisions | moved | 368 | 569 | 569 |
| | stayed | 49 | 88 | 91 |
| | gate shut | 348 | 558 | 558 |
| 2,000 connected, 1,000 moving, 6 divisions | moved | 812 | 1,033 | 1,075 |
| | stayed | 340 | 571 | 593 |
| | gate shut | 568 | 600 | 600 |

The 569 come from one slow division of the 20, in which virtax took 488 ms to start the daughter instead of 276. Without it the worst is 410.

This is the code of `v0.1.0`, on the same day. From here on the test also has 10 runs (3 with 2,000 connected) that are as long as one with a division, but in which nothing divides (`docs/evidence/m12/pause-200.txt`, `pause-2000.txt`):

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

27 December 2026, on `amoeba-2`, since the host of `amoeba` was busy. The final code and the older `b8eeff6` were measured in turn, because one run on `amoeba` the night before had been slower ([below](#what-is-left)). Before and during each run [`e2e/quiet.py`](../e2e/quiet.py) checked whether the host gave the server all of its processors. It did. All output is in [`m21`](evidence/m21).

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

Between the two versions we see no difference that a further run could not reverse. With 200 connected `amoeba-2` is some 30 ms slower than `amoeba` was: virtax starts the daughter in 327 ms on `amoeba-2` and in 294 on `amoeba`. Until the upgrade the README had the second run of the final code, the slower of the two.

### With virtax 0.1.23

This was measured on the same day, on the same server and under the same rule, after the upgrade. virtax changed how a point is written and how a machine is started from one. A cluster that is upgraded keeps the older release's [rules](virtax-notes.md#the-upgrade-to-0123) for an hour, so it was measured with both. The daemon is the same in all of them.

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

With 200 connected the new release is neither faster nor slower: 414 ms at p50 against 407 and 417 [with 0.1.21](#with-virtax-0121-older-and-newer-code-in-turn). The point is ready a little sooner, 49 ms after the capture instead of 58 to 60, and the machine takes a little longer to start, 335 ms instead of 327 to 329.

With 2,000 it is slower: 939 and 916 ms against 857 and 842. Most of that is the start of a machine from the point, 572 and 576 ms instead of 531 and 508. But callers also waited longer in the runs in which nothing divides, 119 and 120 ms instead of 106 and 93. So part of it comes from the server or the time of day. We did not run the old release again beside the new one, so we cannot say how much of it is due to virtax.

The 6.4 s with rules 10 come from one division of six, in which the point was ready only after 3.3 s. The cause is [the disk](#what-is-left), and it happened with 0.1.21 too.

## What it is made of

This is for the first table's "after". Of the 348 ms the gate is shut at p50, virtax takes 273 to start the daughter and 54 to write the point to its pool. Amoeba's own steps take about 10 together: 4 to open the gate and send what was held, 5 for the daughter's first steps, 1 to record the daughter as a member.

## One at a time

Each line adds to the one above it, and was measured before the next was begun. The first is commit `0ea3e53`, `both-held.txt` is `a18e92e`, `written-ahead.txt` is `8274966`, and `after.txt` the commit after that. All files are in `docs/evidence/m7/`.

| | p50 | p99 | worst | |
|---|---|---|---|---|
| Before | 482 | 1,078 | 1,083 | `before.txt` |
| What callers send while the gate is shut is held, and passed to the daughter when it opens | 446 | 962 | 972 | `hold.txt` |
| The daughter's eBPF programs are attached while it is still being started. Before, that came afterwards and took 40 ms | 420 | 808 | 931 | `early.txt` |
| What the daughter sends while the gate is shut is held too | 412 | 639 | 640 | `both-held.txt` |
| The mother's memory is written to the pool once before the gate, so that while it is shut only what changed since is written | 406 | 463 | 472 | `written-ahead.txt` |
| The mother's memory is searched for random number generators before the gate, and the daughter only writes at the places found | 364 | 561 | 563 | `after.txt` |

Holding what the callers send was the first idea, and by itself it did little: the silence of the slowest ended with the daughter's retransmission timer, not with the caller's. The daughter runs, and answers, before the gate is open. What it sent then was dropped, and it sends that again only after 200 ms, then 400. Holding both directions is what helps. Leaving out the callers' direction again made no difference to the silence, but it did to how long they wait for an answer: 853 ms at worst instead of 631 (`hers-held.txt`). So both stay.

### Opening by itself

The table above adds up five changes. How much one of them, passing on what was held, still gains was measured by itself on 26 December: 20 divisions with the daemon as it was then, and right after that 20 with a daemon that throws all of it away when the gate opens (`cargo build --release -p amoebad --features without-open`, `docs/evidence/m12/pause-with-open.txt` and `pause-without-open.txt`).

| | | p50 | p99 | worst |
|---|---|---|---|---|
| Longest wait for an answer, those who moved | passed on | 367 | 422 | 423 |
| | thrown away | 415 | 424 | 446 |
| Silence, those who moved | passed on | 380 | 430 | 433 |
| | thrown away | 383 | 463 | 467 |
| Gate shut | passed on | 366 | 411 | 411 |
| | thrown away | 345 | 377 | 377 |

If a question is thrown away, the caller sends it again when its timer runs out, about 415 ms after it was first sent. The gate now opens shortly before that, so little is lost by waiting. If the gate is shut for longer than that, the next timer runs out much later. There is one series of each, so differences of a few milliseconds mean nothing.

What a daughter sent while the gate was shut is let out by handing the packet to the kernel as if it had just come in at the daughter's tap (`BPF_PROG_TEST_RUN` with live frames). It passes our program and virtax's own like everything else the daughter sends.

The last line of the table [above](#one-at-a-time) has one slow run of 20 in it, in which virtax took 471 ms to start the daughter instead of 273. Without that run the worst is 411. The same step measured with less priority for the search had 484 at worst (`searched-19.txt`).

## What it costs

- **A second point for each division**, for the second or so it takes. It holds what the mother changes meanwhile. From then on each page of the mother's memory is slow to touch once. For a program that touches gigabytes all the time that costs more than the gate. The Minecraft worlds made 2 to 9 ticks a second for the 4 to 8 seconds in which the memory of their machine of 6 GiB was written down.
- **The search reads all memory of every process.** For 2 GiB that is 0.7 seconds of the mother's processor the first time. Right after a capture it is 22 seconds, because each page is then slow to touch once (`e2e/memory.py`, `docs/evidence/m7/memory.txt`). It takes a quarter of the processor while the program wants all of it, so a division right after another begins later: up to 62 seconds in the runs with 2 GiB. No gate is shut meanwhile, but a program that uses its memory all the time goes slower: four [Minecraft worlds](minecraft.md) made 16 to 19 ticks a second instead of 20 while they were searched. The search does not have the lowest priority, because a busy program would then starve it, and machines divide just when they are busy.
- **A division that is called off** has a longer effect than the others. What the mother sends while the gate is shut is not held, since the daughter sends all of it itself. If there is no daughter in the end, the callers wait for the mother's own timer: after a gate that was shut for 10 seconds they had received nothing for 13.3. Since then a gate is shut for 5 seconds at most.
- **Between the search and the capture a program may make a new generator**, in a process or a thread that starts just then. Its copy in the daughter draws the same numbers until a second search in the background has found it.

## Rooms with callers from outside

Sixteen rooms behind one port are divided three times in four minutes, while players from a GitHub runner come and stay. Each player is told 30 times a second where they are, so the number of players sets the number of packets. The first line is from 26 December, when we had not yet looked at that number. The next three ran one after the other in the night to 27 December, with virtax 0.1.21, and the last two at noon with 0.1.23 ([`m13/outside.txt`](evidence/m13/outside.txt), [`m21/outside-rooms.txt`](evidence/m21/outside-rooms.txt), [`m25/outside-rooms.txt`](evidence/m25/outside-rooms.txt)).

| Server | Players | Packets a second out, most | Dropped before the network card | Gates shut for, ms | The longest silence of any player |
|---|---|---|---|---|---|
| `amoeba` | 1,060 | 13,300, in other runs with as many | not counted | 600, 2,600, 3,306 | 27 s |
| `amoeba-2` | 240 | 7,405 | 0 | 570, 533, 462 | 0.73 s, in a division |
| `amoeba-2` | 320 | 9,844 | 0 | 470, 442, 471 | 0.56 s, in a division |
| `amoeba-2` | 1,060 | 14,667 | 267,061 | 657, 1,674, 1,821 | 15.8 s, almost two minutes after the last division |
| `amoeba-2`, 0.1.23 | 320 | 9,801 | 0 | 500, 497, 451 | 0.66 s, in a division |
| `amoeba-2`, 0.1.23 | 1,060 | 14,198 | 229,395 | 821, 1,596, 2,220 | 12.0 s, more than two minutes after the last division |

No player was lost in any of them, and no room was split.

**As long as the server can send all packets, the silence comes from the division**: a gate that is shut for half a second, and the way there and back. **With more packets than that, some are dropped before the network card**, with or without a division, and a player who loses some waits for the kernel to send them again, each time twice as long. The long silences do not come from the gates: both times the longest one began when nothing had divided for almost two minutes or longer.

Short calls went on beside the players, ten a second to a program in the machine and ten to the same program on the server itself, with no machine and no Amoeba in between. In the runs on `amoeba-2` every call into the machine was served. Of those to the server itself 19 of 3,702 were reset in the last run, with 1,060 players, and we do not know by whom:

| Players | In the machine, p50, p99, slowest | On the server itself |
|---|---|---|
| 240 | 362, 392, 1,307 ms | 361, 384, 399 ms |
| 320 | 298, 319, 949 ms | 299, 319, 379 ms |
| 1,060 | 660, 3,087, 64,241 ms | 715, 2,531, 3,967 ms |
| 320, 0.1.23 | 288, 307, 910 ms | 287, 306, 352 ms |
| 1,060, 0.1.23 | 861, 3,862, 16,980 ms | 917, 3,044, 6,264 ms |

## What is left

What is left is mostly virtax's work: starting a machine from a point, and waiting for the point to be ready. On a server that is not a virtual machine itself both are probably shorter. Two waits that virtax took out in 0.1.22 (2137 and 2160), and a point that no longer waits for the server's disk (2140), are in the numbers above. On our server they gained nothing that we could measure.

virtax's live Move holds a machine still for 31 ms at the median, by its own figures. Why that is a different quantity, and measured in a different way, is in [`move.md`](move.md).

**Traffic from outside slows the server's disk.** In two runs with callers from outside a probe wrote 4 KiB and synced it, over and over. In 124 stretches of five seconds `eth0` passed more than 5,000 packets a second each way, and there `fsync` took 105 ms: that is the middle one of their medians, and the highest is 138. In 167 stretches without traffic the highest was 4.0 ([`m13/disk.txt`](evidence/m13/disk.txt)). virtax writes a point to the disk before the gate can open. So gates that are shut for half a second when the callers are on the same server were shut for up to 3.3 seconds there ([`m13/outside.txt`](evidence/m13/outside.txt)). Why network and disk slow each other down cannot be seen from inside a boxd machine.

**The server sends only so many packets a second.** `eth0` of `amoeba` never passed more than 13,300 packets a second (`m13/disk.txt`), and that of `amoeba-2` 14,667. Packets beyond that waited 75 ms in its queue, and when that was full they were dropped. [What that does to players](#rooms-with-callers-from-outside) is above.

**A server that shares its processors.** `amoeba` is a virtual machine, and on the evening of 26 December its host gave much of its processor time to others. From 19:03 UTC on up to 85% of the processors' time was missing ("steal"), and one read of 4 KiB from the disk took 23.9 seconds. A soak was under way ([`m19/soak-busy-host.txt`](evidence/m19/soak-busy-host.txt)). Its first 400 divisions were as usual. Of all 1,000, 22 were called off because the daughter was not ready within 5 seconds, two never began because virtax did not answer or the machine was still paused, and five had a step afterwards that took too long. By the rule of the test the soak failed. Of 917,426 connections, 800 at a time, none was lost, and no caller got a wrong answer. The longest silence was 11.2 seconds.

The pause with 2,000 connected was longer that evening too. To see whether our newer code was the reason, it was measured in turn with the older version of `v0.1.0` (`python3 e2e/pause.py 6 2000`, `m19/pause-2000-busy-host.txt`, `m19/busy-host-*.txt`). It was not:

| UTC | Version | Silence of those who moved, p50 | p99 | Gate shut, p50 |
|---|---|---|---|---|
| 18:48 | `b8eeff6` | 970 | 1,711 | 724 |
| 19:32 | `9eefe47`, which is `v0.1.0` | 1,094 | 1,523 | 933 |
| 19:35 | `b8eeff6` | 894 | 1,102 | 647 |
| 19:37 | `9eefe47` | 1,019 | 1,208 | 687 |
| 19:38 | `b8eeff6` | 1,024 | 1,859 | 832 |

**The server's disk sometimes stops.** In a soak on 26 December it did so twice in half an hour, and `e2e/freeze.py` saw it (`docs/evidence/m10/freezes.txt`). The disk had 67 to 151 writes to do, finished none of them for up to 4 seconds, and then all at once. The rest of the server went on: programs ran, sleeps ended in time, virtax's control node answered. These are not the causes:

- Too much to write: 2 to 4 MiB were dirty, and 13 to 15 in writeback.
- virtax's module: no task waited in it.
- Memory or processors: nothing waited for memory, and the server above took at most 1% of the processors.

Every program that needed the disk waited: virtax, its storage server, and our probe, which reads and writes a file of its own. The requests had left the kernel of `amoeba`, so what held them up is below it, in the disk that boxd gives the machine. Whether that is a fault or a limit cannot be seen from inside.

Without virtax's machines it did not happen, but that proves little. Four programs wrote 13 MiB each, synced it and rested for about a second, over and over, for 12 minutes: no freeze, and the slowest fsync of the probe took 143 ms (`docs/evidence/m10/writes.txt`). At two freezes in 31 minutes, 12 minutes without one occur by chance almost every second time. So we cannot say whether the disk also stops by itself, or only under the load of a soak.

This is what it does to callers. The gate opens once the point is on the disk. A gate that was shut during the second stop opened after 4.8 seconds. Another reached 5 seconds, so that division was called off, and its callers had received nothing for 7.6 seconds at worst. A division that has not shut its gate yet waits before it does, and no caller notices.

Two more soaks on the same day saw it again, three times and twice for more than a second, and again no task waited in virtax's module. In the first of them a gate stayed shut for 8.8 seconds, and that was a fault of ours (`docs/evidence/m12/soak-before.txt`). The daughter was running after 0.7. Then the daemon recorded it as a member, in a file on the same disk, and waited for `fsync`. Nothing ended that wait after 5 seconds. Now the families are recorded in `/run`, which is memory. The records are valid for as long as the pinned maps are, and those are gone when the server restarts. `e2e/divide.py frozen` stops the disk below the daemon for 12 seconds: before this change its callers received nothing for 11.8 seconds, and now the gate is shut for 0.5 (`frozen-before.txt`, `frozen.txt`).

In the second the disk stopped while virtax was writing a point. That is not in our code. The division was called off after 5 seconds, and its callers had received nothing for 7.2 at worst. Recording the daughter took 2.7 ms at most in 1,000 divisions (`docs/evidence/m12/soak.txt`).

The five stops on 25 December, of 5 to 12 seconds, looked the same from outside (`docs/evidence/m7/soak-stalled.txt`). Nothing recorded the disk then, so we do not know whether they were the same.
