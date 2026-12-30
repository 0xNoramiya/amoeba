<!-- SPDX-License-Identifier: Apache-2.0 -->
# Two servers: what a second one would bring

All members of a family live on one server. This page is what we measured before asking whether a daughter could live on another one. **Nothing here is built.** The results of 27 December 2026, with what virtax does by itself between two servers:

- **virtax's own Move is good**: 20 Moves with 100 callers each, none lost, and the longest silence of a caller was 238 ms at p99.
- **Our game gains no 20% from a second server.** With 10,000 players it made 28.5 ticks a second on one server and 29.1 on two, which is 2% more.
- **Small packets between the servers are good**: at most 0.035% lost at 30,000 a second each way.
- **A machine can start from a point on the other server**, and takes 0.3 to 1.1 s longer.

## Setup

| | |
|---|---|
| Servers | `amoeba` with 8 processors, `amoeba-2` with 16, both with 32 GiB. Both are boxd machines in Frankfurt |
| virtax | 0.1.21. On 26 December 2026 a cluster of its own on each server, on 27 December one cluster with both servers as its workers, and the pool over NVMe/TCP on `amoeba-2` |
| Amoeba | only in the pause test with the shared pool. In all other tests nothing of Amoeba runs |
| Quiet hosts | on 27 December both servers at once, by the rule in [`e2e/quiet.py`](../e2e/quiet.py) with 0.96 processors. A run in which either turns busy does not count |
| Tests | [`e2e/pool-target.sh`](../e2e/pool-target.sh), [`e2e/between.py`](../e2e/between.py), [`e2e/servers.py`](../e2e/servers.py) |

For a daughter to start on another server, the point it starts from has to be readable there. virtax can keep its pool in an NVMe namespace over TCP. The kernels of boxd's machines have no NVMe target, so `e2e/pool-target.sh` starts SPDK's, a program that keeps one processor busy.

## How it was measured

This section was written on 27 December 2026, before any of the four tests ran. The question behind it: would callers gain anything if a daughter could live on the other server? None of this needs code of ours.

**1. virtax's own Move.** 100 callers in a machine on one server ask a machine without a pause, and that machine sends something of its own four times a second on each connection, as in the [pause test](pause.md). It is moved while they do, 20 times, ten each way, with new callers each time. It counts as good if no caller is lost, hangs or gets a wrong byte, and the longest silence of a caller is under 300 ms at p99, over all callers and Moves.

**2. The arena, with the second server and without.** "Gains 20%" is measured like this:

- *What is compared.* The best that `amoeba` does alone, and not one machine alone. That is the better of two arrangements: 16 rooms in 8 arena machines, or in 16. Against it stand 16 machines with a room each, 8 on `amoeba` and 8 on `amoeba-2`. 16 is as far as dividing can go with 16 rooms, since a room is never split.
- *What stays the same.* The players, the rooms, and where the players are: in one machine on `amoeba`, so that everything they send and receive passes there, as it would with a daughter of ours.
- *How many players.* The first of 2,000, 3,000, 4,000, 5,000 and 6,000 with whom `amoeba` alone, with 8 machines, stays under 24 ticks a second. The game never makes more than 30, so below that a gain of 20% can be seen, and above it `amoeba` is not full. The number is found first and then stays.
- *What is measured.* The ticks a second that a player receives, as the mean over all players and 30 seconds, after 15 seconds to settle. Three pairs, in the order without, with, with, without, without, with.
- *What counts as a gain.* The middle one of the three ratios is 1.20 or more, and none is below 1. No player may be lost.
- *What it does not show.* These players are on the first server. Players from outside also need its network card, and `amoeba` never let out more than 13,300 packets a second: 443 players at 30 ticks a second. If that holds, this arena can never fill the processors of `amoeba` with players from outside, and a second server helps only programs that work more for each packet.

*Added at 05:50 UTC, after the first runs.* With 2,000, 3,000, 4,000, 5,000 and 6,000 players `amoeba` alone, with 8 machines, made 30.0 ticks a second each time. So the number of players was not found, and by the definition above there is nothing to gain up to 6,000. At 6,000 its processors were 92% busy. The search goes on by the same rule with 7,000, 8,000, 9,000 and 10,000, and everything else stays as it was written. The machine with the players gets all 8 processors of `amoeba` from here on, since at 7,000 it used 3.3 of the 4 it had, and would have been the limit itself. The result is told as what it is: found beyond the range that was set first.

