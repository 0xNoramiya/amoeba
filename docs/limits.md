<!-- SPDX-License-Identifier: Apache-2.0 -->
# Limits

The [README](../README.md#limits) has the most important of these as one line each. This document has all of them. The terms are in the [table of terms](README.md#terms), the commands in the [manual](divide.md).

## Which programs

- **Connections must not depend on each other, or only within a group.** That holds for game rooms, WebSocket gateways, SSH and streaming. Divide a database and you have two databases. A Postgres can be [set up for it](postgres.md): one half then takes all writes, and the other is a copy for readers that lags a little.
- **The program must survive that half of its callers disconnect at once**, some of them while they were still being accepted. If it crashes because of that, its half of the callers is lost. The game of our own demo did that once ([`m11/arena-crash.txt`](evidence/m11/arena-crash.txt)).
- **Side effects of a disconnect happen in both halves.** If the program marks a user as offline, or saves and closes a session, both halves do so. The program can avoid it by reading the file that says [which callers moved](divide.md#help-for-programs-that-want-it).
- **Nothing is synchronized between the halves.** What a daughter's callers change is in the daughter's memory and on its disks, and nowhere else. When the daughter retires, its disks are deleted, and the next newcomer to one of its groups finds the group at another member, as that member has it from the division. A room that had counted to 52 was at 15 again ([`lost.txt`](evidence/m26/lost.txt)). When the daughter dies, the same is lost. `adopt --stateful` guards against the first. Of a daughter that dies it saves the disks and nothing else, and you have to take out by hand what is on them ([more](divide.md#a-family-that-keeps-something)). Save outside the machine whatever has to last.
- **A caller that belongs to no group may get to either half when it reconnects**, and only one of them knows what it did before.
- **What a machine does on its own account both halves do from then on**: timers, consumers of queues, cron jobs.
- **Connections that the machine opened itself stay with the mother.** The daughter's copies are reset, and its program has to connect again. It cannot reach the first machine at the family address, which the daughter holds itself. That takes [a second net](divide.md#help-for-programs-that-want-it).
- **Random numbers.** The generators of the kernel, of OpenSSL 3 and of BoringSSL are renewed. One that the program created after the daemon had looked for them, just before the capture, is found by a second search in the daughter. That runs with the lowest priority, so on a busy machine it can take long, and until it has ended both halves draw the same numbers from such a generator. A generator that a program seeded itself continues with the same sequence in both halves for good. `Math.random` in Node does, and so do up to 128 UUIDs that Node keeps ready. In Java two generators do that are meant for secrets ([which ones](divide.md#what-java-draws)).
- **The mother's wall clock can go back by some hundredths of a second.** virtax sets it twice in a division, and this can happen when the machine is busy. A program that measures intervals by the time of day can fail on that: [PgBouncer did](virtax-notes.md#a-clock-that-goes-back).

## Groups

- Many rooms behind one port are split, unless the whole port is one group or `--group-by` can tell them apart. A family has at most 1,024 named ports.
- A machine with one group cannot be divided, however busy it is. Groups are shared out by their number of callers, so one large group and a few small ones do not halve the work. Callers that only watch a room can be shared out if [the program helps](watchers.md), and so can the players of one world, if [it helps more](one-world.md).
- A daughter that is leaving keeps its groups, newcomers included, until each has been empty once. A room that is never empty keeps the daughter.
- `amoeba isolate` takes one caller out of its group, on purpose.

With `--group-by` ([how it works](group-by.md)):

- The caller has to send first, and unencrypted. SSH cannot use it. Of TLS one could read the server's name at most, and that is not built.
- Only the first request of a connection counts. So it does not work behind a proxy that sends requests for several rooms through one connection, **nor with browsers as they are**: a browser asks for several rooms, and for pictures and scripts that belong to none, through one connection. A proxy in the machine that ends each connection after one answer solves that. Without it a room can go on in two versions after a division ([what we saw with Etherpad](etherpad.md#without-the-proxy)). A WebSocket has a connection of its own and is not affected.
- Callers that were connected before `adopt` have no known group and stay with the first machine, so adopt before they connect. A caller whose SYN arrives at the very moment when a port is adopted or released may be refused, and has to connect again.
- A caller that sends nothing for one to two minutes after the handshake is refused when it sends its request. So is one that does not complete the name within 30 seconds.
- A newcomer that connects while a gate is shut completes the handshake, but its request waits until the gate opens. A gate is shut for about half a second, and in runs with 480 newcomers during seven such divisions the longest wait was 0.7 to 1.1 s ([`asked-grow.txt`](evidence/m25/asked-grow.txt) has three of them). When virtax takes longer to write a point, they wait longer. The longest in all our runs was 3.1 s, when one of the gates was shut for 2.0 s ([`e2e-again.txt`](evidence/m20/e2e-again.txt), [why that happens](virtax-notes.md#found-on-the-way)).
- At the end of a division the daughter becomes the member that answers newcomers. A caller whose SYN is with the other half at that moment gets no answer. TCP sends the SYN again after a second. With 200 newcomers a second on a busy server that happened to one caller in one of ten divisions.
- `adopt` sets `tcp_syncookies=2` and `tcp_max_tw_buckets=0` in the machine. `retire` restores both.
- A server has room for 65,536 groups, of all its families together. When the table is three quarters full, empty groups are forgotten, but not those of a family adopted with `--stateful`. When it is full, newcomers to a new group are turned away.

## The network

- **TCP over IPv4 only.** Callers over UDP all stay with the first machine. A daughter's copy of a program that sends to them on its own account goes on doing so too, under the daughter's own address ([what was found](udp.md)). TCP in IP fragments is not followed: a fragment goes to the first machine, whichever member has the connection.
- **A server keeps track of 262,144 connections of families**, each for at least two seconds. A SYN flood can fill that table at a port named with `--port` or `--group` alone. With `--group-by` a SYN takes no entry. While the table is full:

  | Newcomer | What happens |
  |---|---|
  | to a `--group` group in a daughter | its SYN is dropped, and counted as `no_room` in `amoeba --json family` |
  | at a `--group-by` port | it is [turned away](group-by.md#reading-the-request), and counted as `turned_away` |
  | any other | it stays with the first machine |

- **The first machine is the door.** All packets from callers arrive at its tap, so it has to live as long as the family.
- **All members are on one worker**, 32 at most. We have not tried what happens when virtax Moves one to another server. Our programs at its tap would not move with it, so expect its callers to be cut off. What virtax does by itself between two servers, and what a second one would bring, is in [`two-servers.md`](two-servers.md).

## virtax and the server

**Versions.** Amoeba runs on virtax 0.1.26 on x86-64, and `deploy/install.sh` accepts no other ([what to repeat before an upgrade](virtax-notes.md#before-an-upgrade)). For 0.1.24 there is [v0.4.1](https://github.com/0xNoramiya/amoeba/tree/v0.4.1), for 0.1.23 [v0.3.0](https://github.com/0xNoramiya/amoeba/tree/v0.3.0), and for 0.1.21 [v0.2.1](https://github.com/0xNoramiya/amoeba/tree/v0.2.1). Only `oci` machines can be adopted: the others run no guest service.

**Commands in the mother.** Do not rely on a terminal or a command that an operator runs in the mother with `vx machine exec` in the daughter. As soon as one of them prints something there, all of them end in the daughter, also those that print nothing ([measured](divide.md#the-daughter-differs-from-the-mother-in-the-following-ways)). SSH sessions do continue.

**Memory of the server.** Every member needs room for its whole size, and for what points have left under it besides: virtax keeps the memory of the point beside what the daughter writes itself. A server of 32 GiB holds 13 members of 2 GiB, or 3 of 8 ([how many fit](virtax-notes.md#the-upgrade-to-0125)).

- With 0.1.24, for which v0.4.1 is made, virtax promises a server's memory twice and does not count what is under a machine ([issue 2413](https://github.com/boxd-sh/virtax/issues/2413)). About twice as many members fit, and a server can run out. Then its kernel kills a member. An owner who sets `overcommit` higher has the same with newer releases.
- Whether there is room for a daughter the daemon reckons itself, before the gate is shut. It counts up to 64 MiB too much for each point that has left memory under a machine, so it can refuse a daughter that would just have fitted.
- A program with many gigabytes that change divides only when the server's disk is fast. On `amoeba`, 8 GiB of random numbers (`e2e/much.py`, with up to two minutes to write them) came to a division in 2 of 5 tries with virtax 0.1.24, on 27 and 28 December, and in 2 of 9 with 0.1.25. One of the other ten was given up for want of room, and nine because of the disk: once the first 9 GB were written, it mostly took 43 to 136 MB a second ([`much-disk.txt`](evidence/m40/much-disk.txt)). Nobody was cut off in any of them.

**Programs that use gigabytes of memory all the time** are slow before the gate is shut and after it is open, because the first access to each page is slow after virtax has copied it. Four Minecraft worlds in a machine of 6 GiB made 2 to 9 of their 20 ticks a second for 4 to 8 seconds before the gate, and one player received nothing for 4.0 seconds at worst ([`minecraft.md`](minecraft.md#what-was-tried)).

**A division can end such a program** if it is overloaded already and the disk is slow. Four Minecraft worlds nearly stood still for over a minute while virtax wrote its points at 155 to 192 MB a second, and Minecraft's own watchdog ended all four servers ([`minecraft.md`](minecraft.md#worlds-that-are-too-much-for-one-machine)).

- So Amoeba checks the disk first. It does not divide when virtax would take longer to write the mother's memory than 10 seconds, or than the operator allows ([manual](divide.md#when-the-disk-is-slow)).
- **It still cannot promise that no program ends itself, and with the default limit one did.** Our test program works on 512 MiB all the time and ends itself after 33 to 38 seconds. With a disk that took 3.1 to 6.2 seconds, which is allowed, it ended itself in 3 of 6 divisions. With 0.1.26 and a limit reckoned by our old rule it did so in both of two divisions. One cut off 20 of 40 callers, the other all of them. **A program that waits only 2.2 times as long as a snapshot alone makes it wait can end itself in any division.** We gave our test program more time after that, 33 seconds, but that helps no other program. Only the operator knows how long the program may stand still, and [has to set the limit](divide.md#choosing-the-limit). A program without that much patience must not be divided while it works.
- If the disk becomes slow after that check, the machine has one slow stretch for nothing.
- How much of a machine's memory no point contains yet, the daemon asks of virtax's host module, in the way virtax's own programs do. That is no interface that virtax promises to keep. If it changes there is no estimate, and the daemon says so in its log.

**A member that is paused or hibernated by hand** stops its callers for as long as that lasts. They continue when it does, unless their program or their kernel has given up.

- If it is the first machine that hibernates, that holds for the callers of all members, since their packets arrive at its tap. Kernels retransmit at ever longer intervals, so the callers of the others may come back late: up to two minutes after the first machine has resumed.
- When a member is hibernated, virtax writes its memory to the disk for a second or two. A caller whose SYN arrives in that time may have to send it again, even if it wants another member: with `--group-by`, the member that stands still may be the one that answers newcomers.
- A member that hibernates cannot be divided. Up to v0.4.0 the daemon took it for one that is gone, and cut off all its callers.
- With `--group-by`, a newcomer to a group of a member that stands still is answered by another member, and waits. After 30 seconds it is refused. If the member resumes earlier it is served. The first few in a pause, before the daemon has noticed it, may be served late or have to dial again.
- With `--group-by`, a member that was hibernated for more than 55 seconds, or from virtax 0.1.25 on paused for that long, keeps the callers it has, but **no newcomer gets into its groups**: each is refused at once. The member's clock is that far behind, and kernels accept each other's cookies only for a minute or two. A group of that member goes to another one when all its callers have left. Hibernating the others for as long brings the clocks together again.

**When the server's disk stops** while a gate is shut, the callers behind it wait too. After 5 seconds the division is called off and the mother continues with all callers. How often that happened, and how long callers then received nothing, is in [The pause](pause.md#what-is-left).

**A caller can be sent an older packet late.** When a gate opens, something that the daughter sends at once can overtake what it had sent before and the daemon still holds. The caller's kernel discards the late packet by its timestamp, and the daughter sends it again. This happened in 4 of 60, 1 of 29, 3 of 31 and 1 of 20 divisions, and [is not repaired](group-by.md#an-older-packet-that-arrives-late).

**The daemon is needed to divide, not to run.** Connections continue without it, and it takes up its families when it is back. Until then newcomers are distributed by the last counts that it wrote down.

<a id="known-faults"></a>
**Known faults of the daemon in v0.4.1.** We found all of them on 30 December 2026, and all are repaired in v0.5.0. We know of no run in which one of them happened by itself: tests provoke each from outside, and they fail with the daemon before the repair.

Two we found by reading the code (`e2e/broken.py`, [`m46`](evidence/m46)):

- **The task that reads held packets can end while the daemon runs on.** Nothing starts it again, and nothing ends the daemon. From then on newcomers to `--group-by` ports hang: their handshake completes, and their request is never read. In the test 0 of 30 were served. Packets held in a division are lost too, so their senders have to retransmit them. Restarting the daemon helps. Now the daemon ends with that task, and systemd starts it again.
- **A division that is called off says "nobody lost a connection" even when the gate could not be lifted.** The callers that were to move are then still held. In one of the two ways this happens the message does not even say that the gate could not be lifted, and only the next division of that machine freed the callers, after 28 seconds in the test. Restarting the daemon frees them at once. Now the message says how many are still held, and the daemon tries again twice a second.

The others we found by killing the daughter, the daemon, or both, [at every step of a division](deaths.md#what-it-found) ([`m48`](evidence/m48)):

- **A daughter that dies in the few milliseconds before the gate opens is given the callers that wait behind it.** They are cut off, although the mother could have gone on with all of them. Now the division is called off.
- **The answer then says "divided"**, and not that the daughter is dead already. Only the daemon's log says so. Now the answer does too.
- **If the daughter and the daemon die together, callers can hang.** That happens when the daemon comes back only after virtax has removed the daughter. The connections that had moved then belong to the mother again, which has old copies of them, so neither side can go on and neither is told. In the test 20 of 60 callers hung. Now the daemon resets those copies, so the callers are told.
- **The machine and the disk of a daughter that has died stay** until the family divides again. Now they are removed at once.
- **In a family adopted with `--stateful` that next division deletes them**, although the disk may hold the only copy of what a room had written. Now they stay until somebody removes them.
- **A daemon that dies more than five times within ten seconds stays dead**, also when nothing divides ([`often.txt`](evidence/m48/often.txt)). systemd gives up then: the service file tells it not to, but in the wrong section, where systemd ignores the line. Connections continue, nothing divides, and callers behind a gate wait until somebody runs `sudo systemctl reset-failed amoeba && sudo systemctl start amoeba`. Now the line is where systemd reads it.

## Isolating a caller

- `amoeba isolate` moves a connection and does not clean the mother: what that caller left running there still runs.
- The fakes cover files and the memory of processes, not free pages of the kernel, and only secrets that are stored as they are, not encoded or encrypted. More in [isolate](isolate.md).
