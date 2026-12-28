<!-- SPDX-License-Identifier: Apache-2.0 -->
# One world in several machines

Callers who all affect each other are one group, and Amoeba never splits a group. A room in which all players are together therefore stays in one machine, and its game is as fast as that one makes it. This is an arena that can be divided all the same: every half has the whole world, and tells the others what her own players do. **The program has to do that. Amoeba divides the callers and nothing else**, and nothing in it was changed for this. So it is not part of the main claim.

Everybody in one room, players bump into each other, and paint tiles in the colour of their team. The tiles and the score stay.

```sh
vx machine create DISK --net eth0=NETWORK --net eth1=SECOND --service amoeba --config 'amoeba={
  "before_division": {"command": ["/bin/sh", "-c", "rm -f /run/stands; touch /run/still; until [ -e /run/stands ]; do sleep 0.01; done"], "seconds": 2},
  "after_capture":   {"command": ["/bin/rm", "-f", "/run/still"]},
  "after_division":  {"command": ["/bin/rm", "-f", "/run/still"]}}' -- node /one-world.js 7000 7300
sudo amoeba adopt MACHINE --net eth0 --port 7000
sudo amoeba divide MACHINE
```

It is [`demo/arena/one-world.js`](../demo/arena/one-world.js), which has the calls and the clock, and [`demo/arena/world.js`](../demo/arena/world.js), which has the world. The arena of the main demo is another program and knows nothing of this.

## How the world stays one

**The first machine puts each tick together, and all apply the same tick.** Each half moves the players who call her, against the world as it was in the tick before, and sends where they are now and what they painted. The first machine makes one message of all that and sends it to everybody. So the same tick is the same world in every half, by the way it is made. Each player is told a hash of the world with each tick, and the test compares those of all players.

**Every tile has one owner**, a half who says what is painted there and in which order. The others ask her. What was asked is part of the world until she has answered, so whoever takes a tile over finds what was still open.

**While its machine is copied the world stands still.** A daughter is a copy of the machine, and for some hundredths of a second after she has woken she does not know that. If she is a copy of the first machine, she would put the next tick together herself, out of what she alone has heard, and that is another world. So Amoeba's [command before a division](divide.md#help-for-programs-that-want-it) asks the program to make no more ticks and waits until it says so. As soon as the machine is copied, another command lets it go on. In the copy it was asked too and nobody lets it go on there, so she stands still by herself until she has joined the first machine. While the world stands still players can move, and everybody else stands still for them.

**A daughter wakes with the world as it was at the cut.** She learns from `/run/amoeba/born` that she is new, and from `/run/amoeba/moved` which callers she has. She calls the first machine, and says which tick she has and its hash. She gets every tick since then. If the first machine does not have them all any more, or had another world in that tick, she gets the whole world.

**What a player did at the cut is done once.** Both halves may have read the same words of a player before the division. The paints of each player are counted, and the count is part of the world. A half who joins leaves out those that are counted already.

**During the gap the players of the other half stand still.** They are in the world, and nobody is told that they are gone. A half whose call to the first machine breaks lets her own players go on, and everybody else stands still for them. When she is back, what they did meanwhile is added.

**A half who has said nothing for 10 seconds is gone**, and her players with her. Her tiles go to the others.

## What it was measured to do

2,000 players in one room, on `amoeba-2`, 27 December 2026 with virtax 0.1.23: a machine with one processor divides until there are eight ([`m27/grow.txt`](evidence/m27/grow.txt)). The game wants 30 ticks a second and makes no more. [`e2e/one_world.py grow`](../e2e/one_world.py):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second, one machine | 17.9 | 18.2 | 19.7 |
| Ticks a second, two | 29.4 | 29.9 | 29.3 |
| Ticks a second, four | 30.0 | 30.0 | 30.0 |
| Ticks a second, eight | 30.0 | 30.1 | 30.0 |
| The longest the world stood still for any player, while it divides (shorter now, see below) | 2.8 s | 4.1 s | 3.4 s |
| The same with nothing dividing, in one machine and in eight | 133 and 104 ms | 153 and 95 ms | 134 and 84 ms |
| Between the halves, in all: two, four, eight | 1.2, 3.2, 6.8 MB a second | 1.3, 3.2, 6.8 MB a second | 1.2, 3.2, 6.9 MB a second |
| The gate was shut, p50 and worst of 7 | 874 and 947 ms | 862 and 1141 ms | 861 and 973 ms |

Nobody was lost in any of them, and no two players were told of different worlds in the same tick. At the time of these runs the world stood still until the gate was open again. It is shorter now, as the next table shows. Four halves are enough here, and eight only send more to each other. The three runs came one after the other, on a server that was [quiet](../e2e/quiet.py).

**How long the world stands still for a player**, in milliseconds, with the command that lets it go on as soon as the machine is copied and without it. The same machine divides until there are four, 20 seconds apart, on `amoeba-2`, 27 December 2026. Medians of what half of the players waited at most, and in brackets the worst of any player in five runs with 400 players and four with 2,000 ([`e2e/one_world.py`](../e2e/one_world.py) `late` and `grow` in turn, [`m31/world-waits.txt`](evidence/m31/world-waits.txt)):

| | Without | With |
|---|---|---|
| 400 players, the first division: those who stay | 902 (1,355) | 275 (378) |
| those who move | 1,578 (2,051) | 1,493 (1,645) |
| The second: those who stay | 778 (814) | 263 (283) |
| those who move | 1,483 (1,520) | 1,475 (1,547) |
| 2,000 players, the first division: those who stay | 2,081 (2,409) | 1,284 (1,684) |
| those who move | 3,107 (3,903) | 2,602 (2,902) |
| The second: those who stay | 1,256 (1,783) | 713 (1,018) |
| those who move | 2,020 (2,302) | 1,899 (2,207) |

