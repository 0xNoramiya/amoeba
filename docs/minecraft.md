<!-- SPDX-License-Identifier: Apache-2.0 -->
# Four Minecraft worlds, and then two and two

One machine runs four Minecraft servers, each with a world of its own. They are Mojang's, unmodified, and know nothing of Amoeba. The machine divides while people play. Afterwards two worlds and their players are in one machine and two in the other, and nobody had to come in again.

A world is a group, so it goes whole or stays whole. **One world is not split in two by this.** That needs a server that shares its world with others, as [our arena does](one-world.md), and an unmodified Minecraft does not.

## Two ways to say which world somebody is in

**A port for each world.** Nothing more is needed:

```sh
sudo amoeba adopt MACHINE --net eth0 --group 25601 --group 25602 --group 25603 --group 25604
```

**One port for all.** The first thing a Minecraft client says is the name of the server it was told to dial, before anything is encrypted. `one.example` and `two.example` can lead to the same address, and the group is the first part of the name:

```sh
sudo amoeba adopt MACHINE --net eth0 --port 25565 \
  --group-by '(?s).\x00[\x80-\xff]*[\x00-\x7f].([A-Za-z0-9-]+)\.'
```

The pattern skips the length of the packet, its kind, the client's version and the length of the name. In the machine [mc-router](https://github.com/itzg/mc-router) listens at that port and passes everybody on to the right server. It is copied like everything else, so each half has one. Whoever dials a bare address names no world, and stays with the first machine, whose mc-router does not know where to send them.

## What was tried

