<!-- SPDX-License-Identifier: Apache-2.0 -->
# Limits

The [README](../README.md#limits) has each of these as one line. Here is what is behind them.

## Which programs

- It is for servers whose connections do not depend on each other, or only within a group: game rooms, WebSocket gateways, SSH, streaming. Divide a database and you have two databases. A Postgres can be [set up for it](postgres.md): then one half takes all writes, and the other is a copy for readers that lags a little.
- To the program, the other half's callers have disconnected, all at once, and some of them while they were still being let in. If it tells the world about that (marks a user offline, saves and closes a session), both halves will, unless it looks into the file that says [who moved](divide.md#help-for-programs-that-want-it). If it falls over it, it takes its half of the callers along: the game of our own demo did once ([`m11/arena-crash.txt`](evidence/m11/arena-crash.txt)).
- Nothing is synced between the halves. What a daughter's callers change is in her memory and on her disks, and nowhere else. When she retires, her disks are deleted, and whoever comes next to one of her groups finds it at another member, as that member has it from the division: a room that had counted to 52 was at 15 again ([`lost.txt`](evidence/m26/lost.txt)). The same is lost when she dies. `adopt --stateful` guards against the first, not the second ([more](divide.md#a-family-that-keeps-something)). Save what has to last outside the machine.
- Who belongs to no group may get to either half when they dial again, and only one of them knows what they did before.
- What a machine does on its own account both halves do from then on: timers, queue consumers, cron.
- Calls the machine made stay with the mother. The daughter's copies are reset, and her program has to call again. She cannot call the first machine at the family's address, which she holds herself: that takes [a second net](divide.md#help-for-programs-that-want-it).
- Random numbers: the kernel's, OpenSSL 3's and BoringSSL's are made new. A generator a program seeded itself goes on the same in both halves: `Math.random` in Node does, and so do up to 128 UUIDs Node keeps ready. In Java two generators do that are meant for secrets ([which ones](divide.md#what-java-draws)).
- virtax sets the mother's wall clock twice in a division, and if she is busy it can go back by some hundredths of a second. A program that measures waits by the time of day can stumble over that: [PgBouncer did](virtax-notes.md#a-clock-that-goes-back).

## Groups

- Many rooms behind one port are split, unless the whole port is one group or `--group-by` can tell them apart. A family has at most 1,024 named ports.
- `--group-by` needs callers who speak first and unencrypted. SSH cannot use it, and of TLS one could see the server's name at most, which is not built.
- Only the first request of a connection counts, so it does not work behind a proxy that sends requests for several rooms through one connection.
- Callers who were connected before `adopt` have no known group and stay with the first machine: adopt before they come. Whoever dials in the very moment a port is adopted or let go may be refused, and has to dial again.
- Whoever dials with `--group-by` while a gate is shut gets no answer then. TCP dials again after one second, and after another. A gate is shut for about half a second, so that is one second at most. When virtax takes longer to write a point down it can be more than one second, and then a newcomer waits two: 2.1 s was the longest we saw ([why that happens](virtax-notes.md#found-on-the-way)).
- One who dials and says nothing for one to two minutes is refused when they speak, and so is one who does not finish the name within 30 seconds.
- At the end of a division the daughter becomes the one who answers newcomers. Whose SYN is with the other half at that moment gets no answer and dials again, which TCP does after a second. With 200 newcomers a second on a busy server that was one caller in one of ten divisions.
- It sets `tcp_syncookies=2` and `tcp_max_tw_buckets=0` in the machine. `retire` puts both back.
- A server has room for 65,536 groups, of all its families together. When it is three quarters full, empty groups are forgotten, but not those of a family adopted with `--stateful`. When it is full, newcomers to a new group are turned away.
- A machine with one group cannot be divided, however busy it is. Groups are shared out by how many callers they have, so one large group and a few small ones do not halve the work. Those who only watch a room can be shared out, if [the program helps](watchers.md), and so can players who share one world, if [it helps more](one-world.md).
- A daughter who is leaving keeps her groups, newcomers included, until each has been empty once. A room that is never empty keeps her.
- `amoeba isolate` takes one caller out of their group, on purpose.

## The network

- TCP over IPv4 only. Callers over UDP all stay with the first machine, and a daughter's copy of a program that speaks to them by itself does so too, under her own address ([what was found](udp.md)). TCP in IP fragments is not followed: a fragment goes to the first machine, whoever has the connection.
- One server keeps track of 262,144 connections of families, for at least two seconds each. A SYN flood at a port named with `--port` or `--group` alone can fill that. Then newcomers to a group that lives in a daughter are dropped, and counted as `no_room` in `amoeba --json family`, and all other newcomers stay with the first machine.
- The first machine is the door. All packets of callers come in at her tap, and she has to live as long as the family.
- All members are on one worker, 32 at most. We have not tried what happens when virtax Moves one to another server. Our programs at her tap would not go along, so expect her callers to be cut off. What virtax does by itself between two servers, and what a second one would bring, is in [`two-servers.md`](two-servers.md).

## virtax and the server

- virtax 0.1.24 on x86-64, and `deploy/install.sh` takes no other ([what to repeat before an upgrade](virtax-notes.md#before-an-upgrade)). For 0.1.23 there is [v0.3.0](https://github.com/0xNoramiya/amoeba/tree/v0.3.0), and for 0.1.21 [v0.2.1](https://github.com/0xNoramiya/amoeba/tree/v0.2.1). Only `oci` machines: the others run no guest service.
- A terminal or a command that somebody runs in the mother with `vx machine exec` does not go on in the daughter: virtax ends it there as she starts, in 0.1.24 too. SSH sessions do.
- A family needs memory for every member, and a daughter can take more than her mother's size: virtax keeps the memory of the point beside what she writes herself, and its check for room counts a machine once ([issue 2413](https://github.com/boxd-sh/virtax/issues/2413), open with 0.1.24). When the server has none left, its kernel kills a member. We have not measured how much more it is.
- A machine whose program uses gigabytes of memory all the time is slow before the gate is shut and after it is open, because each page is slow to touch once after virtax has copied it. Four Minecraft worlds in a machine of 6 GiB made 2 to 9 of their 20 ticks a second for 4 to 8 seconds before the gate, and one player heard nothing for 4.0 seconds at worst ([`minecraft.md`](minecraft.md#what-was-tried)).
- If such a program is overloaded already and the disk is slow, a division can end it. Four Minecraft worlds stood nearly still for over a minute while virtax wrote its points at 155 to 192 MB a second, and Minecraft's own watchdog ended all four servers ([`minecraft.md`](minecraft.md#worlds-that-are-too-much-for-one-machine)). So Amoeba looks at the disk first, and does not divide when virtax would take longer than 10 seconds, or than the owner allows, to write her memory down ([`divide.md`](divide.md#when-the-disk-is-slow)). **It still cannot promise that no program ends itself, and with the default limit it did not.** Our test program works on 512 MiB all the time and ends itself after 33 to 38 seconds. With a disk that took 3.1 to 6.2 seconds, which is allowed, it ended itself in 3 of 6 divisions. Only the owner knows how long theirs may stand still, and [has to say so](divide.md#when-the-disk-is-slow). A disk that becomes slow after that look costs her one slow stretch for nothing.
- How much memory a machine has that no point has yet, we ask of virtax's host module, in the way its own programs do. That is no interface virtax promises to keep. When it changes there is no estimate, and the daemon says so in its log.
- Pausing or hibernating a member by hand stops her callers for as long as it lasts, and they go on when she does, unless their program or their kernel has given up. If it is the first machine that hibernates, that holds for the callers of all members, since they come in at her tap. Kernels say again what got lost at ever longer intervals, so the callers of the others may come back late: up to two minutes after she woke. A caller who dials while virtax writes her memory down, a second or two, may have to dial again even if they want another member. A member who hibernates cannot be divided. Up to v0.4.0 the daemon took her for one who is gone, and cut off all her callers.
- With `--group-by`, whoever dials for a group of a member who stands still is answered by another one, and waits. After 30 seconds some are refused. The others are served once she goes on, but only when their kernel says their first words again: after a pause of 70 seconds the last one waited for another 52.
- With `--group-by`, a member who was hibernated for more than 55 seconds, or from virtax 0.1.25 on paused for that long, keeps the callers she has, but **nobody new gets into her groups**: whoever tries is refused at once. Her clock is that far behind, and kernels accept each other's cookies only for a minute or two. A group of hers goes to another member once everybody has left it. Hibernating the others for as long puts them together again.
- When the server's disk stops answering while a gate is shut, the callers behind it wait too. After 5 seconds the division is called off and the mother goes on with everyone. How often that happened, and how long callers then heard nothing, is in [`pause.md`](pause.md#what-is-left).
- The daemon is needed to divide, not to run: connections go on without it, and it takes up its families when it is back. New callers are then spread by the last counts it wrote down.

## Isolating a caller

- `amoeba isolate` moves a connection and does not clean the mother: what that caller left running there still runs.
- The fakes cover files and the memory of processes, not free pages of the kernel, and only secrets that lie there as they are, not encoded or encrypted. More in [`isolate.md`](isolate.md).
