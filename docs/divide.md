<!-- SPDX-License-Identifier: Apache-2.0 -->
# divide

`fork(2)` has rules for what a child inherits, and decades of programs that rely on them. A machine that is copied while it runs has none written down. These are the ones Amoeba keeps.

## Name

divide: make two machines of one that runs, and give each half of its callers

## Synopsis

    amoeba adopt MACHINE --port PORT... --group PORTS... --pin PORTS...
    amoeba adopt MACHINE --port PORT... --group-by PATTERN --pin-name NAME...
    amoeba adopt MACHINE ... --stateful --written-within SECONDS
    amoeba divide MACHINE [--written-within SECONDS]
    amoeba retire MACHINE [--drain] [--lose-state]
    amoeba isolate MACHINE --caller ADDRESS:PORT [--swap FILE]

## Description

`amoeba divide` creates a machine by copying the one named. The copy is called the *daughter*, the other the *mother*. They run in separate memory and on separate disks. At the moment of the copy both have the same content; what one writes afterwards the other does not see.

Both halves also hold every TCP connection the mother had. A connection has one other end, so only one half can keep it. `divide` decides which, for each connection, and sees to it that

- neither end of a connection has to dial again, or can tell that anything happened but a pause;
- whatever one end was told has arrived was received by the half that keeps the connection;
- the other half's copy is closed with a reset, as if the caller had gone.

The callers are the connections to the *family address* on the ports named with `adopt`. The family address is that of the first machine, and all her descendants hold it. Half of the callers move to the daughter (with `isolate` one of them). Everything else stays with the mother.

- At a port named with `--port` each connection is by itself. Every second one moves. Those still being opened or closed stay with the mother.
- `--group` names connections that belong together. A *group* is all connections at one port, or at a few: `7000` is a group, `7000,7001` is one group at two ports, `7000-7007` is eight groups. A group moves whole, with those who are just coming or going, or stays whole. The mother and the daughter each get whole groups, shared out so that both have as near to half of the callers as that allows. Newcomers to a group are led to the member who has it.

