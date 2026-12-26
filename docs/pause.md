<!-- SPDX-License-Identifier: Apache-2.0 -->
# The pause

While a machine divides, the callers who move hear nothing from the moment the gate shuts until their new machine speaks to them. This is how long that takes, what it is made of, and what was tried to shorten it.

All numbers are from `e2e/pause.py` on `amoeba`: 8 processors, 32 GiB, itself a virtual machine, so virtax's machines run one level deeper than they would on a server of your own. 200 callers in a machine on the same server ask without a pause, and the server says something of its own on each connection four times a second; in each of 20 divisions 100 of them move. Milliseconds, over all callers of all runs, 25 December 2026.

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

And with the code as it is now, on the same day. These are the figures in the README. Now the test also has 10 runs (3 with 2,000 connected) that are as long as one with a division, and in which nothing divides (`docs/evidence/m12/pause-200.txt`, `pause-2000.txt`):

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

- **A second point for each division**, for the second or so it takes. It holds what the mother changes meanwhile.
- **The search reads all memory of every process.** For 2 GiB that is 0.7 seconds of the mother's processor the first time. Right after a capture it is 22, because each page is then slow to touch once (`e2e/memory.py`, `docs/evidence/m7/memory.txt`). It takes a quarter of the processor while the program wants all of it, so a division right after another begins later: up to 62 seconds in the runs with 2 GiB. Nobody waits meanwhile. With the lowest priority a busy program starves it, and that is just when machines divide.
- **A division that is called off** takes longer to be forgotten than the others. What the mother says behind her gate is not held, since her daughter says all of it herself. If there is no daughter in the end, the callers wait for the mother's own timer: after a gate that was shut for 10 seconds they had heard nothing for 13.3. It has been 5 seconds at most since.
- **Between the search and the capture a program may make a new generator**, in a process or a thread that starts just then. Its copy in the daughter draws the same numbers until a second search in the background has found it.

## What is left

Starting a machine from a point, and waiting for the point to be ready, is virtax's. On a server that is not a virtual machine itself both are probably shorter: virtax's README gives 90 ms for a start from a point, where we see 273. We have not measured it. Three changes that shorten these two steps are in virtax's main branch since 25 December and in no release yet: pull requests 2137, 2140 and 2160 ([`docs/virtax-notes.md`](virtax-notes.md)). We stay with 0.1.21 and have not tried them.

virtax's live Move holds a machine still for 31 ms at the median, by its own figures. Why that is another thing, and measured in another way, is in the [README](../README.md#move-and-amoeba).

**Traffic from outside slows the server's disk.** In two runs with callers from outside a probe wrote 4 KiB and synced it, over and over. In 124 stretches of five seconds `eth0` passed more than 5,000 packets a second each way, and `fsync` took 105 ms: that is the middle one of their medians, and 138 the highest. In 167 stretches without traffic the highest was 4.0 ([`m13/disk.txt`](evidence/m13/disk.txt)). virtax writes a point down before the gate can open, so gates that are shut for half a second among callers on the same server were shut for up to 3.3 there ([`m13/outside.txt`](evidence/m13/outside.txt)). Why network and disk get in each other's way is below what we can see from inside a boxd machine.

**The server's way out is narrow.** `eth0` never passed more than 13,300 packets a second (`m13/disk.txt`). What came faster waited 75 ms in its queue, and when that was full it was dropped. Whoever loses packets there waits for the kernel to send them again.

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
