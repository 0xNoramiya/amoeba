<!-- SPDX-License-Identifier: Apache-2.0 -->
# One room with many watchers

A group is never split, so one big room cannot be shared between two machines. Those who only watch it can. This is what an arena with one room and thousands of watchers does. **The program has to help here**, so it is not part of the main claim.

- Players call one port, watchers another. The players' port is pinned, so all players stay in the first machine, and the game with them.
- Each division moves half of the watchers of some machine to a daughter. They do not dial again.
- In the daughter the program finds out that it is one, and stops playing. It calls the first machine as one watcher more, and passes on what it hears to all of its own.

```sh
vx machine create DISK --net eth0=NETWORK --net eth1=SECOND --service amoeba -- node /arena.js 7000 1 7100
sudo amoeba adopt MACHINE --net eth0 --pin 7000 --port 7100
```

The daughter calls the first machine over a second net, because she holds the family's address herself. A granddaughter calls the first machine too, not her mother.

## What the program does for it

It is some twenty lines in [`demo/arena/arena.js`](../demo/arena/arena.js), `isDaughter` and `watch`. No command has to be run before or after a division.

1. Before each tick it looks whether there is a file `/run/amoeba/born`, or another one than at the last tick. Amoeba writes it in a daughter as soon as she lives, and before the gate opens. If it is there, the room stands still.
2. Once the file says where the `first` machine is, she can be called. The program does, and from then on passes on every message as it is. It puts each together once for all watchers.
3. If that connection ends, it calls again, five times a second.

## What was tried

[`e2e/watched.py`](../e2e/watched.py): 50 players and 2,000 or 4,000 watchers, three divisions. Each tick a player is told where they are, and a watcher where everybody is. The swarm adds up the places the players were told and compares them with what each watcher was told in the same tick.

Three times on `amoeba-2`, 27 December 2026, with virtax 0.1.23 and 4,000 watchers ([`m25/watched.txt`](evidence/m25/watched.txt)). All three passed, and the test wants more than 29.1 ticks a second:

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 22.0 | 22.5 | 26.0 |
| In the four it became, for players and for watchers | 29.8 and 29.5 | 29.9 and 29.7 | 30.0 and 30.0 |
| Lost, or announced as gone | nobody | nobody | nobody |
| How long a watcher heard nothing, at worst, in each division | 3.3, 2.3 and 2.0 s | 3.3, 2.3 and 2.4 s | 3.4, 2.4 and 2.4 s |
| How long a player did | 0.9, 0.9 and 0.1 s | 0.7, 0.8 and 0.1 s | 0.8, 0.9 and 0.1 s |
| How far a watcher is behind the players, p50, in one machine and in four | 17.5 and 23 ms | 19.5 and 24.5 ms | 16.5 and 24 ms |

With virtax 0.1.24 it is about the same. On the night of 28 December the test ran three times with 0.1.23 and nine times with 0.1.24, on the same quiet server and only while its disk was fast. After the first division a watcher heard nothing for 3.5, 3.9 and 3.0 s with 0.1.23, and for 2.1 to 3.9 with 0.1.24, 3.1 in the middle. One of the nine **failed** by a hair: 29.0 ticks a second for the players, where the test wants more than 29.1 ([0.1.23](evidence/m34/watched-0123.txt), [0.1.24](evidence/m34/watched-0124.txt)).

The same on the same day with virtax 0.1.21 and the code of v0.2.1 ([`m22/watched-half.txt`](evidence/m22/watched-half.txt)). Its players look better than they were: the test did not count a silence that ended before `divide` returned, and now it does. That test as it was, run twice with virtax 0.1.23 and the code of now, gave a player 0.1, 0.5 and 0.2 s, and 0.1, 0.5 and 1.6 ([`m25/watched-then.txt`](evidence/m25/watched-then.txt)). The 1.6 s came in a division of a daughter, which does not touch the players' machine. We do not know why, and saw it once.

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 19.0 | 22.0 | 21.7 |
| In the four it became, for players and for watchers | 30.0 and 29.8 | 29.1 and 29.5 | 30.0 and 29.8 |
| The test says | passed | **failed**: it wants more than 29.1 | passed |
| Lost, or announced as gone | nobody | nobody | nobody |
| How long a watcher heard nothing, at worst, in each division | 3.2, 2.4 and 2.3 s | 3.2, 1.8 and 1.6 s | 3.3, 2.0 and 1.9 s |
| How long a player did | 0.2, 0.5 and 0.1 s | 0.1, 0.5 and 0.1 s | 0.1, 0.5 and 0.1 s |
| How far a watcher is behind the players, p50, in one machine and in four | 19 and 19 ms | 19 and 23 ms | 17 and 21 ms |

And as it was before, on `amoeba`, 26 December 2026, with 0.1.21 too:

| | [2,000 watchers](evidence/m17/watched.txt) | [4,000 watchers](evidence/m17/watched-4000.txt) |
|---|---|---|
| Ticks a second in one machine | 26.5 | 20.5 |
| In the four it became, for players and for watchers | 30.0 and 30.0 | 30.0 and 29.9 |
| Watchers in each of the four | 500 | 1,000 |
| Lost, or announced as gone | nobody | nobody |
| How long a watcher heard nothing, at worst, in each division | 1.3, 1.8 and 1.8 s | 2.5, 2.3 and 0.6 s |
| How long a player did | 0.4, 0.3 and 0.04 s | 0.08, 0.5 and 0.08 s |
| How far a watcher is behind the players, p50, in one machine and in four | 13 and 9 ms | 22 and 19 ms |

The game wants to make 30 ticks a second. With an arena that never looks whether it is a daughter, her watchers were told of another game: in 129 ticks by the time the test looked ([`watched-before.txt`](evidence/m17/watched-before.txt)).

## What got worse, and why

**The first three runs on `amoeba-2` were worse than on `amoeba`, and two of them failed** ([`m22/watched.txt`](evidence/m22/watched.txt)): 29.7, 27.4 and 26.5 ticks a second in four machines instead of 30.0. That was the test and not the arena. The machine with the 4,000 watchers had 4 processors, and all four were full, while those of the arenas were at 76 to 83%. Now the watchers get half of the server's processors, which is 4 on `amoeba`, as before, and 8 on `amoeba-2`. With that it is the table above.

On `amoeba` four processors are enough, and there the same test passed five times out of five on the same day ([`m22/watched-amoeba.txt`](evidence/m22/watched-amoeba.txt)). One processor alone is equally fast on both servers, also beside busy ones. But they are not equally close to each other. A word from one to the next and back takes about 50 ns where two share a cache and about 340 where they do not, and on `amoeba-2` fewer of them do ([`m22/processors.txt`](evidence/m22/processors.txt)). A test that sends 120,000 messages a second from machine to machine would feel that. So we think that this is the reason. It is not proven.

### Why watchers wait so long

In each division somebody hears nothing for two to three seconds, though the gate is shut for less than one. Amoeba tells a daughter where the first machine is at the very end, once all copies of the other half's connections are reset. With 2,000 of them that is 1.7 to 2.0 s after the gate has opened, with 1,000 it is 0.9, and until 27 December we took it for the reason.

It is not. We tried a daemon that tells her beside the resets, 0.2 to 0.4 s after the gate opens. The longest a watcher heard nothing, in three runs each, in turn, on `amoeba-2` with virtax 0.1.23 ([`m25/watched-told-earlier.txt`](evidence/m25/watched-told-earlier.txt)):

| | As it is | Told earlier |
|---|---|---|
| First division, 2,000 of 4,000 watchers move | 3.3, 2.3 and 3.2 s | 2.8, 2.9 and 2.7 s |
| Second, 1,000 move | 2.3, 2.3 and 2.4 s | 2.4, 2.3 and 1.8 s |
| Third, 1,000 move, from a daughter | 2.0, 1.8 and 2.1 s | 2.3, 1.9 and 3.0 s |

So that change was dropped. An arena that writes down when it stands still shows why it does not help ([`m25/watched-where.txt`](evidence/m25/watched-where.txt)). The first turn of the daughter's loop after her birth takes one to two and a half seconds, and she cannot look at what she was told, or call anybody, before it is over. Her one processor is never idle in it. In the first division she passed on her first word 2.4 s after her birth as it is, and 2.3 s after it when she was told earlier.

The resets are not why that turn takes so long. Four more runs slowed them down, in one of them to 50 every tenth of a second. Then 118 connections ended in that turn instead of 2,050, and it took 2.0 s all the same.

We think that it is her memory. A machine started from a point gets a page of it when she first touches it: KVM counted 12,000 to 16,000 in a daughter's first second, 10,000 to 11,000 in the second and 3,000 to 8,000 in the third. That this is where the time goes is not proven. The mother's arena has slow turns too, of up to 1.3 s from the point on, and she has to be given a copy of each page she writes to after it. Both are how a point works in virtax, and it has [an open issue about the first](virtax-notes.md#what-virtaxs-issues-and-pull-requests-say).

## Limits

- Watchers hear nothing for one and a half to four seconds when their machine divides: the pause, and [until the daughter's program, slow at first, has reached the first machine](#why-watchers-wait-so-long). What was said meanwhile is not told again. Players hear nothing for as long as the first machine stands still for the capture.
- The daughter's program goes on a few milliseconds before the word that she is one is there, and may have been copied in the middle of a tick. So she can play one tick by herself, in which her watchers see the players a step from where they are. That was so in one of the nine divisions kept as evidence.
- Only watching is shared. All players are still in one machine, and one processor.
- If the first machine is gone, no daughter has anything to pass on.