**3. Small packets between the servers.** 30,000 UDP packets a second each way at the same time, 60 bytes of content each, for a minute. It counts as good if less than 0.1% are lost, each way.

**4. A start from a point on the other server.** A machine that holds 100 MiB is captured on one server and started on the other, ten times each way, beside as many starts on its own server. There is no limit to pass: it says what the pause would be if a daughter began its life on the other server.

## Results

### The day before: a pool over the network

26 December 2026, all on `amoeba-2`, virtax 0.1.21. The SPDK target served a file on `amoeba-2`'s disk to virtax on `amoeba-2` itself. `python3 e2e/pause.py 20`: 200 callers connected, 100 moving, 20 divisions each, milliseconds ([`m15`](evidence/m15)):

| | | p50 | p99 | worst |
|---|---|---|---|---|
| Pool in a file | silence of those who moved | 433 | 550 | 552 |
| | gate shut | 423 | 464 | 464 |
| Pool over TCP | silence of those who moved | 398 | 446 | 447 |
| | gate shut | 382 | 433 | 433 |
| The same once more | silence of those who moved | 395 | 444 | 451 |
| | gate shut | 381 | 429 | 429 |

So the pause is not longer. It was about 35 ms shorter, nearly all of it in virtax's start of the daughter. We did not look for the reason, and there is one run with the file only. The steps that write, "capture" and "point ready", took 2 and 60 to 68 ms with either.

This says nothing yet about a pool on the *other* server: there each access also takes the way between them, 7 ms and back.

### The day before: the network between the servers

boxd's private network, one hop, 26 December 2026, by `e2e/between.py`, `ping` and iperf3. The ports are those virtax 0.1.21 uses between servers, from its source ([`m15`](evidence/m15)).

| | |
|---|---|
| TCP 7400 (control), 7401 (nodes), 7402 (replicas), 7403 (workers, Move), 4420 (NVMe) | open, both ways |
| UDP 6082 (Geneve, the packets between machines) | arrives |
| UDP 4789 (VXLAN, only for EVPN fabrics) and 40000 | answered, both ways |
| Largest packet that arrives whole | **1,370 bytes**, with headers. virtax expects 1,500 |
| Round trip | 7.2 ms at the mean, 7.0 to 7.8 over 100 |
| One TCP connection | 2.25 Gbit/s from `amoeba` to `amoeba-2`, 0.51 back |
| Eight | 3.37 and 2.41 Gbit/s |
| UDP, 1 Gbit/s asked, packets of 1,370 bytes | 0.5% lost |
| UDP, the same, packets of 1,500 bytes | 2.6% lost, each sent in two pieces |

Two things follow for whoever tries it:

- virtax's machines send packets of up to 1,450 bytes and virtax wraps them for the way, so the full ones do not fit in 1,370. virtax does not forbid cutting them, so they arrive, in two pieces each. That costs speed, and one lost piece loses both. Smaller packets in the machines would avoid it.
- A caller of a daughter on the other server would wait 7 ms longer for each answer if the packets still came in at the first machine's door.

### What came out

27 December 2026, one virtax 0.1.21 cluster with both servers as its workers, both hosts quiet by the rule ([`m23`](evidence/m23)).

**The cluster.** `virtax-install up` made it at the first try, in 75 s. Before that its dry run refused two things. A pool in a file cannot be used by more than one worker. And no node may have an address inside the block of the machines, 10.64.0.0/10. The control node shares `amoeba-2` with a worker, and since each node wants an address of its own there is a VXLAN with two private addresses between the servers for it.

**Do machines on the two servers reach each other?** Yes: 8.0 ms there and back at the mean, and 100 connections for five seconds without a fault ([`reach.txt`](evidence/m23/reach.txt)). Packets of 1,450 bytes arrive too, in two pieces each.

**1. Move: good.** 20 Moves with 100 callers each ([`move.txt`](evidence/m23/move.txt), [`held-still.txt`](evidence/m23/held-still.txt)). No caller was lost, hung or got a wrong byte. More in [`move.md`](move.md).

| 20 Moves, ten each way, ms | p50 | p99 | worst |
|---|---|---|---|
| Longest silence of a caller | 164 | 238 | 441 |
| virtax held the machine still | 68 | | 73 |

