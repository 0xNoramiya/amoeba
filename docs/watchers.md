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

Three times on `amoeba-2`, 27 December 2026, with the final code and 4,000 watchers ([`m22/watched-half.txt`](evidence/m22/watched-half.txt)):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second in one machine | 19.0 | 22.0 | 21.7 |
| In the four it became, for players and for watchers | 30.0 and 29.8 | 29.1 and 29.5 | 30.0 and 29.8 |
| The test says | passed | **failed**: it wants more than 29.1 | passed |
| Lost, or announced as gone | nobody | nobody | nobody |
| How long a watcher heard nothing, at worst, in each division | 3.2, 2.4 and 2.3 s | 3.2, 1.8 and 1.6 s | 3.3, 2.0 and 1.9 s |
| How long a player did | 0.2, 0.5 and 0.1 s | 0.1, 0.5 and 0.1 s | 0.1, 0.5 and 0.1 s |
| How far a watcher is behind the players, p50, in one machine and in four | 19 and 19 ms | 19 and 23 ms | 17 and 21 ms |

And as it was before, on `amoeba`, 26 December 2026:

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

The longest silence of a watcher was 2.5 s in the run that this page and the README had quoted. That was the better one of two: the [other one](evidence/m17/watched-4000-first.txt) had 3.3 s. Today it was between 2.2 and 4.0 s on `amoeba`, and between 3.0 and 3.3 on `amoeba-2`. The code is not the reason: the daemon of 26 December, run in turn with the final one, had 3.8 and 2.8 s, and the final one 2.2 and 3.2.

One run wrote down where the time goes ([`m22/watched-where.txt`](evidence/m22/watched-where.txt)). In its first division, of 4,000 watchers into twice 2,000, the longest silence was 3.7 s:

| | |
|---|---|
| the gate is shut | 0.8 s |
| until the daughter's program is told where the first machine is | 2.2 s |
| until it has called there and passes on the first tick | 0.15 s |
| the rest | not explained: the watcher's last tick before the gate, and those that wait in a queue |

The 2.2 s are ours. Amoeba tells her at the very end of a division, once all copies of the other half's connections are reset, and with 2,000 of them that took three rounds and 2.0 s. With 1,000 it was one round and 0.7 s. She could be told earlier. That would be a change of the daemon after its last measurements, so it is not made.

## Limits

- Watchers hear nothing for one and a half to four seconds when their machine divides: the pause, and [until the daughter's program has reached the first machine](#why-watchers-wait-so-long). What was said meanwhile is not told again. Players hear nothing for as long as the first machine stands still for the capture.
- The daughter's program goes on a few milliseconds before the word that she is one is there, and may have been copied in the middle of a tick. So she can play one tick by herself, in which her watchers see the players a step from where they are. That was so in one of the nine divisions kept as evidence.
- Only watching is shared. All players are still in one machine, and one processor.
- If the first machine is gone, no daughter has anything to pass on.
