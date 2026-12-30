<!-- SPDX-License-Identifier: Apache-2.0 -->
# Questions

What two critical readers asked after reading this repository, one who had never seen it and one who did not believe it. Where the answer is "we have not measured that", it says so.

## Is the result real?

**Did one connection really outlive many divisions?** It outlived seven. In the demo 2,000 players connect once and stay connected while one machine becomes eight, and a room moves up to three times ([three runs](evidence/m42/demo-1.txt), none lost). The 1,000 divisions show something else: that a division goes well again and again while connections are being opened and closed. Their callers dial again every 1 to 3 seconds. Until 30 December 2026 our documents said that 800 connections were *held* through all 1,000. That was wrong, and [both are now described as they are](evaluation.md#are-connections-kept).

**How many connections have moved at all?** With v0.4.1: 3,000 in each of three demos, 2,000 in the 20 divisions of the pause test, and 19,587 in the 987 divisions of the soak [whose journal we have](evidence/m44/gates.txt).

**Would you notice a lost or repeated byte?** A lost, repeated or changed message, yes. Each answer has a number and a running hash of all requests of that connection, and each message that the server sends unasked has a number. The padding of an answer, 40 of its 64 bytes, is not compared ([`rig/callers.c`](../rig/callers.c)).

**Is any of it recorded or simulated?** The tests run on virtax with real sockets. The animation in the README is a recording, and says so. The [live page](https://halves.amoeba-2.boxd.sh) divides a machine when you press the button.

**Which runs failed?** [All that say something about Amoeba](evaluation.md#runs-that-failed) are in the evaluation, all others in the [notebook](numbers.md).

## Is it correct?

**Why is it enough to stop half of the packets for a moment?** Because the copy and the original agree on each connection up to the snapshot. As long as the caller receives nothing that the mother sent after it, the daughter's memory is a true account of what the caller has. [The invariant](design.md#the-invariant-and-the-model) says this exactly.

**Then only what the mother sends has to be stopped. Why also what the caller sends?** For the connection it would not be needed, and the model shows that. It is there for the program: a request that reaches the mother after the snapshot would be carried out by it, and again by the daughter when the caller repeats it.

**So can a request be carried out twice?** Yes, if it lay unread in the mother's memory at the snapshot. Both halves then read it. The gate makes this rare, not impossible ([design](design.md#the-invariant-and-the-model)).

**Does the ablation say something about the released daemon?** Only indirectly. It was done with a script that performs a division by hand, with the same eBPF programs, on virtax 0.1.21 and, for the gate, 0.1.23. The daemon has no switch to leave a step out. What the daemon does under faults is tested by [the 54 tests](evidence/m42/list-3.txt).

**What does the model leave out?** Opening and closing a connection, several connections, sequence numbers that wrap, timestamps, and time. [The list](design.md#the-invariant-and-the-model) stands with the model.

## What does it cost?

**How long does the mother stand still?** We have not measured it by itself. virtax answers the capture call after 2.5 ms at the median and 4.7 at worst, but may hold the machine for longer. In one early run with four callers none received nothing for longer than 31 ms. In 20 divisions of v0.4.1 with 200 callers, those who stayed received nothing for 50 ms at the median and 84 at worst, against 15 and 35 without a division.

**What does the way through the first machine's tap cost?** Not measured. Each packet of a daughter's caller is redirected at that tap, on the way in and on the way out, by eBPF programs with a few hash lookups. It does not enter the first machine. We have no throughput or latency with and without it.

**How much memory does a daughter take?** Not measured. virtax keeps the memory of the snapshot beside what the daughter writes itself, so it can be more than the mother's size. When a server has no memory left, its kernel ends a machine, so [leave room](limits.md#virtax-and-the-server).

**Why not one machine with more processors?** If the program can use them, take that. The demo's game has one thread, as many game servers have. A division gives such a program a second processor without a change to it.

**Why not a load balancer and more replicas?** It distributes new connections. Whoever is connected already stays where they are, however busy that machine is ([the problem](design.md#the-problem)).

## How does it behave elsewhere?

**With callers across a network?** v0.4.1 and v0.5.0 were not measured with them. Older versions were: 100 callers from another network and three divisions, none lost ([`m25/outside.txt`](evidence/m25/outside.txt)).

**On a physical server?** Not measured. Both of our servers are virtual machines themselves, so virtax's machines run nested.

**On a busy host or a slow disk?** Worse. On a busy host 22 of 1,000 divisions were called off and the longest silence was 11.2 seconds, with no connection lost. On a slow disk a division can make a large, busy program end itself. The daemon [measures the disk first and refuses](divide.md#when-the-disk-is-slow), and that is no promise.

**With the next release of virtax?** The installer accepts only the one it was tested with, 0.1.26. The one after it, 0.1.27, does not install on our servers at all ([why](virtax-notes.md#the-upgrade-to-0126)). Two things that a division uses are no official interfaces of virtax: the place ahead of its own eBPF program at a tap, and a question to its host module, how much of a machine's memory is in no snapshot yet. [What to repeat before an upgrade](virtax-notes.md#before-an-upgrade).

## Is it safe to run?

**What runs as root, and what does it read from strangers?** The daemon runs as root, without a sandbox of systemd's. It needs to attach eBPF programs and to send packets at the taps.

- Of every connection that moves it holds packets while the gate is shut, up to 64 MiB in all, and passes them on without interpreting more than their headers.
- Only with `--group-by` does it read what a stranger sends: the first bytes of a connection, at most 8 KiB, until the pattern finds the group. The pattern is matched in time that grows linearly with the input, so no request can make it run for ever. For one caller it keeps at most 64 packets or 128 KiB, for all together 16 MiB, for at most 30 seconds.
- It is written in Rust. We have not had it audited, and there was no fuzzing.
- Its socket and the file with virtax's key are readable by root only.

**Can one machine take another's callers?** A machine cannot set the marks by which our programs recognise packets that are already checked, and a member's packets reach a caller only on connections it owns. virtax's own rules still apply after ours.

**Are secrets and random numbers duplicated?** Memory is copied, so keys in it are in both halves, as with every snapshot. Random number generators of the kernel, OpenSSL 3 and BoringSSL get new seeds. One that a program seeded itself continues alike in both halves ([limits](limits.md#which-programs)).

**What if the first machine dies?** The family ends, because all packets arrive at its tap. A division spreads load and does not make anything more available.

## What is new about it?

**Is this not live migration?** Live migration moves one machine with all its connections. Here one machine becomes two, both continue, and each connection has to end up with exactly one ([a comparison with virtax's Move](move.md)).

**Is holding output around a checkpoint not known, from Remus for instance?** Yes. Remus holds all output of a machine until its checkpoint has reached a backup, up to forty times a second, so that a client never knows more than the backup. The rule is the same. There one copy continues after a failure; here both continue at once, only the connections that move are held, once, and then each connection is given to one of the two ([related work](related-work.md)).

**Then what do you claim?** The two contributions named [in the README](../README.md#contributions): an implementation that divides the open connections of a running machine between it and its copy, with the hold that this needs, and finishing in one copy a handshake that the other began. We searched on 26 and 30 December 2026. The idea of the first is described in a [US patent filed in 2010](related-work.md), but there what the machine sends goes on to the clients while it is copied. We found no implementation of it from before this hackathon, and no earlier use of the second. A search can miss something.
