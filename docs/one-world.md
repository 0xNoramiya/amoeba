<!-- SPDX-License-Identifier: Apache-2.0 -->
# Example: one world in several machines

Callers who all affect each other are one group, and Amoeba never splits a group. A room in which all players are together therefore stays in one machine, and its game is as fast as that machine makes it. This is an arena that can be divided all the same: each half has the whole world, and tells the others what its own players do. With 2,000 players in one room, one machine made 17.9 to 19.7 of the 30 ticks a second that the game wants, two made 29.3 to 29.9, and four made 30.0. No player was lost, and no two players were told of different worlds in the same tick. While a machine divided, the world stood still for a player for up to 4.1 s in these runs; a later change made that shorter for those who stay.

**The program has to do that. Amoeba divides the callers and nothing else**, and nothing in it was changed for this. So it is not part of the main claim.

## Setup

| | |
|---|---|
| Program | an arena in Node: all players in one room bump into each other, and paint tiles in the colour of their team. The tiles and the score stay. [`demo/arena/one-world.js`](../demo/arena/one-world.js) has the calls and the clock, and [`demo/arena/world.js`](../demo/arena/world.js) has the world. The arena of the main demo is another program and knows nothing of this |
| Machine | 1 processor |
| Servers | `amoeba-2` with 16 processors, and `amoeba` with 8 |
| virtax | 0.1.23, on 27 December 2026 |
| Test | [`e2e/one_world.py`](../e2e/one_world.py) |

```sh
vx machine create DISK --net eth0=NETWORK --net eth1=SECOND --service amoeba --config 'amoeba={
  "before_division": {"command": ["/bin/sh", "-c", "rm -f /run/stands; touch /run/still; until [ -e /run/stands ]; do sleep 0.01; done"], "seconds": 2},
  "after_capture":   {"command": ["/bin/rm", "-f", "/run/still"]},
  "after_division":  {"command": ["/bin/rm", "-f", "/run/still"]}}' -- node /one-world.js 7000 7300
sudo amoeba adopt MACHINE --net eth0 --port 7000
sudo amoeba divide MACHINE
```

## How it works

**The first machine puts each tick together, and all halves apply the same tick.** Each half moves the players who call it, against the world as it was in the tick before, and sends where they are now and what they painted. The first machine makes one message of all that and sends it to every half. So the same tick is the same world in every half, by the way it is made. Each player is told a hash of the world with each tick, and the test compares those of all players.

**Every tile has one owner**, a half that decides what is painted there and in which order. The other halves ask the owner. What was asked is part of the world until the owner has answered, so a half that takes a tile over finds what was still open.

**While its machine is copied the world stands still.** A daughter is a copy of the machine, and for some hundredths of a second after it has started, the program in it does not know that. If it is a copy of the first machine, it would put the next tick together itself, out of what it alone has received, and that is another world. So Amoeba's [command before a division](divide.md#help-for-programs-that-want-it) asks the program to make no more ticks and waits until the program says so. As soon as the machine is copied, another command lets it go on. The copy was asked too, and there no command lets it go on, so the daughter stands still by itself until it has joined the first machine. While the world stands still each player can move, and all other players stand still for them.

**A daughter starts with the world as it was at the cut.** It learns from `/run/amoeba/born` that it is a daughter, and from `/run/amoeba/moved` which callers it has. It calls the first machine, and says which tick it has and its hash. It gets every tick since then. If the first machine does not have them all any more, or had another world in that tick, the daughter gets the whole world.

**What a player did at the cut is done once.** Both halves may have read the same message of a player before the division. The paints of each player are counted, and the count is part of the world. A half that joins leaves out those that are counted already.

**During the gap the players of the other half stand still.** They are in the world, and no player is told that they are gone. A half whose call to the first machine breaks lets its own players go on, and all others stand still for them. When it is back, what its players did meanwhile is added.

**A half that has sent nothing for 10 seconds is gone**, and its players with it. Its tiles go to the others.

<a id="what-it-was-measured-to-do"></a>
## Results

### From one machine to eight

