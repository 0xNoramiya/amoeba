<!-- SPDX-License-Identifier: Apache-2.0 -->
# virtax's Move and a division compared

virtax has a live [Move](https://docs.virtax.dev/build/move): a running machine goes to another server, and its connections go with it. So a connection that outlives a change of machine is nothing new, and not ours. A Move relocates a machine. Amoeba divides one.

| | Move | Division by Amoeba |
|---|---|---|
| Before and after | one machine, then the same one on another server | one machine, then two on the same server |
| Good for | emptying a server, or balancing several | a machine with too many callers, or one caller who should be alone |
| Connections | all go along with the machine | both halves have a copy of each connection, and each connection goes on with exactly one half. The other half's copy is reset. The connections of a group stay together |
| Address | goes along | both halves hold it, and packets are led to the half that has the connection |
| The program | goes on | goes on twice, and in each half it looks as if the other half's callers had hung up |

## The times

The two columns come from different setups and cannot be compared directly. What differs is described below.

| | Move | Division by Amoeba |
|---|---|---|
| Measured on | by us: between `amoeba` and `amoeba-2`, virtax 0.1.21. By virtax: between two servers with an AMD EPYC 9354 each | `amoeba-2` alone (16 processors), virtax 0.1.23 |
| How long the machine is held still | virtax's figures: 31 ms at p50 and 55 at p99. Between our two servers: 68 ms at p50, and 73 at worst | twice, once for each of the two points that a division takes. For at most 31 ms, judged by what four callers received over two captures ([one run](virtax-notes.md#what-a-division-rests-on)). In between and afterwards the mother runs on |
| Longest silence of a caller, p50 and p99 | 100 callers connected: 164 and 238 ms | 200 connected, 100 moving: 414 and 456 ms for those who move, 55 and 109 for those who stay |
| | | 2,000 connected, 1,000 moving: 939 and 1,245 ms for those who move, 413 and 715 for those who stay |

A *silence* is a time in which a caller receives nothing.

**[virtax's figure](https://docs.virtax.dev/internals/performance) and ours are not the same thing.** virtax's is how long the machine is held still: from stopping its processors until the other server says that it runs, over 390 moves. Ours is the longest silence of a caller, on one virtual server, over 20 divisions with 200 connected and 6 with 2,000. With nothing dividing, the longest silence in the same time is 16 ms at p50 and 29 at worst with 200 connected, and 119 and 230 with 2,000. 2,000 callers are more than the machine's one processor keeps up with, so then those who stay wait long too ([`pause.md`](pause.md#with-virtax-0123)).

## A Move, as its callers see it

We measured this on 27 December 2026, in one virtax 0.1.21 cluster of our two servers. 100 callers ask a machine without a pause while it is moved, 20 times, ten each way, with new callers each time (`python3 e2e/servers.py move 20 100`, [`m23/move.txt`](evidence/m23/move.txt)). No caller was lost, hung or got a wrong byte, and a Move took 0.6 to 1.3 s from the order to the end.

| The longest silence of each caller, ms | p50 | p99 | worst |
|---|---|---|---|
| while the machine moves, 2,000 callers in all | 164 | 238 | 441 |
| nothing moves, callers and machine on one server | 10 | 18 | 18 |
| nothing moves, on two servers | 12 | 175 | 194 |

virtax's workers log how long they held the machine still: 68 ms at p50, 58 to 73 over the 20 ([`m23/held-still.txt`](evidence/m23/held-still.txt)). So a caller receives nothing for about 100 ms longer than that. We did not look for where that time goes.

**The silence of a Move is still less than half as long as that of a division, but the two were not measured under equal conditions.** For the Move 100 callers were connected, for the division 200. Our two servers are 7 ms apart, and a packet is lost between them now and then, which costs its caller about 0.2 s even when nothing moves. On servers that are close to each other a Move should have a shorter silence.

## Why a division takes longer

A division should take longer on the same servers too. A Move prepares the machine at its new place while the old one runs on, and holds it still only for what it wrote last. A division has to stop the moving connections before the copy is made, because the daughter would not know what the mother sends on them afterwards. Then it has to wait until there is a second machine. Of the 401 ms the gate is shut at p50 with 200 connected, virtax takes 49 to write the point and 335 to start a machine from it. The mother is stopped only for the instant of the capture and runs on meanwhile, for those who stay.
