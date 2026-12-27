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

**Players notice more than the gate.** After virtax has copied a machine, each page of its memory is slow to touch once, and Java touches much of it all the time. Amoeba has the memory written down [before the gate is shut](pause.md#one-at-a-time), so the worlds are slow already then. Of 20 ticks a second they made:

| | For how long | Ticks a second |
|---|---|---|
| while the machine is searched for random generators | 3 s | 16 to 19 |
| while its memory is written down, with all players still in it | 4 to 8 s | 2 to 9 |
| behind the gate | 1.5 to 2.4 s | 2 to 5 |

Then they make up for it, faster than 20 a second, and 21 to 25 seconds after the division every world was at 20 again.

**With more to do it is worse.** @@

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
