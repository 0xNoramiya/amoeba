<!-- SPDX-License-Identifier: Apache-2.0 -->
# Move and Amoeba

virtax has a live [Move](https://docs.virtax.dev/build/move): a running machine goes to another server, and its connections go with it. So a connection that outlives a change of machine is nothing new, and not ours. A Move relocates a machine. Amoeba divides one.

| | Move | Amoeba |
|---|---|---|
| Before and after | one machine, then the same one on another server | one machine, then two on the same server |
| Good for | emptying a server, or evening out several | a machine with too many callers, or one caller who should be alone |
| Connections | all go along with the machine | both halves remember all of them, and each goes on with exactly one. The other half's copy is reset. Those of a group stay together |
| Address | goes along | both halves hold it, and packets are led to whoever has the connection |
| The program | goes on | goes on twice, and in each half the other half's callers have hung up |
| How long the machine is held still, p50 and p99 | 31 and 55 ms by virtax's figures. Between our two servers 68, and 73 at worst | twice, once for each of the two points that a division takes. For at most 31 ms by what four callers heard over two captures ([one run](virtax-notes.md#what-a-division-rests-on)). In between and afterwards the mother runs on |
| The longest silence a caller hears, p50 and p99 | 164 and 238 ms with 100 connected, between our two servers, with virtax 0.1.21 | with 0.1.23, 200 callers connected, 100 moving: 414 and 456 ms for those who move, 55 and 109 for those who stay |
| | | 2,000 callers connected, 1,000 moving: 939 and 1,245 ms for those who move, 413 and 715 for those who stay |

[virtax's figure](https://docs.virtax.dev/internals/performance) and ours are not the same thing. It is how long the machine is held still: from stopping its processors until the other server says that it runs, over 390 moves between two servers with an AMD EPYC 9354 each. Ours is the longest silence a caller hears, on one virtual server (`amoeba-2`, 16 processors), over 20 divisions with 200 connected and 6 with 2,000. With nothing dividing, the longest silence in the same time is 16 ms at p50 and 29 at worst with 200 connected, and 119 and 230 with 2,000. 2,000 callers are more than the machine's one processor keeps up with, so then those who stay wait long too ([`pause.md`](pause.md)).

**A Move as its callers hear it**, measured by us on 27 December 2026: one virtax cluster of our two servers, 100 callers who ask without a pause, 20 Moves of the machine they ask, ten each way, new callers each time (`python3 e2e/servers.py move 20 100`, [`m23/move.txt`](evidence/m23/move.txt)). Nobody was lost, hung or was told something wrong, and a Move took 0.6 to 1.3 s from the order to the end.

| The longest silence of each caller, ms | p50 | p99 | worst |
|---|---|---|---|
| while the machine moves, 2,000 callers in all | 164 | 238 | 441 |
| nothing moves, callers and machine on one server | 10 | 18 | 18 |
| nothing moves, on two servers | 12 | 175 | 194 |

virtax's workers write down how long they held the machine still: 68 ms at p50, 58 to 73 over the 20 ([`m23/held-still.txt`](evidence/m23/held-still.txt)). So a caller hears nothing for about 100 ms longer than that. We did not look for where they go. It is still less than half as long as a division, but not a fair race: here 100 callers are connected and there 200, and our two servers are 7 ms apart. A packet is lost between them now and then, which costs its caller about 0.2 s even when nothing moves. On servers that are close to each other a Move should be heard for less.

A division should take longer on the same servers too. A Move prepares the machine at its new place while the old one runs on, and holds it still only for what it wrote last. We have to stop the moving connections before the copy is made, because the daughter would not know what the mother says on them afterwards, and then wait until there is a second machine. Of the 401 ms the gate is shut at p50 with 200 connected, virtax takes 49 to write the point and 335 to start a machine from it. The mother is stopped only for the instant of the capture and runs on meanwhile, for those who stay.
