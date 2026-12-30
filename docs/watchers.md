<!-- SPDX-License-Identifier: Apache-2.0 -->
# Example: one room with thousands of watchers

A group is never split, so one big room cannot be shared between two machines. Those who only watch it can. This is an arena with one room, 50 players and up to 4,000 watchers: the players stay in the first machine, and each division moves half of the watchers of some machine to a daughter. With 4,000 watchers one machine made 22.5 of the 30 ticks a second that the game wants, and the four machines it became made 29.9, in the middle one of three runs. No player and no watcher was lost. A watcher received nothing for up to 3.4 s in these three runs while its machine divided, and for up to 3.9 s in later ones.

**The program has to help here**, so this is not part of the main claim.

## Setup

| | |
|---|---|
| Program | our arena, [`demo/arena/arena.js`](../demo/arena/arena.js), in Node |
| Machine | 1 processor |
| Callers | 50 players and 2,000 or 4,000 watchers, in a machine with half of the server's processors |
| Servers | `amoeba-2` with 16 processors, and `amoeba` with 8 |
| virtax | 0.1.23 and 0.1.24, and 0.1.21 in the older series |
| Test | [`e2e/watched.py`](../e2e/watched.py), three divisions in each run |

```sh
vx machine create DISK --net eth0=NETWORK --net eth1=SECOND --service amoeba -- node /arena.js 7000 1 7100
sudo amoeba adopt MACHINE --net eth0 --pin 7000 --port 7100
```

Each tick a player is told where they are, and a watcher where every player is. The swarm (the program that plays all callers) adds up the places the players were told and compares them with what each watcher was told in the same tick. The test wants more than 29.1 ticks a second after the divisions.

## How it works

- Players call one port, watchers another. The players' port is pinned, so all players stay in the first machine, and the game with them.
- Each division moves half of the watchers of some machine to a daughter. They do not dial again.
- In the daughter the program finds out that it is in a daughter, and stops playing. It calls the first machine as one watcher more, and passes on what it receives to all of its own watchers.

The daughter calls the first machine over a second net, because the daughter holds the family's address itself. A granddaughter calls the first machine too, not its own mother.

The program needs some twenty lines for it in `arena.js`, `isDaughter` and `watch`. No command has to be run before or after a division.

1. Before each tick it looks whether there is a file `/run/amoeba/born`, or another one than at the last tick. Amoeba writes this file in a daughter as soon as the daughter runs, and before the gate opens. If it is there, the room stands still.
2. Once the file says where the `first` machine is, that machine can be called. The program does so, and from then on passes on every message as it is. It puts each message together once for all watchers.
3. If that connection ends, it calls again, five times a second.

<a id="what-was-tried"></a>
## Results

A *silence* is a time in which a player or a watcher receives nothing. "At worst, in each division" has one value for each of the three divisions of a run.

### With virtax 0.1.23

`amoeba-2`, 4,000 watchers, 27 December 2026, three runs ([`m25/watched.txt`](evidence/m25/watched.txt)). All three passed:

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 22.0 | 22.5 | 26.0 |
| In the four it became, for players and for watchers | 29.8 and 29.5 | 29.9 and 29.7 | 30.0 and 30.0 |
| Lost, or announced as gone | none | none | none |
| Longest silence of a watcher, at worst, in each division | 3.3, 2.3 and 2.0 s | 3.3, 2.3 and 2.4 s | 3.4, 2.4 and 2.4 s |
| Longest silence of a player | 0.9, 0.9 and 0.1 s | 0.7, 0.8 and 0.1 s | 0.8, 0.9 and 0.1 s |
| How far a watcher is behind the players, p50, in one machine and in four | 17.5 and 23 ms | 19.5 and 24.5 ms | 16.5 and 24 ms |

### With virtax 0.1.24

It is about the same. On the night of 28 December the test ran three times with 0.1.23 and nine times with 0.1.24, on `amoeba-2` while it was quiet and only while its disk was fast:

| `amoeba-2`, 4,000 watchers | virtax 0.1.23 | virtax 0.1.24 |
|---|---|---|
| Runs, and how many failed | 3, none | 9, **one** |
| Longest silence of a watcher in the first division | 3.5, 3.9 and 3.0 s | 2.1 to 3.9 s, 3.1 in the middle |
| Output | [0.1.23](evidence/m34/watched-0123.txt) | [0.1.24](evidence/m34/watched-0124.txt) |