In both it was the first machine that divided. In the third division it is a daughter. The world does not stand still for that, since she makes no ticks, and the command changes nothing: those who stay waited 0 ms with 400 players both ways, and with 2,000 between 0.4 and 0.8 seconds. Those who move waited 1.3 seconds without it and 0.8 with it (400 players), and 1.0 and 1.2 (2,000). That is chance: after the gate a daughter needs about 0.2, 0.5 or 1 second to join, and all three come both ways.

Those who move gain little or nothing. They wait for the gate, and then until their half may call the first machine, which is when the last [copies of connections](divide.md) are gone. That takes as long as before. In 15 rounds before these the divisions came at once after each other, and those who move seemed to wait longer with the command. [A point](virtax-notes.md#found-on-the-way) took more than 200 ms in 13 of 45 divisions with the command, and in 3 of 45 without it. With 20 seconds between them it was 1 of 27 and 4 of 27. This page once said that it was the server's disk. That was wrong: in most of these points virtax was packing its own files, in memory of the server that is slow at the first touch. The command has no part in that. Whether it was chance that more of them fell to it, or because its divisions follow each other sooner, these runs do not say.

On `amoeba`, while its host kept half of the processors to itself, it did not get faster: 22.9 ticks a second in one machine and 17.7 in eight ([`m27/busy.txt`](evidence/m27/busy.txt)). The likely reason: all halves wait for each other in every tick, so the slowest sets the pace, and the more there are, the likelier one has no processor just then. Rooms that are not split do not wait for each other.

## What was tried

[`e2e/one_world.py trouble`](../e2e/one_world.py), 400 players and three machines ([`m27/trouble.txt`](evidence/m27/trouble.txt)), eight times: the call between two halves breaks for four seconds, and both play on. She comes back, the changes since then are enough, and nobody was told that somebody was gone. Then a daughter is killed, and after 10 seconds the other two have her tiles. Then one retires, and the world and the score are as they were.

What cannot be timed so well with real machines is in [`demo/arena/world.test.js`](../demo/arena/world.test.js), without any:

- one machine and four halves make the same world of the same words, tick for tick;
- two players in different halves who touch bounce off each other;
- two paint the same tile at the same moment in different halves, and everybody sees the same one of them;
- a daughter who comes too late gets the whole world, and so does one who went on by herself;
- a call breaks and comes back, over and over, and nothing is lost or done twice.

We put eleven faults into the program, one at a time, and those tests noticed each.

**What they did not notice**, and nor did three runs of seven divisions with 2,000 players: at first the world did not stand still, and a daughter who had just woken played on by herself until she knew what she was. In a full run of all tests 200 players were then told of 23 ticks that nobody else had ([`m27/apart.txt`](evidence/m27/apart.txt)). The same code failed in two of four further runs. A first repair went by the clock: whoever has just missed a tenth of a second may be a copy. It passed, but the first machine's clock stops for as long as that too, once even with nothing dividing, and then the world stood still for a second. Now it goes by the two commands, and [`demo/arena/one-world.test.js`](../demo/arena/one-world.test.js) has a test for it that needs no real machine.

## Limits

- **If a daughter dies, her callers are lost, and what they did since she last spoke to the first machine**, which is a tick or two. What others asked of her tiles in the 10 seconds until she is given up waits, and is then done by the new owner. The same happens when a new daughter has to call twice, because the first machine took more than a second to let her in: she then counts as two, and the tiles of the one who never was wait for as long. We saw that on a laptop with far too much to do, and in no division.
- **If the first machine dies, the world falls apart**: the others play on, each by herself. She is also the one with the family's address, so new callers find nobody either.
- **In a division the world stands still** for everybody while the first machine is copied: for 1.7 seconds at worst with 2,000 players, and 0.4 with 400, when nothing else holds virtax up. Whoever moves waits longer, 2.9 and 1.6 seconds. When a point took virtax longer it was up to 1.9 and 3.4 seconds with 2,000, and 1.5 and 2.8 with 400. A program that does not answer the first command within 2 seconds is not divided.
- **The slowest half sets the pace.** All wait up to 100 ms for one who does not answer. After that her players stand still for the others until she has caught up.
- **Every half has the whole world and hears of every player.** What a division saves is the work for each caller: to move them, and to tell them. What everybody has to know grows with all players and is done in every half.
- A player who paints a tile of another half sees it two or three ticks later than one of their own.
- It is a test program: players are told where they are and a hash of the world, not the paint itself. `GET /world` says the score and a hash of the tiles.

## Who did it before

That several servers have the same game and exchange what their players do is not new. Cronin, Filstrup, Kurc and Jamin describe servers that mirror each other for games, and how to keep them the same ([NetGames 2002](https://doi.org/10.1145/566500.566510)). Chen, Wu, Delap, Knutsson, Lu and Amza move parts of a world to other servers while the game runs, without the players noticing ([PPoPP 2005](https://doi.org/10.1145/1065944.1065982)). [MultiPaper](https://github.com/MultiPaper/MultiPaper) lets several Minecraft servers have one world, each piece of which has one server that owns it. Our tiles are owned in the same way.

What is ours is how a second server comes to be: she is a copy of the first, so she has the world already, and half of the players are hers without dialing again.
