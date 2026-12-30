<!-- SPDX-License-Identifier: Apache-2.0 -->
# Design

How Amoeba divides a running machine, why the result is correct, and what that rests on. Terms are defined [in the index](README.md#terms), the commands in the [manual](divide.md), and the measurements in the [evaluation](evaluation.md).

- [The problem](#the-problem)
- [The parts](#the-parts)
- [The course of a division](#the-course-of-a-division)
- [What becomes of a packet](#what-becomes-of-a-packet)
- [The invariant and the model](#the-invariant-and-the-model)
- [Why each step is needed](#why-each-step-is-needed)
- [State](#state)
- [Groups that are named in the request](#groups-that-are-named-in-the-request)
- [What a copied machine needs besides its connections](#what-a-copied-machine-needs-besides-its-connections)
- [When something fails](#when-something-fails)
- [Decisions, and what speaks against them](#decisions-and-what-speaks-against-them)

## The problem

virtax can take a snapshot of a running machine, a *point*, and start another machine from it. Both then hold the same memory, and so the same TCP sockets. The client at the other end of each connection exists once.

If both machines keep using the connection, the client receives two streams that agree up to the snapshot and differ afterwards. If the copy gives all of them up, it has no load: whoever is connected stays with the original, however busy that is. A load balancer in front does not help either. It distributes new connections, and a game, a stream or a shell stays connected for hours.

A division has to give each open connection to exactly one of the two machines, and it has to do so

1. without a change to the program, the guest kernel, the client or virtax;
2. without either end losing, repeating or inventing a byte;
3. so that it can be abandoned at any step until the new machine has taken over;
4. with a pause short enough for the client not to give up.

The hard part is the second. What a machine sent after the snapshot is unknown to its copy. If the client received any of it, the copy can never continue that connection, because the client acknowledges bytes that the copy has not sent.

## The parts

<!-- figure where -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/where-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/where-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/where-dark.svg">
  <img src="figures/where.svg" width="760" alt="Callers reach a family at one TCP address. Their packets arrive at the tap of the first machine, called the door. Two eBPF programs of Amoeba are attached to the tap of each machine: to_guest for packets to the machine, and from_guest for packets from it, ahead of virtax's own program. Packets of the daughter's callers are redirected from the door to the daughter's tap and back. The daemon amoebad records in eBPF maps which member owns which connection, holds packets while a gate is shut, and asks virtax through its public API for a snapshot and for a machine started from it. The guest service newborn runs in each machine beside the program.">
</picture>

**Where Amoeba sits.** Green is Amoeba, the rest is there without it. virtax is not changed: Amoeba uses its public API and attaches its programs ahead of virtax's own at each tap. A *family* is a machine and all that descend from it. The packets of all its callers (its clients) arrive at the tap of the first machine, its network interface on the host. In this role it is the *door*. In the code: [the eBPF programs](../bpf/amoeba.bpf.c), [the daemon](../crates/amoebad/src), [the guest service](../crates/newborn/src).
<!-- end of figure -->

| Part | Where it runs | What it does |
|---|---|---|
| `amoebad`, the command and daemon `amoeba` | on the server | takes a division through its steps, holds packets while a gate is shut, resets strays, watches load, records families in `/run` |
| `to_guest` and `from_guest`, two eBPF programs | at the tap of every member, as tcx programs ahead of virtax's own | decide for each packet which member it belongs to |
| `newborn`, a virtax guest service | in every machine, beside the program | gives the daughter the family address and new seeds for its random number generators, lists the machine's sockets, runs the program's own commands if it has any |
| virtax 0.1.24, not changed | on the server | takes points, copies disks, starts machines, calls the guest service, filters what a machine sends |

virtax is used through its public API, with two exceptions, both read-only or additive. The eBPF programs are attached to virtax's taps, ahead of virtax's own program, a place that virtax does not offer officially. boxd told us that it plans tc plug points in the network path, which would suit them better. And the daemon asks virtax's host module how much of a machine's memory is not in any point yet, in the way virtax's own programs ask ([limits](limits.md#virtax-and-the-server)).

Inside the machine three things are ours: the guest service runs beside the program, it writes new state into the random number generators in the daughter's program memory, and with `--group-by` it sets [two parameters of the kernel](group-by.md#what-adopt-changes-in-the-machine).

The eBPF programs change hardware addresses and nothing else. IP addresses, ports, sequence numbers, checksums and payload stay as they are. So packets that the host has yet to segment or to checksum pass through as they are, and virtax's own program, which runs after ours, sees ordinary packets of the first machine.

## The course of a division

<!-- figure course -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/course-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/course-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/course-dark.svg">
  <img src="figures/course.svg" width="760" alt="The gate is shut for 390 ms at the median of 20 divisions, 356 ms at least and 436 ms at most. Of this, virtax takes 341 ms to start the daughter and answers the capture call after 2.5 ms. The mother runs on after the capture. Callers that stay continue throughout. Callers that move receive nothing while the gate is shut, and then hear from the daughter.">
</picture>

**The course of one division, to scale.** v0.4.1, virtax 0.1.24, `amoeba-2`, 16 processors, its host not busy: 20 divisions one after another, with 200 callers connected and 100 of them moving. The gate is shut for 390 ms at the median and 436 ms at worst, and most of that is virtax starting the daughter. The gap in the line of the mother is the capture call, 2.5 ms at the median. How long the mother stands still for it was not measured by itself. Callers that stay are drawn as continuing. How much they notice is measured in the evaluation. Raw output: [every step of the 20](evidence/m44/steps.txt), [the test](evidence/m42/pause.txt).

<details><summary>The numbers</summary>

| Step | What happens | p50, ms | worst, ms |
|---|---|---|---|
| estimated | is the disk fast enough for the memory that has to be written | 25.7 | 46.1 |
| searched | the guest service notes the family address and finds the random number generators in memory | 87.8 | 120.5 |
| forgotten | the kernel forgets closed connections (only at ports with groups that are asked for) | 0.0 | 0.0 |
| written ahead | a first snapshot, so that the second has little to write | 47.6 | 88.5 |
| listed | which connections there are, and which of them move | 64.3 | 75.2 |
| **gate** | the moving connections are held | 0.2 | 0.5 |
| **capture** | virtax copies memory and disks at one instant | 2.5 | 4.7 |
| **point ready** | virtax has written the snapshot | 32.8 | 39.0 |
| **disks** | the disks are copied | 2.4 | 3.2 |
| **placed** | virtax accepts the daughter | 1.7 | 4.8 |
| **running** | virtax starts the daughter; its guest service takes the family address and new random numbers | 340.6 | 378.1 |
| **born** | the guest service reports how that went | 10.0 | 17.8 |
| **admit** | the daughter becomes a member of the family | 0.1 | 0.2 |
| **open** | the connections change their owner, and held packets are delivered | 8.7 | 25.1 |
| told | both programs are told which callers moved | 95.8 | 113.4 |
| reap | stray copies are reset, in rounds 600 ms apart | 627.1 | 635.0 |
| release | borrowed addresses and both snapshots are given back | 26.2 | 31.2 |

Bold: while the gate is shut. The median of a sum is not the sum of the medians.

</details>
<!-- end of figure -->

Up to the opening a division can be called off. From the opening on there is no way back, for each connection by itself.

#### 1. Prepare

The daemon estimates how long the disk needs for the mother's memory, and refuses the division when that is too long ([why](divide.md#when-the-disk-is-slow)). The guest service in the mother notes the family address, so that the daughter starts with it, and finds the random number generators in memory that the daughter has to seed again. At ports whose groups are named in the request, the kernel is made to forget connections that are closed already. Then the memory is written to virtax's pool ahead of time, as a point that nobody uses, so that the point that counts has only the rest to write. If much has changed meanwhile, this is repeated, up to three times in all.

#### 2. Gate

If the mother has groups, the first packets of new callers to them are held from here on, so that nobody joins a group between the count and the gate. The daemon asks the guest service which connections there are, and chooses the half that moves: every second connection, or whole groups. Then each of the moving connections is marked `GATED` in the map `OWNERS`. From this moment none of their packets passes, in either direction.

- What callers send is held by the daemon.
- What the mother sends is dropped. The daughter has all of it in its copied memory, and sends it itself.

Connections that stay are not touched.

#### 3. Capture

virtax takes the point: memory and disks at one instant. The mother is stopped for it and runs on. virtax answers the call after 2.5 ms at the median and 4.7 at worst, but that answer only says that there will be a point. How long the mother stands still we have not measured by itself. In an early run, with virtax 0.1.21 and four callers that ask without a pause, no caller received nothing for longer than [31 ms](virtax-notes.md#what-a-division-rests-on).

#### 4. Birth

virtax starts the daughter from the point. Its tap exists long before it runs, and our programs are attached to it meanwhile. If it did send something earlier, virtax's own program would drop what comes from the family address. Only `isolate` checks that nothing was sent before. virtax then calls the hook of the guest service: it puts the family address on the loopback interface, makes the daughter ask for hardware addresses in its own name, and seeds the generators again. The daemon records the daughter as a member. The daughter begins to send at once. What it sends on a moving connection is held as well.

#### 5. Open

For each moving connection the entry in `OWNERS` gets a new owner, the daughter. Each entry is written in one step, so a packet finds either the shut gate or the new owner. Then the held packets are delivered: those of the callers to the daughter, and those of the daughter to the callers.

#### 6. Reap

Each half still has sockets for the other half's connections. Such a socket is a *stray*. No packet of a stray reaches a caller, but the program would keep it until its own timeout. So the daemon sends each stray an acknowledgement with a meaningless number. The kernel answers that with the numbers it expects, and with these the daemon sends a reset that the socket accepts. To the program it looks as if the caller had hung up. This goes on in rounds until none is left: a kernel answers such a packet at most every half second.

#### 7. Release

The daughter gives back addresses it had only borrowed, and both points are removed.

The journal of the daemon and the table under the figure name finer steps. *Prepare* is `estimated`, `searched`, `forgotten` and `written ahead`; *Gate* is `listed` and `gate`; *Capture* is `capture` and `point ready`; *Birth* is `disks`, `placed`, `running`, `born` and `admit`; *Reap* is `told` and `reap`.

## What becomes of a packet

<!-- figure packet -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/packet-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/packet-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/packet-dark.svg">
  <img src="figures/packet.svg" width="760" alt="Three panels. Before: callers A and B exchange packets with the mother through its tap. While the gate is shut: A continues. Packets from B are held by the daemon, packets from the mother to B are dropped, and the daughter is being started. After: A still talks to the mother. Packets from B arrive at the door and are redirected to the daughter's tap, the daughter's answers leave at the door, and what the mother's copy of the connection sends is dropped.">
</picture>

**The path of a packet before, during and after a division.** Caller A stays with the mother, caller B moves. Only hardware addresses are rewritten, and only in packets that are redirected to another tap. IP addresses, ports, sequence numbers and payload stay as they are. In the code: [what decides it](../bpf/amoeba.bpf.c), [the steps](../crates/amoebad/src/divide.rs).
<!-- end of figure -->

All packets of callers arrive at the tap of the first machine, the *door*, because the family address is that of the first machine. The program `to_guest` looks up the connection there and leaves the packet alone, holds it, or redirects it to another member's tap. The program `from_guest` does the same for the way back.

<!-- figure states -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/states-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/states-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/states-dark.svg">
  <img src="figures/states.svg" width="760" alt="A connection is LIVE and owned by the mother. When the gate shuts it becomes GATED: packets to the machine are held, packets from the mother are dropped, packets from the daughter are held. When the gate opens it is LIVE and owned by the daughter, and this cannot be undone. If the division is called off, it is LIVE and owned by the mother again. A new connection whose request names a group is COMING until the member that has the group answers it.">
</picture>

**The states of one connection.** Each connection has one entry in the map `OWNERS`, and only packets of its owner reach the caller. A division changes this entry, separately for each connection. In the code: [the map and what each state does](../bpf/amoeba.bpf.c), [what changes it](../crates/amoebad/src/programs.rs).
<!-- end of figure -->

These two tables have the main cases (`bpf/amoeba.bpf.c`). Not in them are packets of the daemon, which carry a mark and pass, the state `COMING` of a connection whose request is being read, and a SYN from a port that still has the entry of an earlier connection. `make decide` runs the compiled programs on these cases too. What is left to virtax is judged next by virtax's own program.

On its way to a machine:

| The packet | What becomes of it |
|---|---|
| is not TCP to the family address, or an ICMP error about it | left to virtax |
| is a SYN to a port whose groups are named in the request | goes to every member. No entry is written |
| acknowledges the answer to that, without data | dropped. The sequence number with which the caller begins is remembered since its SYN |
| carries the first data after that | goes to the daemon. Once the name is complete, the data goes to the member that has the group, and an entry is written |
| is a SYN to a port of a group that is moving | held |
| is a SYN to a port of a group | goes to the member that has the group, and an entry is written |
| is a SYN to a port named by itself | goes to the member with the fewest callers, and an entry is written |
| belongs to a connection without an entry | left to virtax: it is the first machine's |
| belongs to a connection behind a gate | held |
| belongs to the connection of a member | goes to the tap of that member |

On its way from a machine:

| The packet | What becomes of it |
|---|---|
| has the member's own address as sender | left to virtax. If the member is isolated, dropped unless it is ARP |
| belongs to a connection behind a gate | dropped if the mother sends it, held if the daughter does |
| belongs to a connection of this member | leaves at the door, as if the first machine had sent it |
| answers a SYN to a port whose groups are named in the request | leaves at the door if this is the member chosen to answer, otherwise dropped |
| belongs to a connection without an entry, at the door | left to virtax |
| is anything else | dropped: it is a stray's. The daemon learns from it which number a reset must carry |

## The invariant and the model

At every moment each connection has one owner, the member whose packets reach the caller. For the owner and the caller, this has to hold:

> What one end believes delivered, the other end has received. And no end has received what the other never sent.

If it is violated, the connection hangs for good, because no end sends again what it believes delivered. TCP keeps the invariant between two machines. A division has to keep it while one of the two is replaced by an older copy of itself.

**Why the gate keeps it.** Between the shutting of the gate and the capture, nothing the mother sends reaches the caller. So at the capture, everything the caller has received from the mother was sent before the gate, and the copy knows of it. Nothing that arrives at the mother after the capture is acknowledged to the caller, because the acknowledgement is dropped too. When the gate opens, the daughter and the caller are in the state of two ends between which some packets were lost, and TCP repairs that by itself.

**What happens without it.** TLC, the model checker for TLA+, finds this in [`model/Division.tla`](../model/Division.tla), with a single byte:

1. The mother is captured. It has sent nothing yet.
2. It sends its first byte. The caller receives and acknowledges it.
3. The daughter starts from the capture and gets the connection. In its memory nothing was ever sent on it.

The caller has a byte that its new peer never sent. When the daughter sends its own first byte, the caller takes it for the one it has and discards it. The daughter ignores the caller's acknowledgement, because it did not send that byte. Neither end closes, and neither makes progress.

| Gate | States | Result |
|---|---|---|
| shut in both directions, two bytes each way | 195,777 | the invariant holds in all of them |
| shut only towards the callers | 201,356 | it holds |
| shut only towards the machines | stops at the first violation, after 325 | violated |
| none | stops at the first violation, after 330 | violated. The shortest way there has [seven states](evidence/m6/model.txt) |

`make model` prints this ([output](evidence/m13/model.txt)). TLC searches in parallel, so how many states it has seen at the first violation differs from run to run (367 and 395 in another). The second row says that the connection needs only half of the gate. The other half is for the program: a request that reaches the mother after the capture would be carried out by it, although nobody receives its answer, and then again by the daughter when the caller repeats it. This is made rare, not impossible: a request that lay unread in the mother's memory at the capture is read in both halves.

**What the model covers.** One connection, both directions, while its machine is divided. Packets may be late, repeated, out of order or lost. What passed the gate before it shut may still be in a queue in front of the machine, and is copied with it. The division may be called off at any step. The stray is reset at any time after the opening. Checked are the invariant above and that no packet of the mother reaches the caller after the opening.

**What it does not cover.**

- *Opening and closing a connection.* It has no SYN, FIN or RST, and nothing of [groups that are named in the request](#groups-that-are-named-in-the-request). These are tested, not modeled.
- *Progress.* It shows that no end gets stuck by a false belief, not that a connection continues within some time.
- *Size.* Two bytes each way, no sequence numbers that wrap, no window, no timestamps. PAWS, which discards packets with an old timestamp, has cost us [a real defect](group-by.md) that no model of ours could have shown.
- *Several connections.* Choosing halves and keeping groups whole is ordinary code with unit tests.
- *The daemon.* That it may die at any step is [tested](#when-something-fails).
- *The code.* The model was written by hand beside the eBPF programs, and nothing derives one from the other. `make decide` ties them together line by line, the rig (`make rig`) with real kernels, and the test list (`make e2e`) on virtax.

## Why each step is needed

The steps in this figure were left out on virtax, one at a time, in a division that a script does by hand with the same eBPF programs ([more about these runs](virtax-notes.md#the-steps-left-out-on-real-virtax)). The daemon has no switch for that.

<!-- figure ablation -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/ablation-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/ablation-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/ablation-dark.svg">
  <img src="figures/ablation.svg" width="760" alt="Nothing left out: 80 of 80 connections continue, 0 hang, 0 dead copies are left in the mother and 0 in the daughter. No gate: 50 of 80 connections continue, 30 hang, 0 dead copies are left in the mother and 0 in the daughter. No family address in the daughter: 40 of 80 connections continue, 40 hang, 0 dead copies are left in the mother and 41 in the daughter. No rule for its ARP questions: 40 of 80 connections continue, 40 hang, 0 dead copies are left in the mother and 41 in the daughter. No reap: 80 of 80 connections continue, 0 hang, 10 dead copies are left in the mother and 10 in the daughter.">
</picture>

**What breaks when a step is left out.** One run of `e2e/by-hand.py --skip STEP` for each row, all on `amoeba` with virtax 0.1.21. Of 80 connections, 60 exchange data and 20 are silent; 30 and 10 of them were to move. Without the gate, the family address or the ARP rule, all 30 that exchange data and move are lost. The 41 dead copies in the daughter are those of the connections that stayed: 40 of the test and one more that the machine had open. Five more runs without the gate, with virtax 0.1.23, lost the same 30 each time: 30, 4, 11, 0, 0 were cut off by a reset, and 0, 26, 19, 30, 30 received nothing more ([raw output](evidence/m25/without-gate.txt)). Raw output: [nothing left out](evidence/m1/direct.txt), [no gate](evidence/m1/without-gate.txt), [no address](evidence/m1/without-address.txt), [no arp](evidence/m1/without-arp.txt), [no reap](evidence/m1/without-reap.txt).

<details><summary>The numbers</summary>

| Left out | Continue | Cut off | Exchanged data, received nothing more | Silent, got no answer | Dead copies in the mother | in the daughter | Raw output |
|---|---|---|---|---|---|---|---|
| Nothing left out | 80 | 0 | 0 | 0 | 0 | 0 | [m1/direct.txt](evidence/m1/direct.txt) |
| No gate | 50 | 0 | 30 | 0 | 0 | 0 | [m1/without-gate.txt](evidence/m1/without-gate.txt) |
| No family address in the daughter | 40 | 0 | 30 | 10 | 0 | 41 | [m1/without-address.txt](evidence/m1/without-address.txt) |
| No rule for its ARP questions | 40 | 0 | 30 | 10 | 0 | 41 | [m1/without-arp.txt](evidence/m1/without-arp.txt) |
| No reap | 80 | 0 | 0 | 0 | 10 | 10 | [m1/without-reap.txt](evidence/m1/without-reap.txt) |

</details>
<!-- end of figure -->

*Open* was measured by itself, with a daemon that throws away what was held, over 20 divisions with 200 callers connected. Callers then wait for their own retransmission timer: the answer to a request comes after 415 ms at p50, not 367. The longest silence hardly differs, 467 ms at worst instead of 433 ([pause.md](pause.md#opening-by-itself)). So the held packets save time, not connections.

What the other steps are for:

| Step | Without it |
|---|---|
| Write ahead | Nothing breaks. The gate stays shut while all of the mother's memory is written, not only what changed since: when it was added, the silence went from 412 to 406 ms at p50 and from 639 to 463 at p99, and a machine that uses 2 GiB could not be divided at all ([pause.md](pause.md#one-at-a-time)) |
| Hold new callers to groups before counting | A caller that connects between the count and the gate would be with the mother, and the rest of its group with the daughter. We have not tried this one |
| Seeds for the daughter | Both halves draw the same random numbers: 130 of 130 in a warm Node ([virtax-notes.md](virtax-notes.md#randomness)) |
| Attach our programs while the daughter is being started | virtax drops what the daughter sends from the family address. Attached afterwards, it took 40 ms more |

## State

Nothing is synchronized. Both halves start with the same memory and the same disk, and from then on each goes its own way.

- **A room continues in one half**, with all its players. The other half has a copy of it too, which runs on without callers. No caller sees both, so for each caller there is one history.
- **Callers that affect each other are one group**, and a group is never split. The operator says who belongs together, since Amoeba cannot know. If all callers share one world, that world is one group and stays in one machine.
- **Where one half needs what the other does, it has to follow it**, and the program or its setup does that: [a Postgres](postgres.md) whose second half is a copy for readers, [a room with thousands of watchers](watchers.md), and [one world in several machines](one-world.md).
- **What the rooms of a daughter changed exists only there.** When the daughter retires, it is lost, unless it was saved outside the machine. In a family adopted with `--stateful`, no daughter is removed without [an explicit order](divide.md#a-family-that-keeps-something).

## Groups that are named in the request

Callers that affect each other have to stay on one machine. A *group* is moved whole or not at all. If each group has a port, the SYN says which group a caller wants, and everything above applies.

Many servers have all rooms behind one port. Then the group is known from the request, for instance `GET /room/7`, and a request comes only after the handshake. Somebody has to complete the handshake before anybody knows which member it is for.

Linux can answer a SYN without storing anything: the state is encoded in the initial sequence number with a secret, a *SYN cookie*. The secret lies in the kernel's memory. A division copies that memory. So the halves have the same secret, and either half can continue what the other began, with unmodified kernels and without any transfer of state. [group-by.md](group-by.md) describes the mechanism, a recorded handshake, and the cases that made it hard: clocks that differ, retransmitted SYNs, requests in pieces, and connections closed shortly before.

## What a copied machine needs besides its connections

- **An identity.** The daughter has a virtax id and an address of its own. It holds the family address as well, and does not answer ARP requests for it.
- **Random numbers.** virtax gives the daughter's kernel new random numbers. OpenSSL 3 and BoringSSL keep generators in the memory of the process, and these would continue alike in both halves. The guest service finds them and has them draw new seeds. A generator that a program seeded itself is not covered: [what is, and what Java does](divide.md#what-java-draws).
- **Time.** virtax sets the daughter's clock. It also sets the mother's after each pause, and that can go [a little back](virtax-notes.md#a-clock-that-goes-back).
- **Two programs that make sense.** Timers, queue consumers and calls to the outside exist twice from the division on. No mechanism can decide whether that is right. A program that needs to know can have [commands run before and after](divide.md#help-for-programs-that-want-it).

## When something fails

| What | What happens |
|---|---|
| virtax refuses the capture, a disk or the start; the daughter does not start or reports that it is not ready | The division is called off. The daughter is destroyed, the mother keeps every caller and receives what they sent meanwhile |
| The gate cannot be lifted when a division is called off | The callers behind it wait. The message says how many, and the daemon tries again twice a second |
| The gate is shut for 5 seconds, or 65 with `isolate` | The same |
| The daemon dies while a gate is shut, or ends itself because a part of it has failed | Connections behind it wait. The next daemon opens the gate again, destroys what was not finished, and the mother keeps every caller |
| The daemon dies at another time | Connections continue: the eBPF programs and their maps are pinned. Nothing divides, and new callers are distributed by the last counts |
| The guest service of a member does not answer | Its strays wait. No other member waits for it |
| Both ends lose the packets that were held (they exceed the buffer) | Their senders retransmit them |
| The daughter dies before the gate begins to open | The division is called off, and the mother keeps every caller |
| The daughter dies while the gate opens or later in the division | The callers that were to move are cut off, and the answer says that it died. The mother keeps the others |
| The daughter and the daemon die together | The same. The next daemon first resets the mother's old copies of the connections that had moved, so that no caller goes on with a half that is behind |
| Whoever ordered the division dies | The daemon finishes it |
| A daughter dies at another time | Its callers are cut off as with any machine that dies. Its groups continue at another member, [as they were at the division](divide.md#a-family-that-keeps-something). Its machine and disks are removed, unless the family was adopted with `--stateful` |
| The first machine dies | The family ends: every packet arrives at its tap |

Each of these has a test in `e2e/`: `divide.py` for the first four, `unreachable.py` for the guest service, `family.py` for members that die, `deaths.py` for deaths at every step of a division ([what it found](deaths.md)). What is recorded and must not wait for a disk is in `/run`, which is memory: a daemon that waited for `fsync` once kept a gate shut for 8.8 seconds ([how it was found](pause.md#what-is-left)).

## Decisions, and what speaks against them

| Decision | Why | What it costs |
|---|---|---|
| Decide in eBPF at the taps, not in a proxy | A proxy ends the caller's connection and opens another, so it has to be in place before the caller connects, and it copies every byte. At the tap the connection stays end to end | Every packet of a daughter's caller crosses the first machine's tap. The first machine has to live as long as the family |
| Rewrite only hardware addresses | Checksums and segmentation offload stay valid. virtax's own rules still apply | All members have to be on one server |
| `OWNERS` is a plain hash map, not an LRU | An entry that is evicted silently would give a daughter's connection back to the first machine | The map can be full, at 262,144 connections. New callers to a daughter's group are then dropped or turned away, and counted |
| No entry means the first machine | Callers from before `adopt`, and connections the machine opens itself, need no entry | |
| Reset strays from outside | The guest kernel and the program need no change, and the program sees an ordinary reset | Up to a few rounds of 600 ms after the division |
| Drop what the mother sends behind the gate, instead of holding it | The daughter sends the same bytes itself | If the division is called off, the caller waits for the mother's retransmission timer |
| Share the secret of SYN cookies instead of moving sockets | No state is transferred, and no kernel is changed | `tcp_syncookies=2` in the machine, callers must send first, and clocks must be less than a minute apart |
| Call a division off when the gate has been shut for 5 seconds | Whoever waits longer is better off with the mother | Under a slow disk a division may be refused or called off |
