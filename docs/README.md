<!-- SPDX-License-Identifier: Apache-2.0 -->
# Documentation

Start with the [README](../README.md). It says what Amoeba is and has the commands to try it. From there, in this order:

| | Document | What it answers | |
|---|---|---|---|
| 1 | [Design](design.md) | What the problem is, how a division works, what must always hold, what breaks without each step, what the TLA+ model covers | 15 minutes |
| 2 | [Evaluation](evaluation.md) | What was measured, how, how often, with what spread, which runs failed, and what the results do not show | 10 minutes |
| 3 | [Manual](divide.md) | What each command does, what a daughter inherits, what is refused and why | to look things up |
| 4 | [Limits](limits.md) | What does not work, and what a division can do to your program | before you use it |
| 5 | [Questions](questions.md) | What two critical readers asked, with short answers | 5 minutes |
| 6 | [Related work](related-work.md) | What was there before, and what is different here | |
| 7 | [Evidence by claim](evidence/README.md) | From each claim to its command, its raw output and its commit | |

**In depth**

| Document | |
|---|---|
| [Groups named in the request](group-by.md) | Rooms behind one port: how one half completes a handshake that the other began |
| [The pause](pause.md) | What it consists of, what shortened it, and what is left |
| [Death at every step](deaths.md) | What is left when the daemon, the command or the daughter dies in the middle of a division |
| [Move and division](move.md) | virtax's Move compared with a division |
| [Notes on virtax](virtax-notes.md) | What a division rests on in virtax, and what we found out about its snapshots, disks and clocks |
| [Build and test](build.md) | What each `make` target needs and checks |

**Examples**

| Document | Does the program have to help? |
|---|---|
| [`isolate`](isolate.md): one caller in a machine of its own | no |
| [Minecraft](minecraft.md): four unmodified servers in one machine | no |
| [Postgres](postgres.md): the second half becomes a read-only copy | it needs a setup |
| [Etherpad](etherpad.md): shared texts behind one port, with real browsers | no, but browsers need a small proxy in the same machine |
| [Watchers](watchers.md): one room with thousands of watchers | yes, some twenty lines |
| [One world](one-world.md): the players of one room in several machines | yes |

**Laboratory notes.** These are records, not introductions: what was tried, in the order in which it was tried, with everything that failed.

| Document | |
|---|---|
| [Notebook](numbers.md) | Every series and every run since the first version |
| [Host check](host-check.md) | What the first server could do before anything was built on it |
| [UDP](udp.md) | What a division does to UDP. Nothing was built for it |
| [Two servers](two-servers.md) | What a second server would gain. Little, so nothing was built for it |

<a id="terms"></a>
## Terms

Our words, each beside the usual one. The commands and the daemon's messages use them too. Some messages say "she" where these documents say "it"; tests depend on the wording, so it stays.

| Term | Meaning |
|---|---|
| **Division** | One running virtual machine becomes two, and its open connections are divided between them |
| **Mother** | The running machine that is divided; the source of the copy |
| **Daughter** | The machine started from the mother's snapshot; the clone |
| **Half** | The mother or the daughter, after a division |
| **Family** | A machine and all that descend from it by division. They share one service address, the *family address*. One of them is a **member** |
| **First machine** | The original machine of a family. Packets from all callers arrive at its network interface on the host, its *tap*. In this role it is the **door** |
| **Caller** | The remote end of a TCP connection into the family; the client |
| **Newcomer** | A caller that opens a connection now |
| **Owner** of a connection | The one member whose packets on that connection reach the caller |
| **Point** | virtax's snapshot of a running machine, with memory and disks. Taking it is the **capture** |
| **Gate** | From just before the capture until the daughter takes over, no packet of a connection that moves passes. What its caller and the daughter send is held and delivered later. What the mother sends is dropped, because the daughter sends the same |
| **Stray** | The socket of a connection in the half that does not own the connection. To **reap** is to reset the strays |
| **Group** | Connections that have to stay on one member together. It is given by a port, or by a name in the first request |
| **Pinned** | Said of a group that always stays with the first machine |
| **Stateful** | Said of a family whose daughters change something that must not be lost. No daughter is then removed without an explicit order |
| **Retire** | Remove a daughter. With `--drain`, only once its callers have left |
| **Swarm** | Our program that plays thousands of callers |
| **Silence** | The longest time in which one caller received nothing |
| **Worker** | virtax's word for a server that runs machines |
