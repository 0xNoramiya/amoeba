<!-- SPDX-License-Identifier: Apache-2.0 -->
# Two servers

All members of a family live on one server. This page is what we measured before asking whether a daughter could live on another one. Nothing here is built, and we have run no virtax cluster of two servers yet, nor its Move.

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
