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
| Pause, p50 and p99 | 31 and 55 ms, by virtax's figures | 200 callers connected, 100 moving: 417 and 488 ms for those who move, 48 and 105 for those who stay |
| | | 2,000 callers connected, 1,000 moving: 842 and 991 ms for those who move, 351 and 513 for those who stay |

The two pauses are not measured the same way. [virtax's figure](https://docs.virtax.dev/internals/performance) is how long the machine is held still: from stopping its processors until the other server says that it runs, over 390 moves between two servers with an AMD EPYC 9354 each. Ours is the longest silence a caller hears, on one virtual server (`amoeba-2`, 16 processors), over 20 divisions with 200 connected and 6 with 2,000. With nothing dividing, the longest silence in the same time is 17 ms at p50 and 51 at worst with 200 connected, and 93 and 162 with 2,000. 2,000 callers are more than the machine's one processor keeps up with, so then those who stay wait long too ([`pause.md`](pause.md)). We have not measured a Move: it takes a second server.

We expect ours to be longer on the same servers too. A Move prepares the machine at its new place while the old one runs on, and holds it still only for what it wrote last. We have to stop the moving connections before the copy is made, because the daughter would not know what the mother says on them afterwards, and then wait until there is a second machine. Of the 399 ms the gate is shut at p50 with 200 connected, virtax takes 58 to write the point and 329 to start a machine from it. The mother runs on meanwhile.
