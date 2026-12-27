<!-- SPDX-License-Identifier: Apache-2.0 -->
# Two servers

All members of a family live on one server. This page is what we measured before asking whether a daughter could live on another one. Nothing here is built. What virtax does by itself between two servers was tried on 27 December 2026: [the results](#what-came-out).

The two servers are boxd machines in Frankfurt with virtax 0.1.21 and a cluster of its own on each: `amoeba` with 8 processors, `amoeba-2` with 16, both with 32 GiB. 26 December 2026. The output is in [`evidence/m15`](evidence/m15).

## A pool both could reach

For a daughter to start on another server, the point she starts from has to be readable there. virtax can keep its pool in an NVMe namespace over TCP. The kernels of boxd's machines have no NVMe target, so [`e2e/pool-target.sh`](../e2e/pool-target.sh) starts SPDK's, a program that keeps one processor busy. It served a file on `amoeba-2`'s disk to virtax on `amoeba-2` itself.

`python3 e2e/pause.py 20`, 200 callers connected, 100 moving, 20 divisions each, milliseconds:

| | | p50 | p99 | worst |
|---|---|---|---|---|
| Pool in a file | moved | 433 | 550 | 552 |
| | gate shut | 423 | 464 | 464 |
| Pool over TCP | moved | 398 | 446 | 447 |
| | gate shut | 382 | 433 | 433 |
| The same once more | moved | 395 | 444 | 451 |
| | gate shut | 381 | 429 | 429 |

So the pause is not longer. It was about 35 ms shorter, nearly all of it in virtax's start of the daughter. We did not look for the reason, and there is one run with the file only. The steps that write, "capture" and "point ready", took 2 and 60 to 68 ms with either.

This says nothing yet about a pool on the *other* server: there each access also takes the way between them, 7 ms and back.

## The way between them

boxd's private network, one hop, by [`e2e/between.py`](../e2e/between.py), `ping` and iperf3. The ports are those virtax 0.1.21 uses between servers, from its source.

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

- virtax's machines send packets of up to 1,450 bytes and it wraps them for the way, so the full ones do not fit in 1,370. virtax does not forbid cutting them, so they arrive, in two pieces each. That costs speed, and one lost piece loses both. Smaller packets in the machines would avoid it.
- A caller of a daughter on the other server would wait 7 ms longer for each answer if the packets still came in at the first machine's door.

## What is tried next, and what counts

Written on 27 December 2026, before any of it ran. The question behind it: would callers gain anything if a daughter could live on the other server? None of this needs code of ours. For all of it one virtax cluster has both servers as its workers, with the pool of the section above on `amoeba-2`. The rule for a [quiet host](../e2e/quiet.py) holds on both servers at once, with 0.96 processors, and a run in which either turns busy does not count.

**1. virtax's own Move.** 100 callers in a machine on one server ask a machine without a pause, and she says something of her own four times a second on each connection, as in the [pause test](pause.md). She is moved while they do, 20 times, ten each way, with new callers each time. It counts as good if nobody is lost, hangs or gets a wrong byte, and the longest silence of a caller is under 300 ms at p99, over all callers and moves.

**2. The arena, with the second server and without.** "Gains 20%" is measured like this:

- *What is compared.* The best that `amoeba` does alone, and not one machine alone. That is the better of two arrangements: 16 rooms in 8 arena machines, or in 16. Against it stand 16 machines with a room each, 8 on `amoeba` and 8 on `amoeba-2`. 16 is as far as dividing can go with 16 rooms, since a room is never split.
- *What stays the same.* The players, the rooms, and where the players are: in one machine on `amoeba`, so that all they say and hear passes there, as it would with a daughter of ours.
- *How many players.* The first of 2,000, 3,000, 4,000, 5,000 and 6,000 with whom `amoeba` alone, with 8 machines, stays under 24 ticks a second. The game never makes more than 30, so below that a gain of 20% can be seen, and above it `amoeba` is not full. The number is found first and then stays.
- *What is measured.* The ticks a second that a player hears, as the mean over all players and 30 seconds, after 15 seconds to settle. Three pairs, in the order without, with, with, without, without, with.
- *What counts as a gain.* The middle one of the three ratios is 1.20 or more, and none is below 1. Nobody may be lost.
- *What it does not show.* These players are on the first server. Players from outside also need its card, and `amoeba` never let out more than 13,300 packets a second: 443 players at 30 ticks a second. If that holds, this arena can never fill the processors of `amoeba` with players from outside, and a second server helps only programs that work more for each packet.

*Added at 05:50 UTC, after the first runs.* With 2,000, 3,000, 4,000, 5,000 and 6,000 players `amoeba` alone, with 8 machines, made 30.0 ticks a second each time. So the number of players was not found, and by the definition above there is nothing to gain up to 6,000. At 6,000 its processors were 92% busy. The search goes on by the same rule with 7,000, 8,000, 9,000 and 10,000, and everything else stays as it was written. The result is told as what it is: found beyond the range that was set first.

**3. Small packets between the servers.** 30,000 UDP packets a second each way at the same time, 60 bytes of content each, for a minute. It counts as good if less than 0.1% are lost, each way.

**4. A start from a point on the other server.** A machine that holds 100 MiB is captured on one server and started on the other, ten times each way, beside as many starts on her own server. There is no limit to pass: it says what the pause would be if a daughter began her life over there.