- `--group-by` finds the group in what a caller says first. `PATTERN` is a regular expression with one pair of parentheses, and what stands in them is the name of the group: with `'GET /room/([^ /?]+)'` everybody who asks for `/room/7` is in one group, whatever `--port` they come by. A group moves whole or stays whole, as above. See [Groups that are asked for](#groups-that-are-asked-for).

- `--pin` names a group like `--group` does, and `--pin-name` one that `--group-by` finds. Such a group stays with the first machine whatever divides, and its newcomers go there, however many she has. It is for what may exist once only: the room that everybody writes to, the port of the writers of a database. Whom she keeps that way counts as part of her half when the others are shared out.

Who names no group has none, and nothing changes for them.

A division goes through these steps. Each is there because of what happens without it; the last column was measured on virtax by leaving it out (`docs/virtax-notes.md`, `docs/evidence/m1/`), except for step 3, which we have not tried without.

| | Step | Without it |
|---|---|---|
| 1 | *Prepare.* The mother notes the family address, so that the daughter wakes up knowing it, and where in her memory the generators are that the daughter has to seed anew. At ports that ask, her kernel is made to forget the connections her programs have closed. | The daughter has another address than her connections, and none of them lives on. What closed connections do is [below](#groups-that-are-asked-for). |
| 2 | *Write ahead.* Her memory goes to the pool once, as a point nobody uses, if the disk is [fast enough for it](#when-the-disk-is-slow). | Nothing breaks. The gate stays shut for as long as all of her memory takes to write, not only what changed since: `docs/pause.md`. |
| 3 | *Halt.* If the mother has groups, the first packets of newcomers to them are held from here on. Then she is asked who is connected. | Who dials between the question and the gate would be with the mother, and the rest of the group with the daughter. |
| 4 | *Gate.* Newcomers to the groups that stay are let in again. No packet of a moving connection passes, in either direction. What is said meanwhile is held. | Callers hear answers the daughter does not know she gave, and then nothing more, or they are cut off. |
| 5 | *Capture.* The mother's memory and disks at one instant, as a virtax point. She is stopped for it, [at most 31 ms](virtax-notes.md#what-a-division-rests-on) by what her callers heard. | |
| 6 | *Birth.* A machine is started from the point. | |
| 7 | *Admit.* Our programs, at her tap since before she runs, know her as a member. She is written down as one, and as the one who has the groups that move. | virtax drops what she says in the family's name. |
| 8 | *Open.* The moving connections are hers. What the callers said behind the gate is passed on to her, and what she said to them. So are the newcomers to her groups. | |
| 9 | *Reap.* Each half's copies of the other's connections are reset, from outside. | They stay for as long as the program lets them, half of all it thinks it has. |
| 10 | *Release.* The daughter gives up addresses she only borrowed. Both points are removed. | |

Up to the opening a division can be called off: nothing reached either end of the moving connections since the gate was shut, so the mother carries on with all of them, and hears what the callers said meanwhile. From the opening on there is no way back, for each connection by itself.

### Without a step

Measured on virtax by leaving the step out, with 60 connections that talk and 20 that are silent, 40 of which move (`e2e/by-hand.py --skip STEP`, [`virtax-notes.md`](virtax-notes.md#the-steps-left-out-on-real-virtax)). *Open* was measured by itself, with a daemon that throws away what was held, over 20 divisions with 200 connected.

| Step | Left out |
|---|---|
| **Gate.** Packets of the moving connections are stopped, both ways, and held. | 30 of 30 that talk are lost, in each of seven runs: they had heard answers the daughter does not know she gave. Most hear nothing more until the test ends, 20 seconds later. The others are cut off, 0 to 30 of them in a run: she said something on the connection before it was hers, and was reset as a copy ([`m25/without-gate.txt`](evidence/m25/without-gate.txt)) |
| **Capture** the mother, and start the daughter from the point. | |
| **Address.** The daughter wakes up holding the family's address. | the same 30 hear nothing more, and the 10 silent ones get no answer |
| **ARP rule.** She asks for hardware addresses in her own name. | the same: virtax refuses her questions as forged, and she never sends a packet |
| **Open.** The moving connections are hers from here on, and what was held is passed on. | callers wait for their own retransmission timer: their answer comes after 415 ms at p50, not 367. Their longest silence hardly differs: 467 ms at worst, not 433 ([`docs/pause.md`](pause.md#opening-by-itself)) |
| **Reap.** Each half's copies of the other's connections are made to speak, and reset. | callers notice nothing, and 10 dead connections stay in each half |

### What becomes of a packet

Two programs decide this at each member's tap (`bpf/amoeba.bpf.c`; `make decide` tries every line of it). What a line leaves to virtax, virtax's own program judges next. Callers' packets all come in at the tap of the first machine, the *door*.

On its way to a machine:

| The packet | What becomes of it |
|---|---|
| is not TCP to the family address, or an ICMP error about it | left to virtax |
| dials a port whose callers say what they want | goes to every member. Nothing is written down |
| acknowledges the answer to that, and says nothing yet | dropped. The number with which the caller begins is remembered |
| says the first words after that | goes to the daemon. Once the name is clear it goes to the member who has the group, and that is written down |
| dials a port of a group that is moving | held, and dropped |
| dials a port of a group | goes to the member who has the group, and that is written down |
| dials a port named by itself | goes to the member with the fewest callers, and that is written down |
| belongs to a connection nobody was given | left to virtax: it is the first machine's |
| belongs to a connection behind the gate | held, and dropped |
| belongs to the connection of a member | goes to her tap |

On its way from a machine:

| The packet | What becomes of it |
|---|---|
| says something in her own name | left to virtax. If she is isolated, dropped unless it is ARP |
| belongs to a connection behind the gate | dropped. If the daughter says it, held as well |
| belongs to a connection of hers | goes out at the door, as if the first machine said it |
| answers somebody who dials a port whose callers say what they want | goes out at the door if she is the one whose clock is furthest behind, and is dropped if not |
| belongs to a connection nobody was given, at the door | left to virtax |
| is anything else | dropped: it is a copy's. The daemon is told what number a reset for it must carry |

### The daughter differs from the mother in the following ways

- She has a virtax id, a name in the cluster and an address of her own. She also holds the family address, on `lo`, and does not answer ARP questions for it.
- Commands that somebody runs in the mother with `vx machine exec`, terminals included, go on in the mother: whoever ran them is connected to the mother. The daughter has them too, until one of them says something: then all of them end in her, also those that say nothing. One that said a word every second took the silent ones with it within 0.2 s of the division. One that said its first word 17 s later did so then. Five that never said anything were still there after a minute, whatever their input was. That is how it is with virtax 0.1.25 ([measured](evidence/m40/command.txt)). With [0.1.21](evidence/m9/exec.txt), [0.1.23](evidence/m25/exec.txt) and 0.1.24 we only tried it with one that talks, and there all ended at once too. One that was started apart from its terminal (`setsid`) runs on in both.
- She has the connections that moved to her, and the mother has those that stayed. To the program in each half, the other half's callers have disconnected.
- Calls the mother had made herself, to a database say, stay with the mother. The daughter's copies are reset, and her program has to call again.
- Her kernel's random numbers are new, and her clock is right. virtax does both. It also sets the mother's wall clock, each time she goes on after a pause, which is twice in a division, and that can be [a little back](virtax-notes.md#a-clock-that-goes-back).
- OpenSSL 3 draws from a new seed in every process, and so does BoringSSL, which marks its state with `MADV_WIPEONFORK`. `fork(2)` tells such libraries by the process id, which a copied machine keeps, or by wiping the page, which a copied machine does not do.
- `getrandom` in glibc 2.41 and later makes numbers without a call to the kernel, in memory that the kernel may drop at any time (`MAP_DROPPABLE`). It asks each time whether the kernel has a new seed, and a daughter's has. So the search leaves that memory alone. Until the seed is there both halves can draw the same: of four programs two had the first number in common, within 8 ms, and the more than 3,000 after it were different ([`much.txt`](evidence/m30/much.txt)).
- `/run/amoeba/born` says that she is a daughter, and more is there for a program that wants to know: see [Help for programs that want it](#help-for-programs-that-want-it).

### The daughter does not differ in

- Everything else. Processes and their ids, threads, open files and their offsets, locks, mounts, pipes and connections inside the machine: each half has all of them, and neither knows of the other's.
- What virtax lets the mother reach: the daughter gets the same egress rules. virtax itself would give a copy all of the outside.
- Secrets virtax gives the mother. The daughter has them too, and gets the new value when one is changed. One who is isolated does not.
- Listening sockets. Both halves accept. New callers go to whichever member has the fewest, and those of a group to where it is.
- Timers, queues being consumed, cron jobs. What the mother did on her own account, both do from now on.
- Random numbers a program made before the copy and has not used yet, and generators seeded once in its own code. Node keeps 128 UUIDs ready, and both halves hand out the same ones. `Math.random` goes on the same way in both. For Java see [below](#what-java-draws).
- What the search for generators does not look at. It covers the memory that belongs to a process alone and to no file, and finds OpenSSL 3's generators and pages marked with `MADV_WIPEONFORK`. A generator in memory that processes share, or of another library, goes on the same way in both.

### What Java draws

A program drew from each of Java's generators every millisecond while its machine was divided, and the 2,161 rounds that both halves drew afterwards were compared (`e2e/java.py`, Java 25, [`m28/java.txt`](evidence/m28/java.txt)). Nothing in Java was changed or told.

| | In both halves |
|---|---|
| `new SecureRandom()`, `UUID.randomUUID()` | all different |
| `SecureRandom.getInstance("SHA1PRNG")` and `("DRBG")` | **all the same** |
| `new Random()`, `ThreadLocalRandom`, `Math.random()`, `RandomGenerator.getDefault()` | all the same |

`new SecureRandom()` on Linux reads from the kernel, whose generator is made new in the daughter. It reads ahead, but throws that away once it is 100 ms old by the clock, and the daughter's clock has gone on by more than that when she wakes (254 ms in this run, and 137 to 1,159 in 27 others, [`m27/apart.txt`](evidence/m27/apart.txt)). On a server that makes the copy in less than 100 ms the first numbers could be the same, and there is not much to spare. The other two were seeded once, in the program's own memory, and our search does not know them. A server that makes keys or tokens with one of them should take `new SecureRandom()`, or mix new bytes in with `setSeed` as soon as it finds `/run/amoeba/born`, which is there before any caller is. We have not tried that second way.

## Errors

`divide` fails, and all callers stay with the mother, when

- the machine belongs to no family, is leaving hers, or is isolated;
- the family has 32 members;
- the disk is too slow for her: see [When the disk is slow](#when-the-disk-is-slow);
- the server has no room for a daughter: see [When there is no room](#when-there-is-no-room);
- all her callers are in one group, which is never split. A family that is watched does not try;
- virtax refuses the capture, a disk or the start;
- a program in her has gigabytes of memory and marks some of it with `MADV_WIPEONFORK`, as BoringSSL does. The daughter has to look for those marks before she may go on, the kernel goes through all of the program's memory for that, and in a new copy it is slow. With four programs of 2 GiB each it took more than the 5 seconds a division may take ([`much.txt`](evidence/m30/much.txt));
- a region of her memory consists of 64 layers already. We have not seen it happen. See Bugs;
- the daughter does not report, or reports that a program in her would still draw what her mother's does: a generator that was found before the capture is still there and could not be renewed, or a process that still runs could not be searched. The mother is asked the same before the gate is shut, and then the division does not begin;
- the guest service is older than the daemon, and does not say whether that is so.

`adopt` with `--group-by` fails, and changes nothing, when nobody in the machine listens at one of the ports: start the program first. A program that is started again in a new network namespace has none of the settings, and needs another `adopt`.

If the daemon dies with the gate shut, the connections behind it wait. The next daemon lifts the gate, destroys what was not finished, and the mother carries on. What was left to do in each half it does for each member by herself, so one whose guest service does not answer keeps nobody else waiting.

## Notes

A connection's pause is the time its gate is shut, and a few milliseconds. How long that is, and what it consists of: `docs/pause.md`.

Up to 16 MiB are held behind a gate, for all divisions at once. What does not fit is dropped, as everything was before, and said again by whoever said it when their retransmission timer runs out.

The mother's program is not asked, and needs no change. It does need to survive that half its callers vanish at once, and two copies of it have to make sense. Divide a database and you have two databases, unless it is [set up for it](postgres.md).

### When the disk is slow

virtax writes a machine's memory to its pool before a daughter can start from it. After each point every page of that memory is [slow to touch once more](virtax-notes.md#memory-after-a-point), so a program that works on gigabytes all the time stands nearly still for a while. The slower the disk, the longer it lasts, and some programs end themselves then: [four Minecraft servers did](minecraft.md#worlds-that-are-too-much-for-one-machine). So `divide` looks first:

- **Before anything is done to her** it asks virtax's host module how much memory she has that no point has yet, and writes up to 64 MiB to the disk virtax's pool is on, for half a second at most, to see how fast it is at that moment. If her memory would take longer than the limit, there is no division, and the answer says how much it is, how fast the disk is and how long it would take. Nothing was done to her, and her callers notice nothing. It is a look at one moment and no promise: with virtax alone, 545 MB took 0.5 to 0.9 s to write in seven rounds out of nine and 2.9 and 4.1 s in the other two, right after the same look had found 1,360 MB a second ([`m35/patience.txt`](evidence/m35/patience.txt)). A look in small pieces, as virtax writes, did not see it coming either. We do not know what slows virtax down then.
- **While the memory is written** it looks four times a second how far virtax is. The time counts from the moment virtax freezes her memory, because before that nothing of hers is slow. virtax may leave her alone for a while first: for 5 seconds after something of hers has failed, for 30 after the second time, and for 30 when a point of hers was removed while it was being taken, as happens when a division is called off. The division waits up to two minutes for that. When the disk has become slow, and all of it would take more than one and a half times the limit, the division is given up at once, and at the limit in any case. The gate was not shut yet. But she was copied once, so her memory is slow to touch once. What virtax has written it does not write again: the next try has only the rest to write.

The limit is 10 seconds. `adopt --written-within SECONDS` sets another for the family, `watch --written-within` changes it, and `divide --written-within` is for one time. A machine with 8 GB in use needs a disk that takes 800 MB a second for that, or a longer limit. A program that does not mind standing still can have one.

**The default is made for programs that may stand still for a minute, and it does not protect one with less patience.** We only know that Minecraft, which ends itself after a minute, got over 4 to 6 seconds. Our own test program works on 512 MiB all the time and ends itself after 33 to 38 seconds. With the default limit it did so in 3 of 6 divisions, although the disk took only 3.1 to 6.2 seconds ([`m35/patience.txt`](evidence/m35/patience.txt)). How long is too long, only the owner can find out:

1. Take one point of her with `vx machine capture` while the program works as it usually does, and see how long it stands still. For the test program that was 15 to 20 seconds, from one time to the next.
2. In a division it takes up to 1.9 times as long, because the daughter goes through the same memory at the same time, and about 3 seconds more for the other steps.
3. What is then left of the program's patience is how long the disk may take: `--written-within`. For the test program that is 2 or 3 seconds. With that it did not end itself any more, in 5 divisions and 6 that were given up, but it was close: once it stood still for 33.9 seconds and would have allowed 34. So leave more room than we did. When nothing is left, do not divide her while she works.

A division that `watch` wanted and that failed, for whatever reason, is tried again after 30 seconds, then after 1, 2, 4 and 8 minutes, and from then on every 16. A division that succeeds, or another `amoeba watch`, starts that anew.

Two things it cannot know. If virtax's pool is not a file on this server, or its module does not answer, there is no estimate, and only the limit while it is written is left. And a program may write to her memory faster than the disk takes it. Then no point ahead of the gate helps, and there is no division either.

When a division is given up after her memory was written ahead, that point is removed again. Up to v0.4.0 it stayed in four cases: when she changes so much that her last point took 5 seconds, when `before_division` fails, when there turns out to be nobody to move, and when virtax refuses another point after it. The next division in the same family removed it, or the daemon when it started. Until then it held memory of the server, and virtax 0.1.25 counts that as promised, so another family could be told that there is no room. `e2e/disk.py changes`, `e2e/helped.py hooks` and `e2e/isolate.py` look for it.

### When there is no room

virtax only says that a server has no room for a daughter when she is to start, and by then the gate is shut and callers wait. So the daemon reckons first, by the same rules: her mother's size, what the server's machines have been promised, and, from rules 13 on, the memory that points have left under them. It does so twice: before anything is done to her mother, and when the last point ahead of the gate is written, because what she wrote until then counts too. If there is no room there is no division, and the answer says how much there is and how much she would need. [How many members fit](virtax-notes.md#the-upgrade-to-0125) was tried.

It is a reckoning and no promise. When somebody else starts a machine on the server in that moment, virtax still refuses behind the gate. Then the division is called off, and nobody loses a connection.

### Groups

A group is known by its port because newcomers have to be told apart by their first packet, and that says who calls and which port. What room they want they say later, when they are connected and it is too late to lead them elsewhere. So a server with many rooms behind one port has to give each room a port of its own before a division can keep rooms whole. Or the whole port is one group, and then a machine that has nothing else cannot be divided.

- Newcomers to a group wait from the halt until the gate, and if their group moves until it opens.
- A daughter who is leaving (`retire --drain`, or a watched family that shrinks) keeps her groups and gets their newcomers, since that is where the others are. Once nobody is in a group it goes to the member with the fewest callers, who has it [as it was at a division](#a-family-that-keeps-something). She leaves when she has none.
- If a daughter dies, those who were in her groups are cut off, as all her callers are. Who dials next finds the group at the first machine.
- `isolate` takes one caller out of a group. The others stay together.
- Of a group the program in each half remembers all others, like every connection: in the half that does not have it, all of the group have hung up.

### Groups that are asked for

Many rooms behind one port are told apart by what callers say first, and by then a connection is open: somebody has answered them. That can be one member while another has the connection afterwards. A kernel that answers with SYN cookies (`net.ipv4.tcp_syncookies=2`) keeps nothing about a caller it has answered. All of it is in the number it answers with, made from the addresses, the ports, the minute and a secret, and whoever has the secret can take the connection up from the caller's first words on. A daughter is a copy, so she has her mother's secret. No sequence number is changed on the way, and no address or port. One other field is, and the bullet on timestamps says which.

- `adopt` has the guest service turn cookies on in the network namespace of every program that listens at a named port, and has the kernel make one. The secret is made with the first cookie: two halves divided before that have two secrets, and refuse each other's callers ([5 of 5](evidence/m13/cold.txt)). It also sets `tcp_max_tw_buckets` to 0 there, or a member who has just closed a connection answers the next one from the same port with a number that is no cookie ([50 of 50 refused](evidence/m13/again.txt)). `retire` puts both back.
- That setting is for connections closed from then on. The kernel remembers those of before for up to a minute more, and every copy of the machine does so by its own clock. A SYN from such a port gets no cookie from her but makes half a connection. When the words then go to another member, she refuses them at first. When they go to one with an older half connection from that port, she drops them without a word. So before the first division the daemon has her answer for each closed connection, and resets it, as it does with a stray. Without that, callers from such ports were served 1.4 s late, 25 of 1,531 were refused, at about the time when the mother had forgotten and the daughter had not ([`before-old.txt`](evidence/m25/before-old.txt)), and now and then some of 301 heard nothing for a minute ([`hanging.txt`](evidence/m25/hanging.txt), [`hard-failed.txt`](evidence/m25/hard-failed.txt)). Now all are served. For 1,702 closed connections it took 0.07 and 0.67 s in two runs, with the gate open. Whoever dials from such a port in just that moment may have to dial again after a second ([`before.txt`](evidence/m25/before.txt)).
- Before that, whoever has said half of their first words has that half handed over: with the other half alone her kernel would find no connection. Somebody whose two halves arrive within microseconds of each other just as the port is given back can still be refused, and who dials just as `adopt` takes it may have to dial again after a second. While a machine was adopted and let go of eight times in seven seconds, all of 5,601 calls were served, the slowest after 1.8 s ([`e2e-rest.txt`](evidence/m20/e2e-rest.txt)).
- Every member gets every SYN. One who has made no cookie for two minutes believes none.
- One of them is heard answering: the one whose clock is furthest behind, usually the youngest. The minute in a cookie may lie in the past of whoever takes the connection up, but not in the future, and the clock in the answer must not run back for the caller. With the mother answering for the daughter, who was 448 ms behind her, 73 of 8,189 connections were refused, all at a change of the minute, and in the others the clock ran back. The other way round all 8,189 were served ([`two.txt`](evidence/m13/two.txt)). The daemon measures the clocks, and changes who answers when somebody comes, goes or falls behind. That works as long as their clocks are less than a minute apart. A machine's clock stands still while virtax has hibernated her, and from 0.1.25 on also while she is paused. If one is more than 55 seconds behind, no answer is good for her and for the others, so she is left behind: nobody new gets to her, whoever asks for a group of hers is refused at once, and new groups go to the others. She keeps her callers. Whatever waits at the tap of a member who is paused is the first she hears when she goes on, before anybody knows how far behind she is. Whoever she took then heard nothing from her until her clock had passed the moment at which another had answered them: 49 of 710 who dialed during a pause of 70 seconds were served 69 to 73 seconds after it ([`paused-before.txt`](evidence/m40/paused-before.txt)). So newcomers wait in the daemon while she stands still, and her clock is measured before she gets any ([`paused.txt`](evidence/m40/paused.txt)).
- The caller's first words go to the daemon, which keeps them until the name is clear: when what follows could not make it another name. A caller who says it in many small packets is told that we have heard them, since a kernel sends no more than ten without that.
- The words go to the member as one packet, again and again until she answers. A refusal is believed after the third try: one from a member who has just lost the packet before looks the same. If her clock may be behind that of the one who answered, it is believed only once so much time has passed, and until then she hears the words again after 10 ms and then less and less often. One case is a newcomer who dialed while a gate was shut. The mother has answered them, and the clock of the daughter who gets them has stood still since the capture. The answer told the caller the mother's time. Whatever the daughter then says with an older one is thrown away by the caller's kernel (PAWS, RFC 7323), and gets there only when she says it again. So each of them is let in when her clock has passed the moment at which they were answered: whoever dialed early behind the gate at once, and only the last ones after as long as her clock is behind. Before, they all waited for that long, counted from the opening, and the last of them was served 262 to 347 ms after her clock would have allowed it. Now it is 43 to 102 ms, in six divisions each, in turn on the same quiet server. Without any wait it was worse for the last ones, who had to wait for what was thrown away ([`late.txt`](evidence/m32/late.txt)). The other case is two members whose clocks are too close to tell which of them is further behind. The minute then turns for the one who answers a few milliseconds too early, and before this repair the other had refused three more times within about a millisecond. In `asked grow` it cost one of 480 newcomers the connection. With the wrong one answering on purpose it was 44 and 28 of 2,000, and it is none now ([`turn.txt`](evidence/m29/turn.txt)). One that the daemon reads only after she has answered is of a packet from before that, and is dropped. An answer to the SYN that a member gives only now is dropped, since the caller has another's.
- What the daughter said behind the gate is said again when it opens, after what the caller said there. She may answer that at once, and then her answer can get ahead of an older packet of her own that is still to be repeated. The caller's kernel throws the late one away, since its timestamp is older (PAWS), and she says it again. In the one we recorded that was 1.5 ms later, and nobody heard anything twice or not at all. `asked late` counts such packets and fails when there is one: in 4 of 60 divisions on 28 December, 1 of 29 with v0.4.0 and 3 of 31 with the daemon after it, on a busy server ([`old-packet.txt`](evidence/m39/old-packet.txt)). It is not repaired.
- The one field we change is in that packet: the timestamp it echoes. Linux takes from it how long the way to the caller is, and it holds the clock of the member who answered. By another member's clock the way looked up to seconds too long, and what was lost on it was said again that much later: after 14.1 seconds for a caller who had been silent for 4.5 ([`words-clock-before.txt`](evidence/m13/words-clock-before.txt)). The daemon writes in what she would have sent by her own clock. Now it is 246 to 276 ms for every way of speaking we try ([`words.txt`](evidence/m13/words.txt)). With 5 of 100 packets lost at each machine, 82 of 2,001 calls failed before these two changes and none of 2,002 after ([`lossy-before.txt`](evidence/m13/lossy-before.txt), [`lossy.txt`](evidence/m13/lossy.txt)).
- Of callers who have not come to the point 16 MiB are kept, for all families of a server together, and of one caller 64 packets at most, which are put together to one when there are more. When there is no room, the slowest is refused and not whoever comes next. `amoeba --json family` counts them as `turned_away`, and as `damaged` the packets whose checksum was wrong: the daemon makes the sums anew, so a member could not tell.
- Whoever names no group is the first machine's, and so is every connection that was there before `adopt`. They stay with her in every division.
- A new group goes to the member with the fewest callers. While a division is decided, newcomers to the groups that may move wait with the daemon.
- Whoever dials from a port that has an entry may have had another connection there. The daemon asks the member who had it whether it is over. When her guest service does not answer, it believes the caller, whose own kernel gave the port out anew.
- A SYN makes no entry: 300,000 of them in 0.8 s, from callers who are not there, left none ([`flood.txt`](evidence/m13/flood.txt)).

What it cannot do: the caller has to speak first, and unencrypted. SSH servers speak first. In TLS only the server's name can be read, and `PATTERN` does not know TLS. Only the first request of a connection counts: with a proxy in front that sends requests for several rooms through one connection, rooms are not kept whole. The pattern has to see where the name ends, or the caller has to hang up. The name has to come within the first 8 KB, and within 30 seconds of the first word, or the caller is refused. One who says nothing for one to two minutes after dialing, and then speaks, is refused as well: the cookie is too old.

`e2e/asked.py` tries it, `e2e/one-port.py` tries what it rests on, and `e2e/outside.py rooms` tries it with callers from another network.

### A family that keeps something

Both halves have every group's memory and files as they were at the division. The one who has the group goes on with it, and the other's copy grows old. Nothing brings the two together again. So when a daughter retires, what her groups changed since her division goes with her: her memory ends, her disks are deleted, and who comes next to such a group finds it at another member, in the state of a division. That is right for a game whose rooms begin anew anyway, and wrong for a world that people build in.

- `adopt --stateful` says that the family keeps something. `amoeba watch` divides it as before, and retires nobody. `retire DAUGHTER` is refused, with `--drain` too, and the answer says how many groups she has. `retire DAUGHTER --lose-state` does it. A family adopted without it behaves as it always did.
- No group of such a family is forgotten when nobody is in it, also when the server hardly has room for more groups. Its next caller would be led to whoever has the fewest callers, and that may be a member with an old copy.
- `adopt` names the ports whose connections belong to no group. Whoever dials there again may get to the other half.
- A daughter who dies takes along what she alone had, `--stateful` or not. The first machine is the door, and with her the whole family ends. Whatever must not be lost has to be saved outside, as with one machine.
- The callers of a daughter who dies are cut off, and hear of it as soon as they say or repeat something: the first machine's kernel does not know them and resets them. Whoever has nothing to repeat is not told. That is so for one who only listens, and for one whose question she had acknowledged, with something else she said, but not answered yet. They wait until they say something new or their keepalive does, as with any server that dies.
- Amoeba does not move a group back, and does not copy its files: it does not know which of them are the group's. The program can: `on_gone` runs in the mother when it is too late, so save before the order to retire.

`e2e/state.py` shows both, with rooms that remember a number in memory and in a file.

### A game with rooms

`e2e/rooms.py` tries groups with a game that has eight rooms and tells every player in each tick how many are in the room (`docs/evidence/m11/`).

### Help for programs that want it

A program needs none of this to be divided. The commands stand in the config of the guest service, which the machine gets when she is made:

```sh
vx machine create ... --service amoeba --config 'amoeba={
  "before_division": {"command": ["/bin/sh", "/pause"], "seconds": 5},
  "after_capture":   {"command": ["/bin/sh", "/resume"], "seconds": 5},
  "after_division":  {"command": ["/bin/sh", "/resume"], "seconds": 5},
  "on_born": ["/bin/sh", "/wake"],
  "on_settled": {"command": ["/bin/sh", "/follow"], "seconds": 20},
  "on_gone": {"command": ["/bin/sh", "/forget"], "seconds": 5}}'
```

Each runs where the program runs, in its namespaces, with `AMOEBA_FAMILY` (the address), `AMOEBA_GENERATION` (the daughter's) and `AMOEBA_DIVISION` set. The last is a number no other division of the family has: all daughters of the first machine have the same generation.

| | Runs | Besides | If it fails |
|---|---|---|---|
| `before_division` | in the mother, before the gate shuts | | there is no division, and `after_division` runs |
| `after_capture` | in the mother, once, as soon as she is copied, while her daughter is started. Nothing it does is in the daughter. It does not run if the division is called off before that, or if the daemon dies | | a remark. `after_division` runs all the same |
| `after_division` | in the mother, once: as soon as the gate is open, or the division is called off. Her guest service runs it by itself if the daemon dies in between | `AMOEBA_OUTCOME`: `divided`, `called-off`, or `unknown` when nobody came to say. Then it runs once more when a daemon is back that knows. `AMOEBA_DAUGHTER` and `AMOEBA_DAUGHTER_ADDRESS` | a remark on the division |
| `on_born` | in the daughter, before the gate opens. Callers wait for it, 2 seconds at most, and then it runs on | | a remark |
| `on_settled` | in the daughter, when her copies of the other half's connections are gone | `AMOEBA_MOTHER` and `AMOEBA_FIRST`: where she can call her mother, and the first machine | a remark |
| `on_gone` | in the mother, when a daughter has retired or died, also if that was while no daemon ran. In the first machine, if the mother is gone too | `AMOEBA_DAUGHTER`, and the `AMOEBA_DIVISION` she came by | it runs again every 5 seconds until it does not. When you let go of the first machine it is waited for, for 10 seconds, and the answer names whoever she could not be told of |

A command with `seconds` is killed when they are over, with all that it started, and that counts as failing. It gets 5 when nothing is said, and 60 at most. `before_division` runs before anybody waits, so it lengthens no silence, unless it makes the program itself wait: that lasts until `after_capture` has run, or `after_division` if there is no such command. The three never overlap and never change places, also when the daemon dies in between.

Without an `after_capture` everything is as it was before there was one. The demo from one machine to eight went no worse with it either: the longest that any of 2,000 players heard nothing was 1.9 s without the command in the code, 1.8 s with it and not asked for, and 1.9 s asked for, each the middle one of four or five runs ([`demo.txt`](evidence/m31/demo.txt)). A program has to ask for it all the same, because only its author knows what has to stand still.

**A program that must not act twice** stops in `before_division` and goes on in `after_capture`. Her daughter wakes with everything as `before_division` left it, so she still stands, and goes on when her own commands say so. `after_capture` comes when the point is written, and not when virtax has answered the call for it: that answer says that there shall be a point, and for a few hundredths of a second more what the mother does is in her daughter too. If the division is called off after the capture, the mother has gone on already, the daughter is destroyed, and `after_division` says `called-off`. So `after_division` has to do again whatever `after_capture` may have left undone, and must do no harm where it was done. While `on_settled` and `after_division` run, the family is looked after as always: whoever is gone is noticed, and newcomers come to the daughter too.

**Who moved.** Before the first copy is reset, `/run/amoeba/moved` is there in both halves:

```json
{"half": "mother", "family": "10.64.0.3", "generation": 2, "callers": ["10.64.0.4:41000"]}
```

`callers` are those the other half has, as this half's program knows them. Their connections end here in a moment, and they go on there. The arena reads it when a player's connection ends, and tells nobody that they are gone. While one half writes it down, nothing of it is reset. If it cannot be written, the copies are reset all the same and the division has a remark.

**Calling the mother.** A daughter cannot call the first machine at the first machine's own address: that is the family's, and she holds it herself, so she reaches herself. Give the machine a second net when you make her (`--net eth1=NETWORK`), and name the first one when you adopt her (`--net eth0`). Every daughter gets one too, and no caller comes in there. Then `AMOEBA_FIRST` is the first machine's address on it, and the daughter has a route there: without one virtax would drop what a program says that way, unless the program binds to its own address on that net first. A daughter who divides has an address of her own on the first net already, so `AMOEBA_MOTHER` is that. Both are empty when there is no such address, and for one who is isolated. They are good from `on_settled` on and not before: until her copies are gone the daughter may have borrowed that very address. Then `/run/amoeba/born` has them too:

```json
{"family": "10.64.0.3", "generation": 2, "mother": "10.64.0.6", "first": "10.64.1.2"}
```

`e2e/helped.py` tries all of it, and `e2e/postgres.py gone` tries `on_gone` with every way a daughter can end. [Dividing a Postgres](postgres.md) uses it.

### What the gate is for

TLC finds this in `model/Division.tla` when the gate is left out, with a single byte:

1. The mother is captured. She has said nothing yet.
2. She says her first byte. The caller hears it, and acknowledges it.
3. The daughter is born from the capture and is given the connection. As far as she knows, nothing was ever said on it.

The caller has a byte that his machine never sent. When she says her own first byte, he takes it for the one he has and drops it, and she ignores what he acknowledges, because she did not send it. Neither end closes, and neither gets any further. The rig shows the same with real kernels: without the gate, all 30 connections that were talking are lost: 29 heard nothing more until the test ended, and one was cut off.

With the gate, TLC goes through all states of the model, with two bytes each way, packets that are late, lost, repeated or out of order, and divisions called off at any point, and finds no such end.

It finds none either when the gate is shut only towards the callers. So that is the half a connection needs. The other half is for the program: a request that reached the mother after the capture would be carried out by her, although nobody hears her answer, and then again by the daughter, when the caller repeats it. This is made rare, not impossible: a request that lay unread in the mother's memory at the capture is read in both halves.

## Bugs

- The family address is the first machine's. All callers' packets come in at her tap, so she has to live as long as the family does.
- All members run on one worker.
- TCP over IPv4 only.
- `model/Division.tla` is about one connection. That a group stays whole is tested, not modelled.
- virtax keeps memory in layers, one more per capture, and refuses a capture that would put more than 64 on top of each other. It merges those that no other machine shares, so they do not pile up: not in 1,000 divisions with daughters who came and went, nor in 80 more while one old daughter stayed (`docs/evidence/m5/`).
- What a program inside a container of the machine holds is reset only once it says something: such sockets are not provoked.
- Generators made between the search for them and the capture are found by a second search, which ends a moment after the daughter has begun to work.

## See also

`docs/isolate.md`, for a division that moves one caller. `docs/pause.md`, for how long callers wait. `fork(2)`, `virtax` points, `bpf/amoeba.bpf.c`, `model/Division.tla`