[`e2e/minecraft.py`](../e2e/minecraft.py): Minecraft 26.1 with Java 25, a machine with 2 processors and 6 GiB, 768 MiB for each server, 6 players in each world. The players are programs ([mineflayer](https://github.com/PrismarineJS/mineflayer)), so the servers do not ask Mojang who they are, and nobody else can reach them. They walk about, one in each world builds, and in each world somebody says the next number every second. Everybody in it has to hear each number, once, in the same order, and none from another world.

On `amoeba-2`, 27 December 2026, on a server that was [quiet](../e2e/quiet.py), three times each in turn ([`m30/rounds.txt`](evidence/m30/rounds.txt)):

| | A port for each world | One port for all |
|---|---|---|
| Players who moved, and who stayed | 12 and 12 | 12 and 12 |
| Disconnected, or heard another world | nobody | nobody |
| Gate shut | 1.3, 1.4 and 1.8 s | 1.2, 1.3 and 1.8 s |
| The longest any player heard nothing | 1.8, 2.0 and 4.0 s | 1.8, 3.0 and 3.3 s |

In every run each world went whole to one half. A block placed after the division is there for all six in that world. Nobody heard or saw anything of the other half's copy of their world, in which the game says that all of them have left.

The gate is shut longer than in [the pause test](pause.md), because virtax takes 1.1 to 1.4 seconds to start a machine of this size.

**Players notice more than the gate.** After virtax has copied a machine, each page of its memory is [slow to touch once](virtax-notes.md#memory-after-a-point), and Java touches much of it all the time. Amoeba has the memory written down [before the gate is shut](pause.md#one-at-a-time), so the worlds are slow already then. Of 20 ticks a second they made:

| | For how long | Ticks a second |
|---|---|---|
| while the machine is searched for random generators | 3 s | 16 to 19 |
| while its memory is written down, with all players still in it | 4 to 8 s | 2 to 9 |
| behind the gate | 1.5 to 2.4 s | 2 to 5 |

Then they make up for it, faster than 20 a second, and 21 to 25 seconds after the division every world was at 20 again.

## Worlds that are too much for one machine

This is what a division is for. Each world gets 400 more cows at a time, until one machine no longer keeps up. With 1,200 in each it made 9.5 to 10.2 ticks a second, and not 20. Then it is divided. `python3 e2e/minecraft.py ports 6 400`, three times on `amoeba-2`, 27 December 2026, the server quiet each time ([`m30/load.txt`](evidence/m30/load.txt)). Ticks a second of each world, in the three runs:

| | For how long | World one | World two | World three | World four |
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

**From about 10 ticks a second to 20.0, 17.7 and 18.9, and nobody had to come in again.** "After" is two to three minutes after the division, when the game had stopped the copies nobody is in. Two such worlds are just about what two processors can do, so in two of the three runs not every world reached 20.

**The way there is hard on the players.** For 16 to 18 seconds the worlds almost stand still, and for about 10 more they are slower than before. Nobody is disconnected, but the longest that any player heard nothing was 3.9, 4.8 and 4.5 s. The gate itself was shut for 1.1, 1.6 and 1.4 s of that. A server says how old its world is every 20 ticks, so at one tick a second one answer covers 20 seconds: "the same" means that these phases cannot be told apart.

**When the disk is slow, everybody is out.** Minecraft ends a server whose one tick takes a minute (`max-tick-time`). In three more runs that evening virtax wrote the first point at 155 to 192 MB a second. In the three runs above it was 716 to 915. The other difference: here all 1,200 cows came at once (`ports 6 1200`), which is the same load in the end. Writing down took 22, 26 and 36 s, and not 4 to 6. The division did what it should: 12 players moved, 12 stayed, no stray. But the worlds had stood nearly still for so long that Minecraft's own watchdog ended them, in both machines, 25 to 42 seconds after the gate was open: "A single server tick took 60.00 seconds", "server will forcibly shutdown". No connection was lost on the way, and to the players that makes no difference ([`m30/watchdog.txt`](evidence/m30/watchdog.txt)). The processors were quiet in all of these runs. So look at the disk too before you divide something that is overloaded.

**Nearly all of it is the cost of copying memory, and not of dividing.** With `point` in place of `ports` nothing is divided and Amoeba has no part at all. virtax takes one point of the same machine, as it would for a backup:

| Ticks a second, all four worlds, in three runs | For how long | |
|---|---|---|
| before it | 10 s | 8.1 to 11.2 |
| while it is written down | 5.3, 3.4, 3.6 s | 1.0 to 3.8 |
| 0 to 10 s after it | 10 s | 1.0 to 2.7 |
| 10 to 20 s after it | 10 s | 6.3 to 10.6 |
| 20 to 40 s after it | 20 s | 9.0 to 12.3 |

One copy makes the worlds slow for about 15 seconds. A division takes two, one ahead of the gate and one behind it, and is about 10 seconds longer. What makes the memory slow, and how to see it without a game, is in [virtax-notes.md](virtax-notes.md#memory-after-a-point).

**virtax 0.1.24 does not make it shorter.** It saves a copy one fault for some of the pages it writes. The same worlds were divided three times with 0.1.23 and three times with 0.1.24, on the night of 28 December, on the same quiet server and only while its disk was fast ([0.1.23](evidence/m34/minecraft-0123.txt), [0.1.24](evidence/m34/minecraft-0124.txt)):

| Ticks a second, all four worlds, in three runs | With 0.1.23 | With 0.1.24 |
|---|---|---|
| in one machine | 9.7, 9.2, 10.5 | 8.9, 9.0, 9.1 |
| 0 to 10 s after the division | 0.9, 0.9, 0.8 | 0.8, 0.8, 0.8 |
| 10 to 20 s after it | 4.4, 2.0, 1.4 | 1.6, 3.1, 2.9 |
| 20 to 30 s after it | 13.0, 5.7, 5.2 | 7.2, 9.1, 8.0 |
| 30 to 40 s after it | 20.1, 13.4, 12.1 | 10.1, 21.4, 9.9 |
| in two machines, two to three minutes after it | 20.5, 16.4, 18.3 | 16.5, 19.1, 17.8 |
| The longest that any player heard nothing | 5.9, 4.5, 6.9 s | 8.7, 5.9, 3.9 s |

A seventh run, with 0.1.24, was called off: the disk had been fast a few minutes before, and then wrote at 64 to 127 MB a second. The three points ahead of the gate took 25.7, 9.7 and 5.4 s, and the one behind it 4.6 s for 296 MB. So she was not ready within 5 seconds. Nobody lost a connection, and the worlds stayed in one machine.


## What to know

- **Each half has all four worlds.** The copy whose players went to the other half loses them all at the division, and goes on by itself. After a minute without players the game stops it (`pause-when-empty-seconds`), and only then does a half have less to do. Nobody sees that copy. When the daughter retires, her disk is deleted, and with it what was built in her worlds since the division. The players come in again, to the first machine's copy, which is as old as the division. For worlds that must last adopt the family with [`--stateful`](limits.md).
- **A server that was held up owes ticks.** Minecraft makes the ones it missed as fast as it can, or gives up on them and says so (`Can't keep up!`). So for 21 to 25 seconds after a division the worlds went faster than 20 ticks a second, up to 62. That is no wrong clock: a second in either machine was a second.
- **Java's random numbers** are in [divide.md](divide.md#what-java-draws). Whoever makes keys or tokens with `SecureRandom` there should read it.
- With servers in online mode only the first packet is in the clear. That is enough for both ways, but no such server was tried yet.

## To run it

You have to accept [Minecraft's EULA](https://aka.ms/MinecraftEULA) yourself. Nothing of Mojang's is in this repository: the script fetches the server from Mojang, and the two other programs from where they are published.

```sh
I_ACCEPT_THE_MINECRAFT_EULA=yes bash e2e/minecraft.sh
. ~/virtax-one/env; bash deploy/install.sh
python3 e2e/minecraft.py ports
python3 e2e/minecraft.py door
```

[MultiPaper](https://github.com/MultiPaper/MultiPaper) lets several servers have one Minecraft world. It is another program than Mojang's, and we have not tried to divide a machine that runs it.
