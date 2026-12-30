<!-- SPDX-License-Identifier: Apache-2.0 -->
# Example: four Minecraft worlds in one machine

One machine runs four unmodified Minecraft servers, each with a world of its own, and is divided while people play. Afterwards two worlds and their players are in one machine and two in the other, and no player had to connect again. When the four worlds were too much for one machine, a division took them from about 10 ticks a second to between 17.7 and 20.0. That holds for a fast disk. **In four divisions with a slow disk the Minecraft servers ended themselves, and all players were cut off.** `divide` now measures the disk first and refuses when it is too slow.

## Setup

| | |
|---|---|
| Program | Mojang's Minecraft server 26.1, unmodified, with Java 25. It knows nothing of Amoeba |
| Machine | 2 processors and 6 GiB, with four servers and 768 MiB of heap for each |
| Players | 6 in each world, 24 in all. They are programs ([mineflayer](https://github.com/PrismarineJS/mineflayer)), so the servers do not ask Mojang who they are, and nobody else can reach them |
| Server | `amoeba-2`, 16 processors, with quiet processors by the rule in [`e2e/quiet.py`](../e2e/quiet.py) |
| virtax | 0.1.23 on 27 December 2026, and 0.1.24 from the night of 28 December on. Each table says which |
| Test | [`e2e/minecraft.py`](../e2e/minecraft.py) |

The players walk about, one in each world builds, and in each world one player says the next number every second. Every player of that world has to receive each number once, in the same order, and none from another world.

## How it works

A world is a [group](divide.md#groups): it moves whole or stays whole. **One world is not split in two by this.** That needs a server that shares its world with others, as [our arena does](one-world.md), and an unmodified Minecraft does not.

There are two ways to say which world a player is in.

**A port for each world.** Nothing more is needed:

```sh
sudo amoeba adopt MACHINE --net eth0 --group 25601 --group 25602 --group 25603 --group 25604
```

**One port for all.** The first thing a Minecraft client sends is the name of the server it was told to dial, before anything is encrypted. `one.example` and `two.example` can lead to the same address, and the group is the first part of the name:

```sh
sudo amoeba adopt MACHINE --net eth0 --port 25565 \
  --group-by '(?s).\x00[\x80-\xff]*[\x00-\x7f].([A-Za-z0-9-]+)\.'
```

The pattern skips the length of the packet, its kind, the client's version and the length of the name. In the machine [mc-router](https://github.com/itzg/mc-router) listens at that port and passes each player on to the right server. It is copied like everything else, so each half has one. A player who dials a bare address names no world and stays with the first machine, whose mc-router does not know where to send them.

**After a division each half has all four worlds.** The copy whose players went to the other half loses them all at the division, and goes on by itself without players. After a minute the game stops it (`pause-when-empty-seconds`), and only then does a half have less to do. No player sees that copy.

## Results

In all tables a *silence* is a time in which a player receives nothing.

<a id="what-was-tried"></a>
### Worlds that one machine can carry

`amoeba-2`, virtax 0.1.23, 27 December 2026, three runs each in turn ([`m30/rounds.txt`](evidence/m30/rounds.txt)). The values are sorted, so the middle one is the median:

| | A port for each world | One port for all |
|---|---|---|
| Players who moved, and who stayed | 12 and 12 | 12 and 12 |
| Players who were cut off, or received something from another world | none | none |
| Gate shut | 1.3, 1.4 and 1.8 s | 1.2, 1.3 and 1.8 s |
| Longest silence of any player, up to 3 s after the division | 1.8, 2.0 and 4.0 s | 1.8, 3.0 and 3.3 s |

In three of the six runs a longer silence came later, while the worlds caught up: 2.3 and 2.5 s with a port for each world, and 2.2 s with one port for all.

In every run each world went whole to one half. A block placed after the division is there for all six players of that world. No player received or saw anything of the other half's copy of their world, in which the game says that all of them have left.

The gate is shut longer than in [the pause test](pause.md), because virtax takes 1.1 to 1.4 seconds to start a machine of this size.

**Players notice more than the gate.** After virtax has copied a machine, each page of its memory is [slow to touch once](virtax-notes.md#memory-after-a-point), and Java touches much of it all the time. Amoeba has the memory written down [before the gate is shut](pause.md#one-at-a-time), so the worlds are slow already then. The game wants 20 ticks a second. In the same six runs the worlds made:

| Phase | Duration | Ticks a second |
|---|---|---|
| while the machine is searched for random generators | 3 s | 16 to 19 |
| while its memory is written down, with all players still in it | 4 to 8 s | 2 to 9 |
| behind the gate | 1.5 to 2.4 s | 2 to 5 |

Then the worlds make up for it, faster than 20 ticks a second. 21 to 25 seconds after the division every world was at 20 again.

### Worlds that are too much for one machine

This is what a division is for. Each world gets more and more cows, until one machine no longer keeps up. With 1,200 in each world the machine made 8 to 10 ticks a second, and not 20. Then it is divided.

**It went well in every run with a fast disk. With a slow disk the servers ended themselves, and every player was cut off.** All runs on `amoeba-2`, with quiet processors each time:

| | The disk was fast | The disk was slow |
|---|---|---|
| Runs | three, 27 December 2026, virtax 0.1.23, `ports 6 400` ([`m30/load.txt`](evidence/m30/load.txt)). Six more in the night after it [went as well](#with-virtax-0124) | three on 27 December, virtax 0.1.23, `ports 6 1200` ([`m30/watchdog.txt`](evidence/m30/watchdog.txt)), and one on 28 December, virtax 0.1.24, `ports 6 400` ([`m35/ended.txt`](evidence/m35/ended.txt)) |
| virtax wrote the machine's memory at | 868, 716 and 915 MB/s | 192, 155, 155 and 156 MB/s |
| Writing it down took | 4.3, 5.7 and 3.9 s | 21.6, 25.7, 36.3 and 25.1 s |
| Players who were cut off | none | **all 24**, 25 to 42 seconds after the gate was open |
| The four worlds, two to three minutes later | 20.0, 17.7 and 18.9 ticks a second | **ended**: "A single server tick took 60.00 seconds", "server will forcibly shutdown" |
| What `divide` does now | it divides | it says that the disk is too slow, and does nothing to the machine |

Minecraft ends a server when one tick takes a minute (`max-tick-time`). The division did what it should: 12 players moved, 12 stayed, and no copy of a connection was left over. But the worlds had stood nearly still for so long that Minecraft's own watchdog ended them, in both machines. In the first of the four runs the test broke off before it could count, since no player was left to ask.

#### With a fast disk

Ticks a second of each world, in the three runs of `m30/load.txt` (virtax 0.1.23):

| Phase | Duration | World one | World two | World three | World four |
|---|---|---|---|---|---|
| **Before**, in one machine | 15 s | 9.5, 8.6, 9.0 | 11.7, 9.6, 10.4 | 9.9, 10.0, 9.7 | 9.7, 9.7, 9.8 |
| while the machine is searched for random generators | 26.5, 25.9, 22.6 s | 8.5, 9.5, 8.3 | 8.7, 8.7, 10.0 | 7.9, 9.2, 8.5 | 8.5, 8.9, 8.2 |
| while its memory is written down | 4.3, 5.7, 3.9 s | 1.0, 0.7, 0.9 | 0.9, 0.8, 0.8 | 0.8, 0.8, 1.0 | 0.9, 0.8, 0.9 |
| from then until the gate is open | 1.4, 2.0, 1.7 s | the same | the same | the same | the same |
| 0 to 10 s after it | 10 s | the same | the same | the same | the same |
| 10 to 20 s after it | 10 s | 2.9, 1.0, 2.6 | 4.7, 3.9, 2.3 | 1.2, 2.2, 3.0 | 3.4, 3.6, 3.3 |
| 20 to 30 s after it | 10 s | 10.4, 7.1, 12.4 | 12.4, 9.6, 6.7 | 8.1, 9.4, 13.4 | 11.1, 8.2, 7.0 |
| 30 to 40 s after it | 10 s | 20.9, 19.4, 14.3 | 23.3, 18.0, 10.3 | 19.7, 19.6, 16.9 | 19.3, 15.4, 10.9 |
| **After**, in two machines | 15 s | **20.0, 16.9, 20.0** | **20.0, 20.0, 15.6** | **20.0, 13.8, 20.0** | **20.0, 20.0, 20.0** |

A server says how old its world is every 20 ticks, so at one tick a second one answer covers 20 seconds. "The same" means that these phases cannot be told apart from the one above.

**From about 10 ticks a second to 20.0, 17.7 and 18.9, and no player had to connect again.** "After" is two to three minutes after the division, when the game had stopped the copies without players. Two such worlds are just about what two processors can do, so in two of the three runs not every world reached 20.

**The way there is hard on the players.** For 16 to 18 seconds the worlds almost stand still, and for about 10 more they are slower than before. No player is disconnected, but the longest silence of any player was 3.9, 4.8 and 4.5 s. The gate itself was shut for 1.1, 1.6 and 1.4 s of that.

**Nearly all of it is the cost of copying memory, and not of dividing.** With `point` in place of `ports` nothing is divided and Amoeba has no part at all: virtax takes one point of the same machine, as it would for a backup. Ticks a second over all four worlds, in three runs on the same day:

| Phase | Duration | Ticks a second |
|---|---|---|
| before the point | 10 s | 8.1 to 11.2 |
| while it is written down | 5.3, 3.4, 3.6 s | 1.0 to 3.8 |
| 0 to 10 s after it | 10 s | 1.0 to 2.7 |
| 10 to 20 s after it | 10 s | 6.3 to 10.6 |
| 20 to 40 s after it | 20 s | 9.0 to 12.3 |

One copy makes the worlds slow for about 15 seconds. A division takes two, one ahead of the gate and one behind it, and is about 10 seconds longer. What makes the memory slow, and how to see it without a game, is in [virtax-notes.md](virtax-notes.md#memory-after-a-point).

#### With a slow disk

**Amoeba now looks at the disk before it divides**, and [refuses](divide.md#when-the-disk-is-slow) when writing the memory would take longer than 10 seconds. In our runs since then no player was cut off with 768 MiB of heap; [with 384 some were](#a-smaller-heap-does-not-help). The same worlds with the daemon that looks at the disk, one run each, virtax 0.1.24, 28 December 2026 ([`m35/minecraft.txt`](evidence/m35/minecraft.txt)):

| | Slowed to 150 MB/s before the order | Slowed right after the look | As it is |
|---|---|---|---|
| What `divide` did | refused after 0.5 s: the disk takes 158 MB/s, so the 3161 MB would take about 20 s, and 10 s is the limit | gave up after 2 s of writing: 290 of 3153 MB were written after 2.0 s, so all of them would take about 22 s | divided. virtax wrote at 820 MB/s, and the gate was shut for 1.4 s |
| Ticks a second before | 7.3 | 9.7 | 8.4 |
| Ticks a second in the 40 seconds after | 8.4 | 1.3 for 10 s, then 6.7, and 9.5 again from the 20th second on | 0.9 for 10 s, then 2.3, 6.6 and 10.4. Two minutes later **20.0**, in two machines |
| Players who were cut off | none | none | none |

The second case is what is left of the harm: the memory was copied once for nothing.

**Why a slow disk makes it so much longer.** Neither virtax's copy nor Amoeba's way of dividing does it alone; both together do.

- What makes the worlds stand still is virtax's copy: after each point every page of the machine's memory is slow to touch once more. That takes just as long with a slow disk. With virtax alone, a program needed 30.4 s to go through 1 GiB after a point with the fast disk, and 30.5 s with one that was slowed to 100 MB/s ([`m35/cause.txt`](evidence/m35/cause.txt)).
- One point alone, with no division and the disk slowed to 150 MB/s, was over for the worlds as soon as it was written: 3 ticks a second for 21 seconds, and 8 at once after that, as before.
- But Amoeba takes a point ahead of the gate, waits until it is written, and takes another. The second point makes everything slow again that had just become fast. So in a division the worlds stand still from the first point on until they have gone through their memory once more after the last. In between is the time the disk needs: 4 to 6 seconds when it is fast, and 22 to 36 when it is not.

**One copy in place of two does not repair it.** We tried a daemon that takes one point ahead of the gate at most, and one that takes none, with the same worlds and once with a disk slowed to 150 MB/s. Amoeba as it is takes up to three, until there is hardly anything left to write. Each cell is one run, virtax 0.1.24, 28 December 2026 (`m35/cause.txt`):

| Points ahead of the gate | The disk was fast | The disk was slowed to 150 MB/s |
|---|---|---|
| Up to three | gate shut for 1.1 s. 20 to 30 s after it 7 ticks a second, and 14 after that | gate shut for 3.3 s. **World three ended itself**, and its 6 players were cut off |
| One | gate shut for 2.2 s. 20 to 30 s after it 11 ticks a second, and 21 after that | **called off**: while the 3.3 GB were written for 24 s, 0.7 GB changed again, and those took 5.4 s with the gate shut. No player was cut off |
| None | gate shut for 5.4 s, and a silence of up to 9 s. 20 to 30 s after it 10 ticks a second, and 17 after that | gate shut for **22 s**, and a silence of up to 24 s. No server ended itself, and no player was cut off. That daemon may wait so long. Amoeba calls off after 5 s |

So fewer points make the worlds stand still for a few seconds less, and every player waits longer at the gate. With a slow disk it is no way out either: 22 seconds without receiving anything is more than many clients wait. What helps is not to divide then.

<a id="with-virtax-0124"></a>
### virtax 0.1.24 does not make it shorter

virtax 0.1.24 saves a copy one fault for some of the pages it writes. The same worlds were divided three times with 0.1.23 and three times with 0.1.24, on the night of 28 December, on `amoeba-2` while it was quiet, and only while its disk was fast ([0.1.23](evidence/m34/minecraft-0123.txt), [0.1.24](evidence/m34/minecraft-0124.txt)). Ticks a second over all four worlds:

| Three runs each | virtax 0.1.23 | virtax 0.1.24 |
|---|---|---|
| in one machine | 9.7, 9.2, 10.5 | 8.9, 9.0, 9.1 |
| 0 to 10 s after the division | 0.9, 0.9, 0.8 | 0.8, 0.8, 0.8 |
| 10 to 20 s after it | 4.4, 2.0, 1.4 | 1.6, 3.1, 2.9 |
| 20 to 30 s after it | 13.0, 5.7, 5.2 | 7.2, 9.1, 8.0 |
| 30 to 40 s after it | 20.1, 13.4, 12.1 | 10.1, 21.4, 9.9 |
| in two machines, two to three minutes after it | 20.5, 16.4, 18.3 | 16.5, 19.1, 17.8 |
| Longest silence of any player | 5.9, 4.5, 6.9 s | 8.7, 5.9, 3.9 s |

A seventh run, with 0.1.24, was called off. The disk had been fast a few minutes before, and then wrote at 64 to 127 MB/s. The three points ahead of the gate took 25.7, 9.7 and 5.4 s, and the one behind it 4.6 s for 296 MB, so the daughter was not ready within 5 seconds. No player lost the connection, and the worlds stayed in one machine.

### A smaller heap does not help

virtax writes down every page that is in use, so we tried to have fewer: 384 MiB of heap for each server instead of 768, with 1,200 cows in each world. That changes how Java is started, and not the game. Three runs each in turn, Amoeba v0.4.0 and virtax 0.1.24, on 28 December 2026, on `amoeba-2` while it was quiet and its disk fast ([`m38/heap.txt`](evidence/m38/heap.txt)):

| | 768 MiB | 384 MiB |
|---|---|---|
| Runs in which no player was cut off | 3 of 3 | **1 of 3** |
| Memory in use in the machine | 2,756, 2,789 and 2,750 MiB | 2,609 and 2,564 MiB |
| Written down ahead of the gate in | 7.7, 7.5 and 6.5 s | 6.3 and 7.0 s |
| Longest silence of any player | 6.3, 5.8 and 4.7 s | 4.1 and 5.0 s |

In one run with 384 MiB a world ended itself after the division, and its 6 players were cut off. In another all four ended themselves **before there was any division**, and all 24 players were cut off: the game's watchdog does that when one tick takes a minute.

So a smaller heap saves about 7% of the memory, because most of what Java uses here is not the heap, and it costs the worlds what they need to keep up. We stay with 768.

## Limits

- **One world stays in one machine.** [MultiPaper](https://github.com/MultiPaper/MultiPaper) lets several servers have one Minecraft world. It is another program than Mojang's, and we have not tried to divide a machine that runs it.
- **What is built in a daughter is lost when it retires.** Its disk is deleted then, and with it what was built in its worlds since the division. The players connect again and get the first machine's copy, which is as old as the division. For worlds that must last adopt the family with [`--stateful`](limits.md).
- **A server that was held up owes ticks.** Minecraft makes the ones it missed as fast as it can, or gives up on them and says so (`Can't keep up!`). So for 21 to 25 seconds after a division the worlds went faster than 20 ticks a second, up to 62. The clock is not wrong: a second in either machine was a second.
- **Java's random numbers** are in [divide.md](divide.md#what-java-draws). Whoever makes keys or tokens with `SecureRandom` in such a machine should read it.
- **Servers in online mode were not tried.** With them only the first packet is unencrypted. That is enough for both ways of naming the world.

## Run it

You have to accept [Minecraft's EULA](https://aka.ms/MinecraftEULA) yourself. Nothing of Mojang's is in this repository: the script fetches the server from Mojang, and the two other programs from where they are published.

```sh
I_ACCEPT_THE_MINECRAFT_EULA=yes bash e2e/minecraft.sh
. ~/virtax-one/env; bash deploy/install.sh
python3 e2e/minecraft.py ports
python3 e2e/minecraft.py door
```

`ports` has a port for each world, `door` one port for all. The two numbers that can follow are the players in each world and the cows: `ports 6 400` adds 400 cows at a time to each world until the machine is too slow, and `ports 6 1200` adds 1,200 at once. `point 6 400` divides nothing and has virtax take one point.

## Raw output

| File | What it is |
|---|---|
| [`m30/rounds.txt`](evidence/m30/rounds.txt) | six divisions of worlds that one machine can carry |
| [`m30/load.txt`](evidence/m30/load.txt) | three divisions of worlds that are too much for one machine, and three points without a division |
| [`m30/watchdog.txt`](evidence/m30/watchdog.txt), [`m35/ended.txt`](evidence/m35/ended.txt) | the four divisions after which the servers ended themselves |
| [`m35/minecraft.txt`](evidence/m35/minecraft.txt) | the daemon that looks at the disk first |
| [`m35/cause.txt`](evidence/m35/cause.txt) | why a slow disk makes it longer, and fewer points ahead of the gate |
| [`m34/minecraft-0123.txt`](evidence/m34/minecraft-0123.txt), [`m34/minecraft-0124.txt`](evidence/m34/minecraft-0124.txt) | virtax 0.1.23 and 0.1.24, seven runs |
| [`m38/heap.txt`](evidence/m38/heap.txt) | 768 and 384 MiB of heap |