2,000 players in one room, on `amoeba-2`, 27 December 2026 with virtax 0.1.23: a machine with one processor divides until there are eight ([`m27/grow.txt`](evidence/m27/grow.txt), `e2e/one_world.py grow`). The game wants 30 ticks a second and makes no more. The three runs came one after the other, on a server that was [quiet](../e2e/quiet.py):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second, one machine | 17.9 | 18.2 | 19.7 |
| Ticks a second, two | 29.4 | 29.9 | 29.3 |
| Ticks a second, four | 30.0 | 30.0 | 30.0 |
| Ticks a second, eight | 30.0 | 30.1 | 30.0 |
| The longest the world stood still for any player, while it divides (shorter now, see below) | 2.8 s | 4.1 s | 3.4 s |
| The same with nothing dividing, in one machine and in eight | 133 and 104 ms | 153 and 95 ms | 134 and 84 ms |
| Sent between the halves, in all: two, four, eight | 1.2, 3.2, 6.8 MB/s | 1.3, 3.2, 6.8 MB/s | 1.2, 3.2, 6.9 MB/s |
| Gate shut, p50 and worst of 7 divisions | 874 and 947 ms | 862 and 1141 ms | 861 and 973 ms |

No player was lost in any of them, and no two players were told of different worlds in the same tick. Four halves are enough here, and eight only send more to each other.

### How long the world stands still for a player

At the time of the runs above the world stood still until the gate was open again. Now a command (`after_capture`) lets it go on as soon as the machine is copied. This compares the two, on `amoeba-2`, virtax 0.1.23, 27 December 2026. The same machine divides until there are four, 20 seconds apart. Milliseconds: the median over the runs of what half of the players waited at most, and in brackets the worst of any player. Five runs with 400 players and four with 2,000 ([`e2e/one_world.py`](../e2e/one_world.py) `late` and `grow` in turn, [`m31/world-waits.txt`](evidence/m31/world-waits.txt)):

| Players | Division | | Without the command | With it |
|---|---|---|---|---|
| 400 | first | those who stay | 902 (1,355) | 275 (378) |
| | | those who move | 1,578 (2,051) | 1,493 (1,645) |
| | second | those who stay | 778 (814) | 263 (283) |
| | | those who move | 1,483 (1,520) | 1,475 (1,547) |
| 2,000 | first | those who stay | 2,081 (2,409) | 1,284 (1,684) |
| | | those who move | 3,107 (3,903) | 2,602 (2,902) |
| | second | those who stay | 1,256 (1,783) | 713 (1,018) |
| | | those who move | 2,020 (2,302) | 1,899 (2,207) |

In both it was the first machine that divided. In the third division it is a daughter. The world does not stand still for that, since a daughter makes no ticks, and the command changes nothing: those who stay waited 0 ms with 400 players both ways, and with 2,000 between 0.4 and 0.8 seconds. Those who move waited 1.3 seconds without it and 0.8 with it (400 players), and 1.0 and 1.2 (2,000). That is chance: after the gate a daughter needs about 0.2, 0.5 or 1 second to join, and all three occur both ways.

Those who move gain little or nothing. They wait for the gate, and then until their half may call the first machine, which is when the last [copies of connections](divide.md) are gone. That takes as long as before.