The one that **failed** did so by a hair: 29.0 ticks a second for the players, where the test wants more than 29.1.

### With virtax 0.1.21, on `amoeba-2`

The same day as the first table, with the code of v0.2.1 ([`m22/watched-half.txt`](evidence/m22/watched-half.txt)):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 19.0 | 22.0 | 21.7 |
| In the four it became, for players and for watchers | 30.0 and 29.8 | 29.1 and 29.5 | 30.0 and 29.8 |
| The test says | passed | **failed**: it wants more than 29.1 | passed |
| Lost, or announced as gone | none | none | none |
| Longest silence of a watcher, at worst, in each division | 3.2, 2.4 and 2.3 s | 3.2, 1.8 and 1.6 s | 3.3, 2.0 and 1.9 s |
| Longest silence of a player | 0.2, 0.5 and 0.1 s | 0.1, 0.5 and 0.1 s | 0.1, 0.5 and 0.1 s |
| How far a watcher is behind the players, p50, in one machine and in four | 19 and 19 ms | 19 and 23 ms | 17 and 21 ms |

The silences of its players look shorter than they were: the test did not count a silence that ended before `divide` returned, and now it does. That test as it was, run twice with virtax 0.1.23 and the newer code, gave a player 0.1, 0.5 and 0.2 s, and 0.1, 0.5 and 1.6 ([`m25/watched-then.txt`](evidence/m25/watched-then.txt)). The 1.6 s came in a division of a daughter, which does not touch the players' machine. We do not know why, and saw it once.

### With virtax 0.1.21, on `amoeba`

26 December 2026, one run for each column:

| | [2,000 watchers](evidence/m17/watched.txt) | [4,000 watchers](evidence/m17/watched-4000.txt) |
|---|---|---|
| Ticks a second in one machine | 26.5 | 20.5 |
| In the four it became, for players and for watchers | 30.0 and 30.0 | 30.0 and 29.9 |
| Watchers in each of the four | 500 | 1,000 |
| Lost, or announced as gone | none | none |
| Longest silence of a watcher, at worst, in each division | 1.3, 1.8 and 1.8 s | 2.5, 2.3 and 0.6 s |
| Longest silence of a player | 0.4, 0.3 and 0.04 s | 0.08, 0.5 and 0.08 s |
| How far a watcher is behind the players, p50, in one machine and in four | 13 and 9 ms | 22 and 19 ms |

An earlier run with 4,000 watchers **failed** the test as it was then ([`m17/watched-4000-first.txt`](evidence/m17/watched-4000-first.txt)): in one of the ten measurements after the divisions players or watchers got 25.7 ticks a second, in the others 29.7 to 30.1. The longest silence of a watcher in it was 3.3 s. No player and no watcher was lost.

### An arena that does not help

With an arena that never looks whether it is in a daughter, the daughter's watchers were told of another game: in 129 ticks by the time the test looked ([`watched-before.txt`](evidence/m17/watched-before.txt)).

<a id="what-got-worse-and-why"></a>
### The runs that failed on `amoeba-2`

**The first three runs on `amoeba-2` were worse than on `amoeba`, and two of them failed** ([`m22/watched.txt`](evidence/m22/watched.txt)): 29.7, 27.4 and 26.5 ticks a second in four machines instead of 30.0. That was the test and not the arena. The machine with the 4,000 watchers had 4 processors, and all four were full, while those of the arenas were at 76 to 83%. Now the watchers get half of the server's processors, which is 4 on `amoeba`, as before, and 8 on `amoeba-2`. The tables above for `amoeba-2` are with that.

On `amoeba` four processors are enough, and there the same test passed five times out of five on the same day ([`m22/watched-amoeba.txt`](evidence/m22/watched-amoeba.txt)). One processor alone is equally fast on both servers, also beside busy ones. But the processors are not equally close to each other. A message from one to the next and back takes about 50 ns where two share a cache and about 340 where they do not, and on `amoeba-2` fewer of them do ([`m22/processors.txt`](evidence/m22/processors.txt)). A test that sends 120,000 messages a second from machine to machine would be slowed by that. So we think that this is the reason. It is not proven.

### Why watchers wait so long

In each division some watcher receives nothing for two to three seconds, though the gate is shut for less than one. Amoeba tells a daughter where the first machine is at the very end, once all copies of the other half's connections are reset. With 2,000 of them that is 1.7 to 2.0 s after the gate has opened, with 1,000 it is 0.9, and until 27 December we took it for the reason.