Before the run that counts the test itself had two faults: its callers asked four at a time, which is too few when an answer takes 8 ms, and its first round after a start was slow for reasons of its own. Both are mended, and the first round does not count.

**2. The arena: no gain of 20%.** Ticks a second with all machines on `amoeba`, one run for each number ([`arena.txt`](evidence/m23/arena.txt)). No player was lost in any run.

| Players | 8 machines on `amoeba` | 16 machines on `amoeba` |
|---|---|---|
| 2,000, 3,000, 4,000, 5,000 | 30.0 each time | |
| 6,000 | 30.0 | 30.2 |
| 7,000 | 27.3 | |
| 8,000 | 26.0 | |
| 9,000 | 25.2 | |
| 10,000 | **21.8** | **28.5** |

The table leaves out one run with 7,000 players, from before the players' machine got all 8 processors: with 4 it made 29.5.

10,000 is the number the rule asks for. The better arrangement of `amoeba` alone makes 28.5 there, and the game never makes more than 30. So a second server can add 5% at most, and 20% cannot be reached. One run with it, 8 machines on `amoeba` and 8 on `amoeba-2`, made **29.1**, which is 2% more. The other runs of the three pairs were left out, since they could not have changed the answer. So each of the two numbers is from one run and not the middle of three.

**In both of these runs a player received nothing for very long**, at worst 18.8 s without the second server and 86.8 s with it. Nothing of Amoeba ran in these tests: no daemon, no eBPF program and no division, only virtax, the arena and its players. The players' machine did not read fast enough, the kernel dropped one packet in eight at its tap, and TCP waits twice as long before each further try. That was counted later, in a run on one server ([`virtax-notes.md`](virtax-notes.md#found-on-the-way)). For the run on two servers it is likely and not shown. With 8 machines, or with 6,000 players, it was never more than 0.9 s.

What it means: with 8 processors `amoeba` serves 6,000 players of this game at full speed, three times the demo, as long as they are on the server itself. Players from outside would fill its way out long before.

**3. Small packets: good.** 1.8 million each way in a minute, at 30,000 a second. 0.035% were lost from `amoeba-2` to `amoeba` and 0.0001% the other way ([`small-packets.txt`](evidence/m23/small-packets.txt)). So the 13,300 packets a second that `amoeba` lets out are a limit towards outside and not between the two. The first attempt broke off without a result: iperf3 ends its server too early when it is told to serve once (`-1`) and both ways (`--bidir`).

**4. A start from a point on the other server: it works, and takes 0.3 to 1.1 s longer** ([`start.txt`](evidence/m23/start.txt)). A machine that holds 100 MiB, ten starts each, ms:

| Captured on | Started on | Point ready, p50 and worst | Then running, p50 and worst | First command answered, p50 |
|---|---|---|---|---|
| `amoeba-2`, where the pool is | `amoeba-2` | 78, 98 | 117, 131 | 262 |
| | `amoeba` | 75, 305 | **1,170, 2,151** | 1,275 |
| `amoeba` | `amoeba` | 176, 198 | 114, 140 | 265 |
| | `amoeba-2` | 166, 1,288 | **399, 425** | 538 |

The memory has to come over before the machine runs, and one connection carries 0.51 Gbit/s towards `amoeba` and 2.25 the other way. So a daughter that began its life on the other server would make the pause longer by about that much, and more with more memory. To divide on one server and Move the daughter afterwards costs its callers a second, shorter silence instead: 164 ms.

## Run it

```sh
. ~/virtax-one/env; bash rig/images.sh
python3 e2e/servers.py reach
python3 e2e/servers.py move 20 100
python3 e2e/servers.py arena 10000 8 8     # players, machines on the first server and on the second
python3 e2e/servers.py start 10 100
```

It needs one virtax cluster with two workers, and a pool that both can reach.

## Raw output

| Files | What they are |
|---|---|
| [`m15`](evidence/m15) | 26 December: the pause with a shared pool, and the network between the servers |
| [`m23`](evidence/m23) | 27 December: one cluster of two servers |
| [`reach.txt`](evidence/m23/reach.txt), [`move.txt`](evidence/m23/move.txt), [`held-still.txt`](evidence/m23/held-still.txt), [`arena.txt`](evidence/m23/arena.txt), [`small-packets.txt`](evidence/m23/small-packets.txt), [`start.txt`](evidence/m23/start.txt) | its parts |
