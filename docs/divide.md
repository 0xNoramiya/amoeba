<!-- SPDX-License-Identifier: Apache-2.0 -->
# Manual

`fork(2)` defines what a child process inherits, and programs have relied on those rules for decades. For a machine that is copied while it runs, no such rules are written down. This manual states the ones that Amoeba keeps.

The terms (mother, daughter, family, member, caller, gate, point, stray) are in the [table of terms](README.md#terms). How a division works is in [Design](design.md), and what does not work in [Limits](limits.md). Messages are quoted as they are printed.

## Name

amoeba: divide a running virtax machine in two without closing its TCP connections

## Synopsis

    amoeba adopt MACHINE --port PORT... --group PORTS... --pin PORTS...
    amoeba adopt MACHINE --port PORT... --group-by PATTERN --pin-name NAME...
    amoeba adopt MACHINE ... --net NET --stateful --written-within SECONDS
    amoeba divide MACHINE [--written-within SECONDS]
    amoeba watch MACHINE [--above PERCENT] [--below PERCENT] [--for SECONDS] [--at-most N] [--written-within SECONDS]
    amoeba watch MACHINE --off
    amoeba retire MACHINE [--drain] [--lose-state]
    amoeba isolate MACHINE --caller ADDRESS:PORT [--swap FILE]
    amoeba family [MACHINE]
    amoeba serve

## Description

`amoeba divide` creates a machine by copying the one that is named. The copy is the *daughter*, the original is the *mother*. They run in separate memory and on separate disks. At the moment of the copy both have the same content. What one writes afterwards the other does not see.

Both halves also hold every TCP connection of the mother. A connection has one remote end, so only one half can keep it. `divide` decides for each connection which half that is, and ensures that

- neither end of a connection has to reconnect, or can detect anything but a pause;
- everything that was acknowledged to one end was received by the half that keeps the connection;
- the other half's copy is closed with a reset, as if the caller had disconnected.

The *callers* are the connections to the *family address* on the ports named with `adopt`. The family address is the address of the first machine, and all its descendants hold it too. Half of the callers move to the daughter, with `isolate` one of them. Everything else stays with the mother.

The steps are in [The course of a division](design.md#the-course-of-a-division), and the reason for each in [Why each step is needed](design.md#why-each-step-is-needed). Which member receives a packet is in [What becomes of a packet](design.md#what-becomes-of-a-packet). That the first two properties hold is the subject of [The invariant and the model](design.md#the-invariant-and-the-model).

## Commands

All commands but `serve` send an order to the daemon and print its answer. `--json` prints the answer as JSON. `--socket PATH` names the daemon's socket if it is not `/run/amoeba/amoeba.sock`.

### adopt

Makes a running machine the first of a family. The machine needs our guest service (`vx machine create --service amoeba`). Nothing in it is changed, except with `--group-by`, which [changes two settings of its kernel](group-by.md#what-adopt-changes-in-the-machine).

| Option | Meaning |
|---|---|
| `--port PORT` | Each connection at this port is independent. In a division every second one moves. Connections that are being opened or closed stay with the mother. Required unless `--group` is given |
| `--group PORTS` | Connections that belong together: `7000` is a group, `7000,7001` is one group at two ports, `7000-7007` is eight groups, one at each port. See [Groups](#groups) |
| `--group-by PATTERN` | Groups at the `--port` ports, named in the caller's first request. See [Groups that are asked for](#groups-that-are-asked-for) |
| `--pin PORTS` | A group as with `--group` that stays with the first machine in every division |
| `--pin-name NAME` | The same for a group that `--group-by` finds |
| `--net NET` | The net that callers arrive on, if the machine has several |
| `--stateful` | The machine keeps state that must not be lost. See [A family that keeps something](#a-family-that-keeps-something) |
| `--written-within SECONDS` | Refuse a division if virtax would take longer than this to write the machine's memory. Default 10. See [When the disk is slow](#when-the-disk-is-slow) |

All options but `--group-by`, `--net`, `--stateful` and `--written-within` can be repeated. A port may be named only once, and a family has at most 1,024 ports.

### divide

Divides one member of a family. `--written-within` replaces the family's limit for this one division. A family has at most 32 members.

### watch

Divides the members of a family automatically when they are busy, and retires daughters when there is little to do. `MACHINE` may be any member.

| Option | Default | Meaning |
|---|---|---|
| `--above` | 85% | Divide a member that uses more than this of its processors |
| `--below` | 30% | Retire a daughter when the others could do all the work and stay below this. It has to be less than `--above` |
| `--for` | 5 s | How long the condition has to hold |
| `--at-most` | 8 | Maximum number of members, up to 32 |
| `--written-within` | | Replaces the family's limit from now on |
| `--off` | | Stop watching |

A division that `watch` started and that failed, for whatever reason, is tried again after 30 seconds, then after 1, 2, 4 and 8 minutes, and from then on every 16. A division that succeeds, or another `amoeba watch`, resets this.

### retire

Removes a daughter that has no callers. With `--drain` the daughter gets no newcomers, except to the groups it still has, and is removed when its last caller has left. `--lose-state` is needed in a family adopted with `--stateful`. Applied to a first machine without daughters, `retire` releases it from Amoeba.

### isolate

Moves one caller to a daughter of its own that can reach no other machine, and records its traffic. See [isolate](isolate.md).

### family

Shows all families, or the one that a machine belongs to, and with `--json` the daemon's counters.

### serve

Runs the daemon, as root, on the worker that has the machines. `amoeba serve --help` lists its paths.

## Groups

A *group* is a set of connections that must stay on one member together, such as the players of one game room. A division moves a group whole or not at all, with the connections that are just being opened or closed. Newcomers to a group are sent to the member that has it.

**How groups are shared out.** The daemon takes the groups in order of size, largest first, and gives each to the half that has fewer callers so far. The result is close to half, but not always the best possible: groups of 3, 3, 2, 2 and 2 callers give 7 and 5, although 6 and 6 would be possible. A *pinned* group stays with the first machine whichever member divides, and newcomers go there however many callers the first machine has. Its callers count towards the first machine's half when the others are shared out. Pinning is for what may exist only once: a room that all players write to, or the port for the writers of a database.

**Why a group is a port.** A newcomer has to be assigned by its first packet, and that contains only its address and the port. The room it wants is named later, when the connection exists and cannot be led elsewhere any more. So a server with many rooms behind one port has three options:

- Give each room a port of its own, and name the ports with `--group`.
- Name the whole port as one group. A machine that has nothing else cannot be divided.
- Let Amoeba read the first request, with [`--group-by`](#groups-that-are-asked-for).

**During and after a division:**

- Newcomers to a group wait while the daemon decides which groups move. If their group moves, they wait until the gate opens.
- A daughter that is leaving (`retire --drain`, or a watched family that shrinks) keeps its groups and receives their newcomers, since the rest of the group is there. Once a group is empty, it goes to the member with the fewest callers, which has it [as it was at a division](#a-family-that-keeps-something). The daughter leaves when it has no group left.
- If a daughter dies, the callers in its groups are cut off, like all its callers. The next newcomer to a `--group` group finds it at the first machine. A group named by `--group-by` is then new, and goes to the member with the fewest callers.
- `isolate` takes one caller out of a group. The others stay together.
- The program in each half remembers the connections of every group. In the half that does not have a group, all connections of that group are reset.

`e2e/rooms.py` tries groups with a game that has eight rooms. In each tick it tells every player how many are in the room ([`m11/`](evidence/m11/)).

### Groups that are asked for

With `--group-by` the name of the group is taken from the first data that a caller sends:

    amoeba adopt MACHINE --port 7000 --group-by 'GET /room/([^ /?]+)' --pin-name lobby

`PATTERN` is a regular expression with exactly one pair of parentheses, matched from the caller's first byte. What the parentheses match is the name. Here all callers that request `/room/7` form one group, whichever `--port` they use. How a connection can begin at one member and go on at another is described in [Rooms behind one port](group-by.md).

| | |
|---|---|
| **The program must listen already** | `adopt` fails and changes nothing if no program listens at one of the ports |
| **The caller must send first, unencrypted** | SSH servers send first. TLS hides the request |
| **One group per connection** | Only the first request counts. This does not work behind a proxy that sends requests for several rooms through one connection |
| **The pattern must see the end of the name** | for instance the space after it, or the caller must close its side |
| **The name must come soon** | within the first 8 KB and within 30 seconds of the first byte. Otherwise the caller is refused. A caller that sends nothing for one to two minutes after its handshake is refused too |
| **No name** | A caller whose request does not match belongs to the first machine and stays there |
| **Callers from before `adopt`** | have no known group and stay with the first machine. So adopt before they connect |
| **Two kernel settings** | `adopt` sets `tcp_syncookies=2` and `tcp_max_tw_buckets=0` in the machine. `retire` of the first machine restores both |

A program that is restarted in a new network namespace has neither setting. `adopt` refuses a machine that belongs to a family, so the daughters have to be retired first, then the first machine, and then it can be adopted again.

## What the daughter inherits

### The daughter differs from the mother in the following ways

- It has a virtax id, a name in the cluster and an address of its own. It also holds the family address, on `lo`, and does not answer ARP requests for it.
- Commands that an operator runs in the mother with `vx machine exec`, terminals included, continue in the mother, where the operator is connected. The daughter has them too, until one of them prints something. Then all of them end in the daughter, also those that print nothing. A command that was detached from its terminal (`setsid`) continues in both. This is virtax's doing, [measured with 0.1.25](evidence/m40/command.txt):
  - A command that printed a word every second took the silent ones with it within 0.2 s of the division. One that printed its first word after 17 s did so then.
  - Five that never printed anything were still there after a minute, whatever their input was.
  - With [0.1.21](evidence/m9/exec.txt), [0.1.23](evidence/m25/exec.txt) and 0.1.24 we only tried it with a command that prints, and there all ended at once too.
- It has the connections that moved, and the mother has those that stayed. To the program in each half, the other half's callers have disconnected.
- Connections that the mother opened itself, to a database for instance, stay with the mother. The daughter's copies are reset, and its program has to connect again.
- Its kernel's random numbers are new, and its clock is right. virtax does both. virtax also sets the mother's wall clock whenever the mother resumes after a pause, which is twice in a division, and that can set it [back a little](virtax-notes.md#a-clock-that-goes-back).
- OpenSSL 3 draws from a new seed in every process, and so does BoringSSL, which marks its state with `MADV_WIPEONFORK`. After a `fork(2)` such libraries notice a new process id or a wiped page. A copied machine keeps its process ids and wipes no page, so our guest service renews these generators in the daughter.
- `getrandom` in glibc 2.41 and later produces numbers without a system call, from memory that the kernel may drop at any time (`MAP_DROPPABLE`). It checks each time whether the kernel has a new seed, and a daughter's kernel has. So the guest service leaves that memory alone. Until the new seed is there both halves can draw the same: two of four programs had the first number in common, within 8 ms, and the more than 3,000 after it were different ([`much.txt`](evidence/m30/much.txt)).
- `/run/amoeba/born` says that the machine is a daughter. More is there for programs that need it: [Help for programs that want it](#help-for-programs-that-want-it).

### The daughter does not differ in

- Everything else. Processes and their ids, threads, open files and their offsets, locks, mounts, pipes, and connections inside the machine: each half has all of them, and they are separate from then on.
- What virtax lets the mother reach. The daughter gets the same egress rules. virtax itself would let a copy reach everything outside.
- Secrets that virtax gives the mother. The daughter has them too, and gets the new value when one is changed. An isolated daughter does not.
- Listening sockets. Both halves accept. Newcomers go to the member with the fewest callers, and newcomers to a group to the member that has it.
- Timers, consumers of queues, cron jobs. What the mother did on its own account both halves do from then on.
- Random numbers that a program produced before the copy and has not used yet, and generators that it seeded once in its own code. Node keeps 128 UUIDs ready, and both halves hand out the same ones. `Math.random` continues with the same sequence in both. For Java see [below](#what-java-draws).
- Generators that the guest service does not find. It searches memory that belongs to one process alone and to no file, and finds OpenSSL 3's generators and pages marked with `MADV_WIPEONFORK`. A generator in memory that processes share, or one of another library, continues with the same sequence in both.

### What Java draws

A program drew from each of Java's generators every millisecond while its machine was divided. The 2,161 rounds that both halves drew afterwards were compared (`e2e/java.py`, Java 25, [`m28/java.txt`](evidence/m28/java.txt)). Java was not changed or configured for this.

| | In both halves |
|---|---|
| `new SecureRandom()`, `UUID.randomUUID()` | all different |
| `SecureRandom.getInstance("SHA1PRNG")` and `("DRBG")` | **all the same** |
| `new Random()`, `ThreadLocalRandom`, `Math.random()`, `RandomGenerator.getDefault()` | all the same |

`new SecureRandom()` on Linux reads from the kernel, whose generator is new in the daughter. It reads ahead, but discards what is older than 100 ms by the clock. The daughter's clock has advanced by more than that when it starts: 254 ms in this run, and 137 to 1,159 in 27 others ([`m27/apart.txt`](evidence/m27/apart.txt)). On a server that makes the copy in less than 100 ms the first numbers could be the same, and the margin is small.

`SHA1PRNG` and `DRBG` are seeded once, in the program's own memory, and our search does not know them. A server that creates keys or tokens with one of them should use `new SecureRandom()`. Or it can mix in new bytes with `setSeed` as soon as it finds `/run/amoeba/born`, which exists before any caller is served. We have not tried that second way.

## Errors

When `divide` fails, all callers stay with the mother. If the gate was shut already, the division is called off: no packet of the moving connections has reached either end since then, so the mother continues with all of them and receives what the callers sent meanwhile. If the daemon cannot open the gate at that moment, the message says how many connections are still behind it, and the daemon tries again twice a second. `divide` fails when

| Cause | Remark |
|---|---|
| The machine belongs to no family, is leaving it, is isolated, or hibernates | |
| The family has 32 members | |
| All callers of the machine are in one group, or all its groups are pinned | A group is never split. A watched family does not try |
| The disk is too slow | [When the disk is slow](#when-the-disk-is-slow) |
| `before_division` fails | [Help for programs that want it](#help-for-programs-that-want-it) |
| The server has no room for a daughter | [When there is no room](#when-there-is-no-room) |
| virtax refuses the capture, a disk or the start | |
| The daughter is not ready 5 seconds after the gate was shut | 65 seconds with `isolate` |
| A program has gigabytes of memory and marks some of it with `MADV_WIPEONFORK`, as BoringSSL does | The daughter has to find those marks before it may continue. For that the kernel goes through all of the program's memory, which is slow in a new copy. With four programs of 2 GiB each it took more than the 5 seconds that the gate may stay shut ([`much.txt`](evidence/m30/much.txt)) |
| A region of the machine's memory consists of 64 layers already | We have not seen this happen. See [Bugs](#bugs) |
| The daughter does not report, or reports that a program in it would still draw the mother's random numbers | A generator that was found before the capture is still there and could not be renewed, or a process that still runs could not be searched. The mother is asked the same before the gate is shut, and then the division does not begin |
| The guest service is older than the daemon and does not report that | |
| `isolate` names an address that is no caller of the machine, or the machine has more than one net | |

`adopt` fails, and changes nothing, when the machine belongs to a family already, has no guest service `amoeba`, or has no program listening at a `--group-by` port. `retire` fails when a daughter has callers and `--drain` is not given, when the family is `--stateful` and `--lose-state` is not given, and when a first machine still has daughters.

**If the daemon dies** while a gate is shut, the connections behind it wait. The daemon also ends itself when a part of it fails that it cannot do without. systemd starts the next one, which opens the gate, destroys what was not finished, and the mother continues. It completes the remaining work in each member separately, so a member whose guest service does not answer delays no other. Connections do not need the daemon otherwise.

## Notes

**The pause.** A connection that moves pauses for as long as its gate is shut, and a few milliseconds more. How long that is, and what it consists of, is in [The pause](pause.md).

**Packets behind a gate.** The daemon holds up to 64 MiB of packets, for all divisions together. They reach it through a ring buffer of 16 MiB. What does not fit into either is dropped, and its sender sends it again when its retransmission timer expires.

**The program** is not asked and needs no change. It does have to survive that half of its callers disconnect at once, and two copies of it have to make sense. Divide a database and you have two databases, unless it is [set up for it](postgres.md).

### When the disk is slow

virtax writes a machine's memory to its pool before a daughter can start from it. After each point the first access to every page of that memory is [slow again](virtax-notes.md#memory-after-a-point). A program that works on gigabytes all the time therefore nearly stands still for a while, and the slower the disk, the longer. Some programs then end themselves: [four Minecraft servers did](minecraft.md#worlds-that-are-too-much-for-one-machine). So the daemon checks the disk twice.

**Before anything is done to the mother.** The daemon asks virtax's host module how much of the mother's memory no point contains yet. It writes up to 64 MiB to the disk that has virtax's pool, for half a second at most, to measure how fast the disk is at that moment. If the memory would take longer than the limit, there is no division. The answer says how much memory it is, how fast the disk is and how long it would take. The mother's callers notice nothing.

This measures one moment and is no promise. With virtax alone, 545 MB took 0.5 to 0.9 s to write in seven rounds out of nine, and 2.9 and 4.1 s in the other two, right after the same check had found 1,360 MB a second ([`m35/patience.txt`](evidence/m35/patience.txt)). A check in small pieces, as virtax writes, did not predict it either. We do not know what slows virtax down then.

**While the memory is written.** This happens before the gate is shut, so no caller waits for it. The daemon checks four times a second how far virtax is. The time counts from the moment virtax freezes the mother's memory, because nothing is slow before that. virtax may do nothing with the machine for a while first: for 5 seconds after something with it has failed, for 30 after the second time, and for 30 when a point of it was removed while it was being taken, as happens when a division is called off. The division waits up to two minutes for that.

The division is given up when the limit is reached. It is given up earlier if more than a fifth of the limit has passed and the whole would take more than one and a half times the limit. The mother was then copied once, so its memory is slow to touch once. virtax does not write again what it has written: the next attempt has only the rest to write.

If the first point took half a second or more, the daemon takes another one, up to three in all, so that little is left to write behind the gate. The limit applies to all of them together. If the third still took 5 seconds, there is no division: the program changes its memory too fast.

#### Choosing the limit

The limit is 10 seconds. `adopt --written-within SECONDS` sets another for the family, `watch --written-within` changes it, and `divide --written-within` is for one division. With the default, a machine with 8 GB in use needs a disk that writes 800 MB a second. A program that may stand still for longer can have a longer limit.

**The default is made for programs that may stand still for a minute. It does not protect one with less patience.** We only know that Minecraft, which ends itself after a minute, survived 4 to 6 seconds of writing. Our own test program works on 512 MiB all the time and ends itself after 33 to 38 seconds. With the default limit it did so in 3 of 6 divisions, although the disk took only 3.1 to 6.2 seconds ([`m35/patience.txt`](evidence/m35/patience.txt)). Only the operator can find out how long is too long:

1. Take one point of the machine with `vx machine capture` while the program works as usual, and measure how long it stands still. For the test program that was 15 to 20 seconds, varying from one time to the next.
2. In a division both halves go through the same memory at the same time. With virtax 0.1.26 that took up to 2.4 times as long, in the daughter the longest, and about 3 seconds more for the other steps ([`m50/halves.txt`](evidence/m50/halves.txt)). Our rule from 0.1.24 was 1.9 times.
3. What is then left of the program's patience is how long the disk may take: `--written-within`. For the test program that was 2 or 3 seconds with 0.1.24. **With 0.1.26 nothing is left for a program that waits only 2.2 times as long as in step 1.**

A division did not get slower in seconds. The machine of step 1 did get faster, because since 0.1.26 it reads its memory freely after a point. A daughter still [takes a page fault for every page](virtax-notes.md#the-upgrade-to-0126). So whoever measures again with 0.1.26 and still reckons with 1.9 allows too much. Our own test did: in two divisions of two with 0.1.26 programs ended themselves, once the daughter's and once both ([`m50/again.txt`](evidence/m50/again.txt), [`m50/halves.txt`](evidence/m50/halves.txt)). With 33 seconds of patience and the limit from the three steps above, which was 3 to 5 seconds, it did not end itself in three divisions of three ([`m51/fast.txt`](evidence/m51/fast.txt)).

With the limit from step 3 and virtax 0.1.24 the test program did not end itself any more, in 5 divisions and 6 that were given up. But it was close: once it stood still for 33.9 seconds and would have allowed 34. So leave more room than we did. When nothing is left, do not divide the machine while the program works.

#### What the check cannot know

- If virtax's pool is not a file on this server, or its module does not answer, there is no estimate. Then only the limit during the writing applies.
- A program may write to its memory faster than the disk takes it. Then no point ahead of the gate helps, and there is no division either.

When a division is given up after memory was written ahead, that point is removed. Up to v0.4.0 it stayed in four cases: when the last point took 5 seconds because the program changes so much, when `before_division` fails, when there turns out to be no caller to move, and when virtax refuses another point after it. The next division in the same family removed it, or the daemon when it started. Until then it held memory of the server. `e2e/disk.py changes`, `e2e/helped.py hooks` and `e2e/isolate.py` test for it.

### When there is no room

virtax only says that a server has no room for a daughter when the daughter is to start, and by then the gate is shut and callers wait. So the daemon reckons first, by the same rules: the mother's size, what the server's machines have been promised and, from the cluster's rules 13 on, the memory that points have left under them. It does so twice: before anything is done to the mother, and when the last point ahead of the gate is written, because what the mother wrote until then counts too. If there is no room there is no division, and the answer says how much room there is and how much the daughter would need. We tried [how many members fit](virtax-notes.md#the-upgrade-to-0125).

This is a reckoning and no promise. If somebody else starts a machine on the server at that moment, virtax still refuses behind the gate. Then the division is called off, and nobody loses a connection.

### A family that keeps something

Both halves have the memory and files of every group as they were at the division. The half that has the group continues with them, and the other's copy grows old. Nothing merges the two again. So when a daughter retires, what its groups changed since its division is lost: its memory ends, its disks are deleted, and the next newcomer to such a group finds it at another member, in the state of a division. That is right for a game whose rooms begin anew anyway, and wrong for a world that people build in.

- `adopt --stateful` declares that the family keeps something. `amoeba watch` then divides as before and retires no daughter. `retire DAUGHTER` is refused, with `--drain` too, and the answer says how many groups the daughter has. `retire DAUGHTER --lose-state` does it. A family adopted without `--stateful` has none of these restrictions.
- No group of such a family is forgotten when it is empty, even when the server hardly has room for more groups. Its next newcomer would be sent to the member with the fewest callers, and that may be one with an old copy.
- `adopt` names in its answer the ports whose connections belong to no group. A caller that reconnects there may get to the other half.
- A daughter that dies takes along what it alone had in memory. Without `--stateful` its machine and its disks are removed at once. With it they stay, because what its groups wrote may exist nowhere else, and so do daughters from before the server was restarted when their first machine is adopted again. Amoeba never merges such a disk into another member and never removes it. Do not start that machine: it has the family's address. Copy its disk (`vx disk copy`), give the copy to a new machine and take out what you need, then remove the dead one with `vx machine remove`. Up to v0.4.1 the next division in the same family deleted it.
- The first machine is the door, and if it dies the whole family ends. Save outside the machine whatever must not be lost, as with a single machine.
- The callers of a daughter that dies are cut off. They learn of it when they send or retransmit something: the first machine's kernel does not know the connection and resets it. A caller that has nothing to retransmit is not told. That is so for one that only receives, and for one whose request the daughter had acknowledged, together with other data, but not answered. Such a caller waits until it sends something new or its keepalive does, as with any server that dies.
- Amoeba does not move a group back and does not copy its files, because it does not know which files are the group's. The program can. `on_gone` runs in the mother when it is too late, so save before the order to retire.

`e2e/state.py` shows all of it, with rooms that remember a number in memory and in a file.

### Help for programs that want it

A program needs none of this to be divided. The commands are given in the config of the guest service, when the machine is created:

```sh
vx machine create ... --service amoeba --config 'amoeba={
  "before_division": {"command": ["/bin/sh", "/pause"], "seconds": 5},
  "after_capture":   {"command": ["/bin/sh", "/resume"], "seconds": 5},
  "after_division":  {"command": ["/bin/sh", "/resume"], "seconds": 5},
  "on_born": ["/bin/sh", "/wake"],
  "on_settled": {"command": ["/bin/sh", "/follow"], "seconds": 20},
  "on_gone": {"command": ["/bin/sh", "/forget"], "seconds": 5}}'
```

Each command runs where the program runs, in its namespaces, with these variables:

| Variable | Content | Set for |
|---|---|---|
| `AMOEBA_FAMILY` | the family address | all |
| `AMOEBA_GENERATION` | the daughter's generation. All daughters of the first machine have the same one | all |
| `AMOEBA_DIVISION` | a number that no other division of the family has | all |
| `AMOEBA_OUTCOME` | `divided`, `called-off`, or `unknown` when no daemon reported | `after_division` |
| `AMOEBA_DAUGHTER`, `AMOEBA_DAUGHTER_ADDRESS` | the daughter's id and address | `after_division`; `on_gone` has the first |
| `AMOEBA_MOTHER`, `AMOEBA_FIRST` | addresses where the daughter can reach its mother and the first machine | `on_settled` |

| | Runs | If it fails |
|---|---|---|
| `before_division` | in the mother, before the gate shuts | there is no division, and `after_division` runs |
| `after_capture` | in the mother, once, as soon as it is copied, while the daughter is started. Nothing it does is in the daughter. It does not run if the division is called off before that, or if the daemon dies | the division gets a remark. `after_division` runs all the same |
| `after_division` | in the mother, once: as soon as the gate is open, or the division is called off. If the daemon dies in between, the guest service runs it by itself with the outcome `unknown`, 35 seconds after `before_division` ended (95 with `isolate`). It then runs once more when a daemon is back that knows | the division gets a remark |
| `on_born` | in the daughter, before the gate opens. Callers wait for it, 2 seconds at most, and then it runs on | the division gets a remark |
| `on_settled` | in the daughter, when its strays are gone | the division gets a remark |
| `on_gone` | in the mother, when a daughter has retired or died, also if that was while no daemon ran. If the mother is gone too, in the first machine. `AMOEBA_DIVISION` is the division that created the daughter | it runs again every 5 seconds until it succeeds. `retire` of the first machine waits 10 seconds for it, and the answer names the daughters that could not be reported |

A command with `seconds` is killed when they are over, with everything it started, and that counts as a failure. The default is 5, and 60 is the most. `before_division` runs before any caller waits, so it lengthens no pause, unless it makes the program itself stop. That lasts until `after_capture` has run, or `after_division` if there is no such command. The three never overlap and always run in this order, also when the daemon dies in between.

Without an `after_capture` a division is as it was before that command existed. The demo from one machine to eight did no worse with it: the longest time in which any of 2,000 players received nothing was 1.9 s before the command existed, 1.8 s with it but not configured, and 1.9 s with it configured, each the median of four or five runs ([`demo.txt`](evidence/m31/demo.txt)). It has to be configured all the same, because only the program's author knows what has to stand still.

**A program that must not act twice** stops in `before_division` and continues in `after_capture`. The daughter starts with everything as `before_division` left it, so it is still stopped, and continues when its own commands say so.

- `after_capture` runs when the point is written, not when virtax has answered the call for it. That answer only says that there will be a point. For a few hundredths of a second more, what the mother does is in the daughter too.
- If the division is called off after the capture, the mother has continued already, the daughter is destroyed, and `after_division` gets `called-off`. So `after_division` has to repeat whatever `after_capture` may have left undone, and must do no harm where it was done.
- While `on_settled` and `after_division` run, the daemon looks after the family as always: it notices members that are gone, and newcomers go to the daughter too.

**Which callers moved.** Before the first stray is reset, `/run/amoeba/moved` exists in both halves:

```json
{"half": "mother", "family": "10.64.0.3", "generation": 2, "callers": ["10.64.0.4:41000"]}
```

`callers` lists the callers that the other half has, by the addresses that this half's program knows. Their connections are about to end here, and continue there. The arena of our demo reads the file when a player's connection ends, and does not announce that the player has left. While one half writes the file, nothing in that half is reset. If it cannot be written, the strays are reset all the same and the division gets a remark.

**Calling the mother.** A daughter cannot reach the first machine at the first machine's own address. That is the family address, and the daughter holds it itself. To make it possible:

1. Give the machine a second net when it is created (`--net eth1=NETWORK`), and name the first one when it is adopted (`--net eth0`). Every daughter then gets a second net too, and no caller arrives there.
2. `AMOEBA_FIRST` is then the first machine's address on that net, and the daughter has a route to it. Without the route virtax would drop what a program sends that way, unless the program binds to its own address on that net first.
3. A daughter that divides has an address of its own on the first net already, so `AMOEBA_MOTHER` is that.

Both variables are empty when there is no such address, and in an isolated daughter. The addresses are valid from `on_settled` on and not before: until its strays are gone, the daughter may have borrowed that very address. From then on `/run/amoeba/born` has them too:

```json
{"family": "10.64.0.3", "generation": 2, "mother": "10.64.0.6", "first": "10.64.1.2"}
```

`e2e/helped.py` tries all of it, and `e2e/postgres.py gone` tries `on_gone` with every way in which a daughter can end. [Dividing a Postgres](postgres.md) uses it.

## Bugs

- The family address is the first machine's. All packets from callers arrive at its tap, so it has to live as long as the family does.
- All members run on one worker.
- TCP over IPv4 only.
- `model/Division.tla` models one connection. That a group stays whole is tested, not modelled.
- virtax keeps memory in layers, one more for each capture, and refuses a capture that would put more than 64 on top of each other. It merges those that no other machine shares, so they do not accumulate: not in 1,000 divisions with daughters that came and went, nor in 80 more while one old daughter stayed ([`m5/`](evidence/m5/)).
- What a program inside a container of the machine holds is reset only once it sends something: the daemon does not provoke such sockets.
- Generators that are created between the search for them and the capture are found by a second search. It begins when the daughter does and has the lowest priority, so on a busy machine it can take long. Until it has ended, both halves can draw the same numbers from such a generator.

## See also

[Design](design.md), [Rooms behind one port](group-by.md), [Limits](limits.md), [isolate](isolate.md), [The pause](pause.md), `fork(2)`, `bpf/amoeba.bpf.c`, `model/Division.tla`