It is not. We tried a daemon that tells the daughter while the copies are being reset, 0.2 to 0.4 s after the gate opens. The longest silence of a watcher, in three runs each, in turn, on `amoeba-2` with virtax 0.1.23 ([`m25/watched-told-earlier.txt`](evidence/m25/watched-told-earlier.txt)):

| | As it is | Told earlier |
|---|---|---|
| First division, 2,000 of 4,000 watchers move | 3.3, 2.3 and 3.2 s | 2.8, 2.9 and 2.7 s |
| Second, 1,000 move | 2.3, 2.3 and 2.4 s | 2.4, 2.3 and 1.8 s |
| Third, 1,000 move, from a daughter | 2.0, 1.8 and 2.1 s | 2.3, 1.9 and 3.0 s |

One of the three runs in which the daughter was told earlier, that of 10:51, failed the test: the ticks a second after the divisions were too few.

So that change was dropped. An arena that writes down when it stands still shows why it does not help ([`m25/watched-where.txt`](evidence/m25/watched-where.txt)). The first turn of the event loop in the daughter takes one to two and a half seconds. Before it is over, the program cannot look at what the daughter was told, or call another machine. The daughter's one processor is never idle in it. In the first division the daughter passed on its first message 2.4 s after its start as it is, and 2.3 s after it when it was told earlier.

The resets are not why that turn takes so long. Four more runs slowed them down, in one of them to 50 every tenth of a second. Then 118 connections ended in that turn instead of 2,050, and it took 2.0 s all the same.

We think that it is the daughter's memory. A machine started from a point gets a page of it when it first touches it: KVM counted 12,000 to 16,000 pages in a daughter's first second, 10,000 to 11,000 in the second and 3,000 to 8,000 in the third. That this is where the time goes is not proven. The mother's arena has slow turns too, of up to 1.3 s from the point on, and the mother has to be given a copy of each page it writes to after the point. Both are how a point works in virtax, and virtax has [an open issue about the first](virtax-notes.md#what-virtaxs-issues-and-pull-requests-say).

## Limits

- Watchers receive nothing for one and a half to four seconds when their machine divides: the pause, and then the time [until the daughter's program, slow at first, has reached the first machine](#why-watchers-wait-so-long). What was sent meanwhile is not repeated. Players receive nothing for as long as the first machine stands still for the capture.
- The daughter's program goes on a few milliseconds before the file that says so is there, and may have been copied in the middle of a tick. So it can play one tick by itself, in which its watchers see the players a step from where they are. That was so in one of the nine divisions first kept as evidence, and in one of 27 with virtax 0.1.24.
- Only watching is shared. All players are still in one machine, and one processor.
- If the first machine is gone, no daughter has anything to pass on.

## Run it

```sh
. ~/virtax-one/env; bash deploy/install.sh
python3 e2e/watched.py 50 4000 3     # players, watchers, divisions
```

## Raw output

| Files | What they are |
|---|---|
| [`m25/watched.txt`](evidence/m25/watched.txt) | `amoeba-2`, virtax 0.1.23 |
| [`m34/watched-0123.txt`](evidence/m34/watched-0123.txt), [`m34/watched-0124.txt`](evidence/m34/watched-0124.txt) | `amoeba-2`, virtax 0.1.23 and 0.1.24 |
| [`m22/watched-half.txt`](evidence/m22/watched-half.txt), [`m25/watched-then.txt`](evidence/m25/watched-then.txt) | `amoeba-2`, virtax 0.1.21, and the same test with 0.1.23 |
| [`m22/watched.txt`](evidence/m22/watched.txt), [`m22/watched-amoeba.txt`](evidence/m22/watched-amoeba.txt), [`m22/processors.txt`](evidence/m22/processors.txt) | the runs that failed on `amoeba-2`, the same on `amoeba`, and how fast the processors of both are |
| [`m17/watched.txt`](evidence/m17/watched.txt), [`m17/watched-4000.txt`](evidence/m17/watched-4000.txt), [`m17/watched-4000-first.txt`](evidence/m17/watched-4000-first.txt), [`m17/watched-before.txt`](evidence/m17/watched-before.txt) | `amoeba`, virtax 0.1.21, and the arena that does not help |
| [`m25/watched-told-earlier.txt`](evidence/m25/watched-told-earlier.txt), [`m25/watched-where.txt`](evidence/m25/watched-where.txt) | why watchers wait so long |
