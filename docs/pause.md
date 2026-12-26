<!-- SPDX-License-Identifier: Apache-2.0 -->
# The pause

While a machine divides, the callers who move hear nothing from the moment the gate shuts until their new machine speaks to them. This is how long that takes, what it is made of, and what was tried to shorten it.

All numbers are from `e2e/pause.py` on `amoeba`: 8 processors, 32 GiB, itself a virtual machine, so virtax's machines run one level deeper than they would on a server of your own. 200 callers in a machine on the same server ask without a pause and are sent 30 ticks a second; in each of 20 divisions 100 of them move. Milliseconds, over all callers of all runs, 25 December 2026.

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

A connection nothing happens to is silent for 33 ms, from one tick to the next. Two measurements of the same code differ, mostly in the tail: an earlier one of "before" had 452, 786 and 793 (`docs/evidence/m7/before-first.txt`). Nobody was lost in any run on this page.

A program that holds 2 GiB of memory could not be divided at all before: her daughter took longer than the 10 seconds a gate may stay shut. Now those who move are silent for 406 ms at p50 and 473 at worst, over 6 divisions.

With 2,000 callers, more than the test server keeps up with on its one processor, those who stay are silent for 380 ms at p50 anyway. Those who move: 841 at p50, 1,029 at worst.

## What it is made of

Of the 348 ms the gate is shut at p50, 273 are virtax starting the daughter and 54 are virtax writing the point to its pool. Everything of ours together is about 10: opening the gate and saying what was held takes 4, the daughter's first steps 5, writing her down 1.

## One at a time

Each line adds to the one above it, and was measured before the next was begun. The first is commit `1fd4be6`, `both-held.txt` is `9946a20`, `written-ahead.txt` is `6ecd147`, and `after.txt` the commit after that. All files are in `docs/evidence/m7/`.

| | p50 | p99 | worst | |
|---|---|---|---|---|
| Before | 482 | 1,078 | 1,083 | `before.txt` |
| What callers say behind the gate is held, and said to the daughter when it opens | 446 | 962 | 972 | `hold.txt` |
| Her programs are attached while she is still being started, which took 40 ms afterwards | 420 | 808 | 931 | `early.txt` |
| What the daughter says behind the gate is held too | 412 | 639 | 640 | `both-held.txt` |
| The mother's memory is written to the pool once before the gate, so that behind it only what changed since is written | 406 | 463 | 472 | `written-ahead.txt` |
| The mother's memory is searched for generators before the gate; the daughter only writes at the places found | 364 | 561 | 563 | `after.txt` |

Holding what the callers say was the first idea, and by itself did little: the silence of the slowest ended with the daughter's retransmission timer, not with theirs. She lives, and answers, before the gate is open. What she says then was dropped, and she says it again only after 200 ms, then 400. Holding both is what helps. Leaving out the callers' half again made no difference to the silence, but to how long they wait for an answer: 853 ms at worst instead of 631 (`hers-held.txt`). So both stay.

What a daughter says is let out by handing the packet to the kernel as if it had just come in at her tap (`BPF_PROG_TEST_RUN` with live frames). It passes our program and virtax's own like everything else she says.

The last line has one slow run of 20 in it, in which virtax took 471 ms to start the daughter instead of 273. Without that run the worst is 411. The same step measured with less priority for the search had 484 at worst (`searched-19.txt`).

## What it costs

- **A second point for each division**, for the second or so it takes. It holds what the mother changes meanwhile.
- **The search reads all memory of every process.** For 2 GiB that is 0.7 seconds of the mother's processor the first time. Right after a capture it is 22, because each page is then slow to touch once (`e2e/memory.py`, `docs/evidence/m7/memory.txt`). It takes a quarter of the processor while the program wants all of it, so a division right after another begins later: up to 62 seconds in the runs with 2 GiB. Nobody waits meanwhile. With the lowest priority a busy program starves it, and that is just when machines divide.
- **A division that is called off** takes longer to be forgotten than the others. What the mother says behind her gate is not held, since her daughter says all of it herself. If there is no daughter in the end, the callers wait for the mother's own timer: after a gate that was shut for 10 seconds they had heard nothing for 13.3. It has been 5 seconds at most since.
- **Between the search and the capture a program may make a new generator**, in a process or a thread that starts just then. Its copy in the daughter draws the same numbers until a second search in the background has found it.

## What is left

Starting a machine from a point, and waiting for the point to be ready, is virtax's. On a server that is not a virtual machine itself both are probably shorter: virtax's README gives 90 ms for a start from a point, where we see 273. We have not measured it.

**The server sometimes stands still.** In one of two soaks nothing on it was answered for 5 to 12 seconds, five times within six minutes: neither virtax's control node, nor the guests, nor the next start. Three divisions were called off for it, and four went through with the gate shut for 5 to 9 seconds. Nobody lost a connection, but some waited for 15 seconds. It did not happen again in the second soak, and we do not know the cause (`docs/evidence/m7/soak-stalled.txt`).
