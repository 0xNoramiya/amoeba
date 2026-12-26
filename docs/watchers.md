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

| 26 December 2026, on one server | [2,000 watchers](evidence/m17/watched.txt) | [4,000 watchers](evidence/m17/watched-4000.txt) |
|---|---|---|
| Ticks a second in one machine | 26.5 | 20.5 |
| In the four it became, for players and for watchers | 30.0 and 30.0 | 30.0 and 29.9 |
| Watchers in each of the four | 500 | 1,000 |
| Lost, or announced as gone | nobody | nobody |
| How long a watcher heard nothing, at worst, in each division | 1.3, 1.8 and 1.8 s | 2.5, 2.3 and 0.6 s |
| How long a player did | 0.4, 0.3 and 0.04 s | 0.08, 0.5 and 0.08 s |
| How far a watcher is behind the players, p50, in one machine and in four | 13 and 9 ms | 22 and 19 ms |

The game wants to make 30 ticks a second. With an arena that never looks whether it is a daughter, her watchers were told of another game: in 129 ticks by the time the test looked ([`watched-before.txt`](evidence/m17/watched-before.txt)).

## Limits

- Watchers hear nothing for half a second to two and a half when their machine divides: the pause, and until the daughter's program has reached the first machine. What was said meanwhile is not told again. Players hear nothing for as long as the first machine stands still for the capture.
- The daughter's program goes on a few milliseconds before the word that she is one is there, and may have been copied in the middle of a tick. So she can play one tick by herself, in which her watchers see the players a step from where they are. That was so in one of the nine divisions kept as evidence.
- Only watching is shared. All players are still in one machine, and one processor.
- If the first machine is gone, no daughter has anything to pass on.