**An unexplained difference.** In 15 rounds before these the divisions came at once after each other, and those who move seemed to wait longer with the command. [A point](virtax-notes.md#found-on-the-way) took more than 200 ms in 13 of 45 divisions with the command, and in 3 of 45 without it. With 20 seconds between them it was 1 of 27 and 4 of 27. This page once said that it was the server's disk. That was wrong: in most of these points virtax was packing its own files, in memory of the server that is slow at the first touch. The command has no part in that. These runs do not say whether it was chance that more of the slow points fell to the command, or whether it is because its divisions follow each other sooner.

### On a busy server it does not get faster

2,000 players on `amoeba`, virtax 0.1.23, while its host kept half of the processors to itself. Dividing did not help there: 22.9 ticks a second in one machine and 17.7 in eight ([`m27/busy.txt`](evidence/m27/busy.txt)). The likely reason: all halves wait for each other in every tick, so the slowest sets the pace, and the more there are, the likelier one has no processor just then. Rooms that are not split do not wait for each other.

<a id="what-was-tried"></a>
### When something breaks

`e2e/one_world.py trouble`, 400 players and three machines, virtax 0.1.23, passed eight times, six of them on `amoeba` and two on `amoeba-2` ([`m27/trouble.txt`](evidence/m27/trouble.txt)):

1. The call between two halves breaks for four seconds, and both play on. The daughter comes back, the changes since then are enough, and no player was told that another was gone.
2. A daughter is killed, and after 10 seconds the other two halves have its tiles.
3. A daughter retires, and the world and the score are as they were.

What cannot be timed so well with real machines is in [`demo/arena/world.test.js`](../demo/arena/world.test.js), without any:

- one machine and four halves make the same world of the same input, tick for tick;
- two players in different halves who touch bounce off each other;
- two paint the same tile at the same moment in different halves, and every player sees the same one of them;
- a daughter that comes too late gets the whole world, and so does one that went on by itself;
- a call breaks and comes back, over and over, and nothing is lost or done twice.

We put eleven faults into the program, one at a time, and those tests noticed each.

**What they did not notice**, and nor did three runs of seven divisions with 2,000 players: at first the world did not stand still, and a daughter that had just started played on by itself until it knew that it was one. In a full run of all tests 200 players were then told of 23 ticks that no other player had ([`m27/apart.txt`](evidence/m27/apart.txt)). The same code failed in two of four further runs. A first repair went by the clock: a machine that has just missed a tenth of a second may be a copy. It passed, but the first machine's clock stops for as long as that too, once even with nothing dividing, and then the world stood still for a second. Now it goes by the two commands, and [`demo/arena/one-world.test.js`](../demo/arena/one-world.test.js) has a test for it that needs no real machine.

## Limits

- **If a daughter dies, its callers are lost, and so is what they did since the daughter last sent something to the first machine**, which is a tick or two. What others asked of its tiles in the 10 seconds until the daughter is given up waits, and is then done by the new owner. The same happens when a new daughter has to call twice, because the first machine took more than a second to let it in: it then counts as two, and the tiles of the one that never was wait for as long. We saw that on a laptop that was heavily overloaded, and in no division.
- **If the first machine dies, the world falls apart**: the others play on, each by itself. The first machine is also the one with the family's address, so new callers reach no machine either.
- **In a division the world stands still** for all players while the first machine is copied: for 1.7 seconds at worst with 2,000 players, and 0.4 with 400, when nothing else holds virtax up. Those who move wait longer, 2.9 and 1.6 seconds. When a point took virtax longer it was up to 1.9 and 3.4 seconds with 2,000, and 1.5 and 2.8 with 400. A program that does not answer the first command within 2 seconds is not divided.
- **The slowest half sets the pace.** All wait up to 100 ms for one that does not answer. After that its players stand still for the others until it has caught up.
- **Every half has the whole world and receives what every player does.** What a division saves is the work for each caller: to move them, and to tell them. What every half has to know grows with all players and is done in every half.
- A player who paints a tile of another half sees it two or three ticks later than one of their own half.
- It is a test program: players are told where they are and a hash of the world, not the paint itself. `GET /world` says the score and a hash of the tiles.

## Who did it before

That several servers have the same game and exchange what their players do is not new. Cronin, Filstrup, Kurc and Jamin describe servers that mirror each other for games, and how to keep them the same ([NetGames 2002](https://doi.org/10.1145/566500.566510)). Chen, Wu, Delap, Knutsson, Lu and Amza move parts of a world to other servers while the game runs, without the players noticing ([PPoPP 2005](https://doi.org/10.1145/1065944.1065982)). [MultiPaper](https://github.com/MultiPaper/MultiPaper) lets several Minecraft servers have one world, each piece of which has one server that owns it. Our tiles are owned in the same way.

What is ours is how a second server comes to be: it is a copy of the first, so it has the world already, and half of the players go on with it without dialing again.

## Run it

```sh
. ~/virtax-one/env; bash deploy/install.sh
python3 e2e/one_world.py grow 2000 8 0     # players, machines, seconds between two divisions
python3 e2e/one_world.py late 2000 4 20    # the same, but the world goes on only when the division is over
python3 e2e/one_world.py trouble
```

## Raw output

| File | What it is |
|---|---|
| [`m27/grow.txt`](evidence/m27/grow.txt) | from one machine to eight |
| [`m31/world-waits.txt`](evidence/m31/world-waits.txt) | how long the world stands still, with the command and without it |
| [`m27/busy.txt`](evidence/m27/busy.txt) | the same as `grow.txt` on `amoeba` while its host was busy |
| [`m27/trouble.txt`](evidence/m27/trouble.txt) | a call that breaks, a daughter that dies, one that retires |
| [`m27/apart.txt`](evidence/m27/apart.txt) | a daughter that played on by itself, before the repair |
