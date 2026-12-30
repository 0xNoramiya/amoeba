<!-- SPDX-License-Identifier: Apache-2.0 -->
# Evidence

The raw outputs of tests and measurements, as the commands printed them. The first line of a file names the command, the commit, the day and the server. A few of the oldest files do not; then the commit is the one that added them.

Outputs quote messages of our programs, and some of those say "she" for a machine. They are left as printed.

- [By claim](#by-claim): from a claim to its result, command, raw output and commit
- [By folder](#by-folder): what each of `m0` to `m48` holds

## By claim

The server is `amoeba-2` with 16 processors or `amoeba` with 8. The version is that of virtax. "Commit" is the code that was measured, or, where the file does not say, the commit that brought it. The hashes in files from before 26 December 2026 were changed once: [old and new](commits.md). Runs that failed are listed [in the evaluation](../evaluation.md#runs-that-failed) and, with all others, [in the notebook](../numbers.md).

### Connections are kept

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| A division keeps every connection | 1,000 divisions in four families, 800 callers at a time that dial again every 1 to 3 s: 0 of 726,918 connections lost, hung or with a wrong answer | `python3 e2e/soak.py 1000` | [`m42/soak.txt`](m42/soak.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269) | `amoeba-2`, 0.1.24 |
| A connection outlives several divisions, and a busy game gains from them: no player is cut off, and it goes from less than half of its rate to all of it | 13.5, 12.9 and 14.7 ticks a second in one machine; 30.1, 30.0 and 30.1 in eight | `python3 demo/demo.py 2000 16` | [`m42/demo-1.txt`](m42/demo-1.txt), [`m42/demo-2.txt`](m42/demo-2.txt), [`m42/demo-3.txt`](m42/demo-3.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269) | `amoeba-2`, 0.1.24 |
| It holds under faults: loss, a killed daemon, a disk that stops, a virtax that does not answer | 54 of 54 tests pass on 29 December, 53 of 54 on the 30th, when a newcomer waited 2.5 s at a gate and 2 is the limit | `bash e2e/all.sh` | [`m42/list-3.txt`](m42/list-3.txt), [`m45/list.txt`](m45/list.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269), [`03af078`](https://github.com/0xNoramiya/amoeba/commit/03af078) | `amoeba-2`, 0.1.24 |
| It holds for callers from another network | 100 callers, three divisions, 0 lost, the same sequence numbers at both ends | `python3 e2e/outside.py 100` | [`m25/outside.txt`](m25/outside.txt) | [`96ef236`](https://github.com/0xNoramiya/amoeba/commit/96ef236) | `amoeba-2`, 0.1.23 |
| Callers of a member that is hibernated by hand keep their connections | 320 players, 0 lost | `python3 e2e/asked.py hibernated` | [`m42/hibernated.txt`](m42/hibernated.txt), [`m42/hibernated-130.txt`](m42/hibernated-130.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269) | `amoeba-2`, 0.1.24 |

### It can be repeated

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| "Run it" in the README leads from an empty server to a divided machine and back | all five blocks, word for word, in four and a half minutes | `bash <(bash e2e/first-run.sh 4 5)` prints and runs blocks 4 and 5 | [`m45/first-run.txt`](m45/first-run.txt) | [`03af078`](https://github.com/0xNoramiya/amoeba/commit/03af078) | `amoeba`, 0.1.24 |

### The pause

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| Callers that move receive nothing for 405 ms at p50 and 464 at worst | those that stay 50 and 84, with nothing dividing 15 and 35 | `python3 e2e/pause.py 20` | [`m42/pause.txt`](m42/pause.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269) | `amoeba-2`, 0.1.24 |
| The gate is shut for 390 ms at p50, 436 at worst | 20 divisions, each step with its time | `python3 e2e/pause.py 20` | [`m44/steps.txt`](m44/steps.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269) | `amoeba-2`, 0.1.24 |
| With four divisions at a time it is 567 ms at p50 and 1,020 at worst | 1,000 divisions, none called off | `python3 e2e/soak.py 1000` | [`m44/gates.txt`](m44/gates.txt) | [`e1f7269`](https://github.com/0xNoramiya/amoeba/commit/e1f7269) | `amoeba-2`, 0.1.24 |
| With 2,000 callers connected it is longer | silence of those that move 939 ms at p50, 1,258 at worst | `python3 e2e/pause.py 6 2000` | [`m25/pause-2000.txt`](m25/pause-2000.txt) | [`96ef236`](https://github.com/0xNoramiya/amoeba/commit/96ef236) | `amoeba-2`, 0.1.23 |
| virtax's Move is quicker | 164 ms at p50, 238 at p99, 100 callers, 20 Moves between two servers | `python3 e2e/servers.py move 20 100` | [`m23/move.txt`](m23/move.txt) | [`d4730d6`](https://github.com/0xNoramiya/amoeba/commit/d4730d6) | both, 0.1.21 |

### Why each step is there

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| Without the gate, all 30 connections that move and exchange data are lost | six runs of six | `python3 e2e/by-hand.py --skip gate` | [`m1/without-gate.txt`](m1/without-gate.txt), [`m25/without-gate.txt`](m25/without-gate.txt) | [`96ef236`](https://github.com/0xNoramiya/amoeba/commit/96ef236) | `amoeba`, 0.1.21 and 0.1.23 |
| Without the family address or the ARP rule in the daughter, all 40 that move are lost | one run each | `python3 e2e/by-hand.py --skip address` | [`m1/without-address.txt`](m1/without-address.txt), [`m1/without-arp.txt`](m1/without-arp.txt) | [`e1cae60`](https://github.com/0xNoramiya/amoeba/commit/e1cae60) | `amoeba`, 0.1.21 |
| Without the reap, copies of silent connections stay | 10 in each half | `python3 e2e/by-hand.py --skip reap` | [`m1/without-reap.txt`](m1/without-reap.txt) | [`e1cae60`](https://github.com/0xNoramiya/amoeba/commit/e1cae60) | `amoeba`, 0.1.21 |
| In the model the gate is enough, and without it, or without its half towards the callers, the invariant breaks | 195,777 states without a violation; a violation in both other cases | `make model` | [`m14/model.txt`](m14/model.txt), [`m6/model.txt`](m6/model.txt) | [`b39de82`](https://github.com/0xNoramiya/amoeba/commit/b39de82) | `amoeba` |
| The eBPF programs decide as the design says | every case passes | `make decide` | [`m20/decide.txt`](m20/decide.txt) | [`296d5e7`](https://github.com/0xNoramiya/amoeba/commit/296d5e7) | `amoeba` |

### Groups behind one port

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| Either half can complete the other's handshake | the same sequence number from both, recorded at the taps | `python3 demo/scenes.py secret` | [`m37/scenes.txt`](m37/scenes.txt) | [`1c94634`](https://github.com/0xNoramiya/amoeba/commit/1c94634) | `amoeba-2`, 0.1.24 |
| Two machines from one snapshot accept each other's SYN cookies | in both directions | `python3 e2e/one-port.py two` | [`m13/two.txt`](m13/two.txt) | [`7dd5950`](https://github.com/0xNoramiya/amoeba/commit/7dd5950) | `amoeba`, 0.1.21 |
| No room is split, with players from another network | 320 players, 16 rooms, 0 lost | `python3 e2e/outside.py rooms` | [`m25/outside-rooms.txt`](m25/outside-rooms.txt) | [`96ef236`](https://github.com/0xNoramiya/amoeba/commit/96ef236) | `amoeba-2`, 0.1.23 |

### The copy is safe to run

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| Without help, both halves draw the same random numbers. With it, OpenSSL and BoringSSL do not | 130 of 130 the same in a warm Node, then 0 of 130. `Math.random` stays the same, and most of the UUIDs, which Node makes in advance | `python3 e2e/twins.py` | [`m12/twins.txt`](m12/twins.txt), [`m12/twins-service.txt`](m12/twins-service.txt) | [`8367e1e`](https://github.com/0xNoramiya/amoeba/commit/8367e1e) | `amoeba`, 0.1.21 |
| In Java, `SecureRandom.getInstance("DRBG")` is not repaired | both halves draw the same | `python3 e2e/java.py` | [`m28/java.txt`](m28/java.txt) | [`9be9f16`](https://github.com/0xNoramiya/amoeba/commit/9be9f16) | `amoeba`, 0.1.23 |
| An isolated caller keeps its connection and reaches no other machine | every check passes | `python3 e2e/isolate.py` | [`m25/isolate.txt`](m25/isolate.txt) | [`ed1d7f1`](https://github.com/0xNoramiya/amoeba/commit/ed1d7f1) | `amoeba`, 0.1.23 |

### Other programs

| Claim | Result | Command | Raw output | Commit | Measured on |
|---|---|---|---|---|---|
| Postgres: the second half follows as a read-only copy | 48 divisions, 0 lost, the same rows | `python3 e2e/postgres.py follow` | [`m25/postgres-follow.txt`](m25/postgres-follow.txt) | [`96ef236`](https://github.com/0xNoramiya/amoeba/commit/96ef236) | `amoeba-2`, 0.1.23 |
| 4,000 watchers of one room | 9 runs, one of which failed by 0.1 ticks a second | `python3 e2e/watched.py 50 4000 3` | [`m34/watched-0124.txt`](m34/watched-0124.txt) | [`d50115c`](https://github.com/0xNoramiya/amoeba/commit/d50115c) | `amoeba-2`, 0.1.24 |
| One world in several machines | 18.2 ticks a second in one machine, 29.9 in two, the middle one of three runs | `python3 e2e/one_world.py grow` | [`m27/grow.txt`](m27/grow.txt) | [`ad6a584`](https://github.com/0xNoramiya/amoeba/commit/ad6a584) | `amoeba-2`, 0.1.23 |
| Minecraft, not modified | 6 divisions while 24 play, 0 cut off | `python3 e2e/minecraft.py ports` | [`m30/rounds.txt`](m30/rounds.txt) | [`4421629`](https://github.com/0xNoramiya/amoeba/commit/4421629) | `amoeba-2`, 0.1.23 |
| Minecraft on a slow disk: all four servers ended themselves and 24 players were cut off | four runs of four | `python3 e2e/minecraft.py ports 6 1200` | [`m30/watchdog.txt`](m30/watchdog.txt), [`m35/ended.txt`](m35/ended.txt) | [`10bf584`](https://github.com/0xNoramiya/amoeba/commit/10bf584) | `amoeba-2`, 0.1.23 and 0.1.24 |
| Amoeba now refuses when the disk is too slow | the program goes on, nothing is divided | `python3 e2e/disk.py slow` | [`m35/disk.txt`](m35/disk.txt), [`m35/minecraft.txt`](m35/minecraft.txt) | [`d942b46`](https://github.com/0xNoramiya/amoeba/commit/d942b46) | `amoeba`, 0.1.24 |

## By folder

In the order in which the parts were made. `*-before.txt` is a test on the code before a repair, which it fails; the file without the suffix is the same test after it. Tests that failed are kept where they found something. "The tree of milestone 7" in a first line is the code as it was when `m7` was made.

| Folder | What it holds |
|---|---|
| `m0` | The server: whether it can run virtax, and whether the rig passes on it |
| `m1` | A division by hand on virtax, and what happens when a step is left out |
| `m2`, `m3` | Random numbers in copies of a machine, and the guest service |
| `m4` | The daemon: divisions that succeed, and some that are made to fail |
| `m5` | Families: newcomers, draining, watching, the first soak |
| `m6` | The model of the gate |
| `m7` | The pause, one change at a time |
| `m8` | The demo with one room |
| `m9` | One caller isolated |
| `m10` | The third soak, the disk that stops, a fresh clone |
| `m11` | Groups: rooms that are never split, the demo with 16 of them, callers from outside |
| `m12` | What a review found: each test failing on the code before (`*-before.txt`) and passing after, then everything once more |
| `m13` | Rooms behind one port: what it rests on, each fault with the test that found it (`*-before.txt`), callers from outside, then everything once more |
| `m14` | Help for programs that want it: a command before and after, groups that stay, who moved, calling the first machine (`*-before.txt` without it), then everything once more |
| `m15` | A second server: "Run it" on it while it was blank, the pause with a pool that other servers can reach, the network between the two |
| `m16` | A Postgres that divides: before the daughter followed (`follow-before.txt`), before two faults were found (`follow-before-fixes.txt`, 84 divisions, and `clock-before.txt`), then the final code. `no-pause-first.txt` is an earlier run of `no-pause.txt`. `e2e.txt` is every test and stops at one that still expected what a daemon used to do when it came back; `hooks.txt` is that test corrected, `e2e-rest.txt` those after it |
| `m17` | One room with many watchers: with an arena that does not check whether it is a daughter (`watched-before.txt`), then as it is. `watched-4000-first.txt` failed because the test asked for all of the last five seconds, one of which had 25.7 ticks. Now the median of ten counts. `e2e.txt` is every test on this code |
| `m18` | UDP: what virtax and boxd pass on, and what a division does to it. Nothing was built |
| `m19` | The measurements on an evening on which the server's host was busy (`*-busy-host*.txt`): the soak failed, and the pause of the old code and the new, in turn |
| `m20` | What two more reviews found: the new tests on the code before (`before*.txt`, `silent-before*.txt`), what they still found after the first repair (`first-fix.txt`, `silent-first-fix.txt`), then the final code. `e2e.txt` is every test and stops at `rooms grow`, where the test itself was wrong: it let some players leave and then counted the others' rooms. `e2e-rest.txt` has those after it. Three of them failed while the server's host was busy (a write of 0.1 s took 20), and one for the same mistake. `e2e-again.txt` and `e2e-again-2.txt` have those four until they passed. Only tests were changed between these files, not the code. `silent*.txt` need a guest service that stops answering (`UNREACHABLE=1 bash e2e/image.sh`), so they are not in `e2e.txt` |
| `m21` | The last measurements for v0.2.0, on `amoeba-2` while its host was quiet by the rule in `e2e/quiet.py`: the pause with the older code and the final one in turn, three demos, `asked grow` three times, the soak, callers from outside. `busy.txt` has those on `amoeba` that were slow or stopped because its host was busy. The [notebook](../numbers.md) lists every run |
| `m22` | Postgres and the watchers once more on `amoeba-2`, with the final code of that day: the runs that failed, why the first watcher runs were worse (`processors.txt`, `watched-half.txt`), the older daemon and the final one in turn (`watched-amoeba.txt`), and where the watchers' silence comes from (`watched-where.txt`) |
| `m23` | One virtax cluster of two servers, without Amoeba: whether machines reach each other, virtax's Move under 100 callers, starts from a point on the other server, the arena on one server and on two, small packets between them |
| `m24` | 10,000 players on 16 arena machines, without Amoeba: which packets are dropped and sent again, and who receives nothing (`lost.txt`, examined with `lost.py`) |
| `m25` | virtax 0.1.23: the upgrade, both ways there and the way back (`upgrade.txt`), the README's "Run it" word for word (`first-run.txt`), every test before the new release raised its rules (`rules10.txt`), what failed and why (`isolate-before.txt`, `hard-failed.txt`, `before-old.txt`) and the same tests after the repair (`isolate.txt`, `before.txt`, `hard.txt`), every test with rules 12 (`rules12.txt`), commands under `vx machine exec` (`exec.txt`), a division by hand and one whose program has closed connections (`by-hand.txt`, `hanging.txt`, that one with 0.1.21), and without the gate (`without-gate.txt`). The final measurements on `amoeba-2`: the pause (`pause-200.txt`, `pause-2000.txt`, and before the watchers' attempt `pause-200-plain.txt`, `pause-2000-plain.txt`), `demo.txt`, `soak.txt`, `postgres-follow.txt`, `postgres-rates.txt`, `watched.txt`, `asked-grow.txt`, callers from outside (`outside.txt`, `outside-rooms.txt`). The watchers' wait, measured before and after a change that was dropped (`watched-where.txt`, `watched-told-earlier.txt`, `watched-then.txt`) |
| `m26` | What is lost with a daughter that is removed (`lost.txt`), and a family for which that is not allowed: before the option existed, and after (`kept.txt`) |
| `m27` | One world in several machines: a copy that plays on by itself, and a first repair that went by the clock (`apart.txt`), then as it is: from 1 machine to 8 with 2,000 players (`grow.txt`), with a call that breaks, a daughter that dies and one that retires (`trouble.txt`), and as it was before (`grow-before.txt`, and `busy.txt` on a server whose host was busy) |
| `m28` | What a copied Java does with its random numbers (`java.txt`) |
| `m29` | Every test once more at `424e7df`: on `amoeba`, where one failed while the host was busy and 31 were not reached (`busy.txt`), then those 31 (`rest.txt`); `asked before` after its repair, and that it fails when the mother forgets one (`before.txt`); all 43 on `amoeba-2` while it was quiet, where two failed (`e2e-1452.txt`), what the two were and that they are repaired (`turn.txt`, `no-room.txt`); all 44 there again, where one failed (`e2e-1942.txt`), and why: some of the server's memory is slow at the first touch (`slow-points.txt`); the same again, where `one-port two` failed (`e2e-2055.txt`), by a fault of its own (`tie.txt`); and with that repaired, where all 44 passed (`e2e-2144.txt`) |
| `m30` | Four unmodified Minecraft servers in one machine: called off at first (`called-off.txt`), why, in a small test, before and after the repair (`much.txt`). Six divisions while 24 play, by port and by name (`rounds.txt`). Worlds that are too much for one machine, divided, and one point of the same machine with virtax alone, in turn (`load.txt`). Three more divisions of such worlds on a slow disk, after which Minecraft ended its own servers (`watchdog.txt`). How slow memory is after a point, without a game and without Amoeba (`touch.txt`) |
| `m31` | A third command, which runs in the mother as soon as it is copied: how long one world stands still with it and without it, 48 runs in turn (`world-waits.txt`), and the same for the writers of Postgres (`postgres-waits.txt`). What virtax's points waited for that day (`points.txt`). The command where it does harm, and where not (`captured.txt`). The demo from one to eight without it in the code, with it and not asked for, and asked for (`demo.txt`) |
| `m32` | How long newcomers wait that dial behind a gate and belong to the daughter (`late.txt`): the daemon as it was, a first repair that was wrong, and as it is, on `amoeba`; then as it was and as it is in turn, three times each, on `amoeba-2` while it was quiet |
| `m33` | How slow memory is to touch after virtax has taken a point, in the machine and in a copy, with KVM's faults and flushes a page: three runs with virtax 0.1.23 (`touch-0123.txt`) and three with 0.1.24 on the same server (`touch-0124.txt`), and the same on the other server (`touch-0123-second.txt`, `touch-0124-second.txt`) |
| `m34` | The same code with virtax 0.1.24, on `amoeba`: all 45 tests in one go while the host was busy, where two failed (`list.txt`), and those two alone on the quiet server, with a test that the list did not have yet, of which addresses a daughter has (`again.txt`). The way back to 0.1.23 and forth again, for real, after which `asked grow` failed once (`way-back.txt`). What an upgrade needs beside the list, without the 1,000 divisions, for which that server was never quiet long enough (`rest.txt`). Overloaded Minecraft worlds and 4,000 watchers with 0.1.23 and then with 0.1.24 on `amoeba-2`, every run (`minecraft-0123.txt`, `minecraft-0124.txt`, `watched-0123.txt`, `watched-0124.txt`) |
| `m35` | The check of the disk before a division. A test in which a slow disk makes a program end itself, with the daemon as it was (`before.txt`) and with the one that checks (`disk.txt`). Four Minecraft servers that ended themselves with virtax 0.1.24 too, 28 December (`ended.txt`), and the same worlds with the daemon that checks (`minecraft.txt`). Why a slow disk makes programs stand still for longer, and what fewer points would change (`cause.txt`). A program with less patience than the default limit asks for: it ended itself with the new daemon too, and what its operator has to set (`patience.txt`) |
| `m36` | virtax 0.1.24 on `amoeba-2`, for the version after v0.3.0: 1,000 divisions, 20 pauses and three demos at 130152f (`first-soak.txt`, `first-pause.txt`, `first-demo-1.txt` to `first-demo-3.txt`), and again at 8330936, the code of v0.4.0 (`soak.txt`, `pause.txt`, `demo-1.txt` to `demo-3.txt`). The whole list at 7921947 on a quiet server, where 2 of 52 tests failed (`list-failed.txt`). Why the first of them did: virtax can leave a machine alone for a while, and our daemon took that for a slow disk (`waits.txt`). Why the second did: the test's own program stood still, in a machine whose memory nothing had used yet (`late.txt`). And the whole list with both repaired, in which all 53 pass in one run, at 8330936 (`list.txt`) |
| `m37` | What the demo can show, each run once from the tag v0.4.0 on `amoeba-2` with virtax 0.1.24: `make demo`, one world in four machines, a Postgres that divides twice, and four of the scenes of `demo/scenes.py` |
| `m38` | Four Minecraft worlds whose servers have 768 or 384 MiB of heap, three times each in turn, on `amoeba-2` with v0.4.0 and virtax 0.1.24. **Two of the six failed**, both with 384. And what virtax does alone with a machine that works on much memory (`alone.txt`) |
| `m39` | A member that is paused or hibernated by hand, on `amoeba` with virtax 0.1.24, on 28 December. With v0.4.0 a daughter that hibernates **loses its 160 players**, and the family falls apart when the first machine does (`hibernated-before.txt`). The three steps of the repair, each with the run that showed what was still missing (`hibernated-between.txt`, `hibernated.txt`), the same with a pause (`paused.txt`), the other tests of ports whose groups are named in the request (`rest.txt`), `asked late` with both daemons in turn (`late.txt`), and which packet it is that a caller now and then gets too late (`old-packet.txt`). The whole list with the repair, where 2 of 53 failed (`list-failed.txt`), and why (`two-of-53.txt`) |
| `m40` | virtax 0.1.25 on `amoeba`, on 28 December, with code that was not released. **A pause puts a member's clock behind**, and 49 newcomers were served a minute late (`paused-before.txt`), the same test with the repair (`paused.txt`) and with v0.4.0 (`paused-v040.txt`), the other tests of clocks with rules 12 (`clocks.txt`) and 13 (`clocks-rules13.txt`). How many members fit, with 0.1.24 and with both rules (`fits.txt`), and that a refusal comes before the gate is shut (`room.txt`), which it did not at first (`fits-before.txt`), nor when the mother wrote more in the meantime (`room-later.txt`). A program with 8 GiB (`much.txt`). `touch.py` and `pause.py` beside 0.1.24 (`times.txt`). What is repeated before an upgrade: the whole list, in which **5 of 57 tests failed** (`list.txt`), the rest (`rest.txt`), the tests with a silent guest service (`silent.txt`), and the way back to 0.1.24 and forth again (`way-back.txt`). What becomes of a command under `vx machine exec` (`command.txt`). **A point that was left over** when a division was given up, before the repair and with it (`left-over.txt`, `left-over-2.txt`), and what the repair touches (`after-left-over.txt`). How fast the disk took the memory of machines with 7 GB and more, on 0.1.24 and 0.1.25 (`much-disk.txt`) |
| `m41` | The whole list twice on `amoeba-2` with virtax 0.1.24, on 29 December, when its disk was slow now and then: with v0.4.0, where **2 of 53 tests failed** (`list-v040.txt`), and with the branch `v041`, where **1 of 54** did (`list-v041.txt`) |
| `m42` | The runs for v0.4.1 on `amoeba-2` with virtax 0.1.24, from 29 December on: how fast its disk was before them, and what we know of why (`disk.txt`), the whole list with five that failed (`list-1.txt`) and with 22 (`list-2.txt`), both by faults of the tests or a disk that stood still, and the one in which all 54 pass (`list-3.txt`). After it, with the same code: both tests with a member that hibernates (`hibernated.txt`, `hibernated-130.txt`), 1,000 divisions (`soak.txt`), 20 pauses (`pause.txt`) and three demos (`demo-1.txt` to `demo-3.txt`). And a test whose division is refused, which waited for ever and now ends (`refused.txt`) |
| `m43` | That the code was only formatted, not changed, on 30 December: the comparison (`same.py`) and what it printed (`same.txt`), and the same for the comments that were rewritten after it (`same-comments.txt`) |
| `m44` | What the figures need and `m42` does not have, from the daemon's journal and the demo's own records: the gate times of the soak (`gates.txt`, 987 of 1,000, the first 13 are missing), the steps of the 20 pauses (`steps.txt`), and the ticks of three demos second by second, of v0.4.0 (`ticks-1.txt` to `ticks-3.txt`) |
| `m45` | After the sources were reformatted and the documents rewritten, on 30 December, with virtax 0.1.24: the README's "Run it" word for word from an empty server, with what went wrong in three tries before (`first-run.txt`), the whole list, in which **1 of 54 tests failed** because virtax waited 1.9 s for its pool file (`list.txt`), and that test three times more (`grow.txt`). Three visits to the live site (`site.txt`) |
| `m48` | Death at [every step of a division](../deaths.md), on `amoeba` with virtax 0.1.26, on 30 December. The full run with the repaired daemon, 737 deaths: `daemon.txt`, `command.txt`, `daughter.txt`, `both.txt`, `late.txt`. **Seven of its rounds failed, by a fault of the test.** At the end of `daughter.txt` and `both.txt` are the last steps again with the test corrected. The runs before the repairs, **in which rounds fail**: `before.txt`, `late-before.txt`, `before-open.txt`, and between the repairs `repairs.txt`. A daemon that dies eight times in a row, before the repair, **where it stays dead**, and after it (`often.txt`) |
