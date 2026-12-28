<!-- SPDX-License-Identifier: Apache-2.0 -->
# Evidence

What the commands said, as they said it. The first line of a file names the command, the day and the machine. The directories are in the order in which the parts were made:

| | |
|---|---|
| `m0` | the server: can it run virtax, and does the rig pass on it |
| `m1` | a division by hand on virtax, and what happens when a step is left out |
| `m2`, `m3` | random numbers in copies of a machine, and the guest service |
| `m4` | the daemon: divisions that work, and ones that are made to fail |
| `m5` | families: newcomers, draining, watching, the first soak |
| `m6` | the model of the gate |
| `m7` | the pause, one change at a time |
| `m8` | the demo with one room |
| `m9` | one caller isolated |
| `m10` | the third soak, the disk that stops, a fresh clone |
| `m11` | groups: rooms that are never split, the demo with 16 of them, callers from outside |
| `m12` | what a review found: each test failing on the code before (`*-before.txt`) and passing after, then everything once more |
| `m13` | rooms behind one port: what it rests on, each fault with the test that found it (`*-before.txt`), callers from outside, then everything once more |
| `m14` | help for programs that want it: a command before and after, groups that stay, who moved, calling the first machine (`*-before.txt` without it), then everything once more |
| `m15` | a second server: "Run it" on it while it was blank, the pause with a pool that other servers can reach, the network between the two |
| `m16` | a Postgres that divides: before the daughter followed (`follow-before.txt`), before two faults were found (`follow-before-fixes.txt`, 84 divisions, and `clock-before.txt`), then the final code. `no-pause-first.txt` is an earlier run of `no-pause.txt`. `e2e.txt` is every test and stops at one that still expected what a daemon used to do when it came back; `hooks.txt` is that test corrected, `e2e-rest.txt` those after it |
| `m17` | one room with many watchers: with an arena that does not look whether it is a daughter (`watched-before.txt`), then as it is. `watched-4000-first.txt` failed because the test asked for all of the last five seconds, one of which had 25.7 ticks. Now the middle of ten counts. `e2e.txt` is every test on this code |
| `m18` | UDP: what virtax and boxd pass on, and what a division does to it. Nothing was built |
| `m19` | the measurements on an evening on which the server's host was busy (`*-busy-host*.txt`): the soak failed, and the pause of the old code and the new, in turn |
| `m20` | what two more reviews found: the new tests on the code before (`before*.txt`, `silent-before*.txt`), what they still found after the first repair (`first-fix.txt`, `silent-first-fix.txt`), then the final code. `e2e.txt` is every test and stops at `rooms grow`, where the test itself was wrong: it let some players leave and then counted the others' rooms. `e2e-rest.txt` has those after it. Three of them failed while the server's host was busy (a write of 0.1 s took 20), and one for the same mistake. `e2e-again.txt` and `e2e-again-2.txt` have those four until they passed. Only tests were changed between these files, not the code. `silent*.txt` need a guest service that stops answering (`UNREACHABLE=1 bash e2e/image.sh`), so they are not in `e2e.txt` |
| `m21` | the last measurements, on `amoeba-2` while its host was quiet by the rule in `e2e/quiet.py`: the pause with the older code and the final one in turn, three demos, `asked grow` three times, the soak, callers from outside. `busy.txt` has those on `amoeba` that were slow or stopped because its host was busy. [`numbers.md`](../numbers.md#every-run-on-the-final-code) lists every run |
| `m22` | Postgres and the watchers once more on `amoeba-2`, with the final code: the runs that failed, why the first watcher runs were worse (`processors.txt`, `watched-half.txt`), the older daemon and the final one in turn (`watched-amoeba.txt`), and where the watchers' silence comes from (`watched-where.txt`) |
| `m23` | one virtax cluster of two servers, and nothing of ours in it: do machines reach each other, virtax's Move under 100 callers, starts from a point on the other server, the arena on one server and on two, small packets between them |
| `m24` | 10,000 players on 16 arena machines, with nothing of ours: which packets are dropped and sent again, and who falls silent (`lost.txt`, looked at with `lost.py`) |
| `m25` | virtax 0.1.23: the upgrade, both ways there and the way back (`upgrade.txt`), the README's "Run it" word for word (`first-run.txt`), every test before the new release raised its rules (`rules10.txt`), what failed and why (`isolate-before.txt`, `hard-failed.txt`, `before-old.txt`) and the same tests after the repair (`isolate.txt`, `before.txt`, `hard.txt`), every test with rules 12 (`rules12.txt`), commands under `vx machine exec` (`exec.txt`), a division by hand and one whose program has closed connections (`by-hand.txt`, `hanging.txt`, that one with 0.1.21), and without the gate (`without-gate.txt`). The final measurements on `amoeba-2`: the pause (`pause-200.txt`, `pause-2000.txt`, and before the watchers' attempt `pause-200-plain.txt`, `pause-2000-plain.txt`), `demo.txt`, `soak.txt`, `postgres-follow.txt`, `postgres-rates.txt`, `watched.txt`, `asked-grow.txt`, callers from outside (`outside.txt`, `outside-rooms.txt`). The watchers' wait, measured before and after a change that was dropped (`watched-where.txt`, `watched-told-earlier.txt`, `watched-then.txt`) |
| `m26` | what a daughter takes with her when she goes (`lost.txt`), and a family for which that is not allowed: the command before it knew the word, and after (`kept.txt`) |
| `m27` | one world in several machines: a copy who plays on by herself, and a first repair that went by the clock (`apart.txt`), then as it is: from 1 machine to 8 with 2,000 players (`grow.txt`), with a call that breaks, a daughter who dies and one who retires (`trouble.txt`), and as it was before (`grow-before.txt`, and `busy.txt` on a server whose host was busy) |
| `m28` | what a copied Java does with its random numbers (`java.txt`) |
| `m29` | every test once more at `424e7df`: on `amoeba`, where one failed while the host was busy and 31 were not reached (`busy.txt`), then those 31 (`rest.txt`); `asked before` after its repair, and that it fails when the mother forgets one (`before.txt`); all 43 on `amoeba-2` while it was quiet, where two failed (`e2e-1452.txt`), what the two were and that they are repaired (`turn.txt`, `no-room.txt`); all 44 there again, where one failed (`e2e-1942.txt`), and why: some of the server's memory is slow at the first touch (`slow-points.txt`); the same again, where `one-port two` failed (`e2e-2055.txt`), by a fault of its own (`tie.txt`); and with that repaired, where all 44 passed (`e2e-2144.txt`) |
| `m30` | four unmodified Minecraft servers in one machine: called off at first (`called-off.txt`), why, in a small test, before and after the repair (`much.txt`). Six divisions while 24 play, by port and by name (`rounds.txt`). Worlds that are too much for one machine, divided, and one point of the same machine with virtax alone, in turn (`load.txt`). Three more divisions of such worlds on a slow disk, after which Minecraft ended its own servers (`watchdog.txt`). How slow memory is after a point, without a game and without Amoeba (`touch.txt`) |
| `m33` | how slow memory is to touch after virtax has taken a point, in the machine and in a copy, with KVM's faults and flushes a page: three runs with virtax 0.1.23 (`touch-0123.txt`) and three with 0.1.24 on the same server (`touch-0124.txt`) |
| `m34` | the same code with virtax 0.1.24, on `amoeba`: all 45 tests in one go while the host was busy, where two failed (`list.txt`), and those two alone on the quiet server, with a test that the list did not have yet, of which addresses a daughter has (`again.txt`) |

A test that failed is here too, where it found something. "The tree of milestone 7" in a first line is the code as it was when `m7` was made.
