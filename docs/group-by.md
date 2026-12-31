<!-- SPDX-License-Identifier: Apache-2.0 -->
# Rooms behind one port

A *group* is a set of connections that must stay on one member together, for instance the players of one game room. If each group has a port of its own, the first packet of a connection says which group it belongs to. Many servers have all rooms behind one port, and there the group is named only in the request, after the handshake. This document describes how `amoeba adopt --group-by PATTERN` handles that case. The commands are in the [manual](divide.md#groups-that-are-asked-for), and the terms (mother, daughter, member, door, caller, gate) are in the [table of terms](README.md#terms).

## The problem

A caller sends its request only when the handshake is complete. So a member has to answer the SYN before anything is known about the group, and the group may belong to another member. The member that answered is then not the one that needs the connection.

A proxy would accept the connection and open a second one. Here neither the caller nor the program is to be changed, and there is to be no proxy in the path. So the connection must begin at one member and go on at another.

## The mechanism

A kernel that answers with SYN cookies (`net.ipv4.tcp_syncookies=2`) stores nothing about a caller it has answered. The state is encoded in the initial sequence number of the SYN-ACK. The kernel computes that number from the addresses, the ports, the current minute and a secret. Any kernel with the same secret can complete the connection from the caller's first data on.

A daughter is a copy of the mother, kernel memory included. So it has the mother's secret.

1. The caller's SYN arrives at the door. It is copied to every member, and every member answers.
2. One answer reaches the caller. The others are dropped at the taps.
3. The caller's ACK is dropped, because a member that receives it would create the connection.
4. The caller's first data goes to the daemon. The daemon reads the name of the group.
5. The daemon enters the connection for the member that has the group and passes the data to that member. The member's kernel checks the cookie and creates the connection. From then on the eBPF programs forward the packets, as for every other connection.

<!-- figure handshake -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="figures/handshake-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="figures/handshake-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="figures/handshake-dark.svg">
  <img src="figures/handshake.svg" width="760" alt="A caller connects from port 55078. Its SYN goes to the mother and to the daughter. Both answer with sequence number 298775112. The mother's answer is dropped at the door, and the caller receives the daughter's. The caller requests room 1 and acknowledges 298775113. The daemon reads the request and passes it to the mother, which has room 1. In the next 2.7 seconds the mother sends 74 packets of the game and the daughter 0.">
</picture>

**One half completes the handshake, the other continues the connection.** Which member a new caller belongs to is known only from its request, and that follows the handshake. Both halves answer the SYN with the same sequence number, 298775112, because a SYN cookie is computed from a secret in the kernel's memory, and that memory was copied. So either half can continue what the other began. One recorded handshake, v0.4.0, virtax 0.1.24. Raw output: [the recording at the taps](evidence/m37/scenes.txt), [how it was made](../demo/scenes.py).
<!-- end of figure -->

No sequence number, address or port is changed on the way. One other field is changed, [the timestamp](#the-timestamp-field) that the caller's first data echoes.

## What `adopt` changes in the machine

`adopt` tells the guest service to do the following in the network namespace of every program that listens at a named port. `retire` of the first machine restores both settings.

| Setting | Why |
|---|---|
| `tcp_syncookies` is set to 2, and the kernel is made to produce one cookie | The kernel creates the secret with its first cookie. Two halves that were divided before that have two secrets, and each refuses the other's callers ([5 of 5](evidence/m13/cold.txt)) |
| `tcp_max_tw_buckets` is set to 0 | Otherwise a member that has just closed a connection answers the next SYN from the same port with a number that is not a cookie ([50 of 50 refused](evidence/m13/again.txt)) |

### Connections that were closed before

`tcp_max_tw_buckets` takes effect for connections that are closed from then on. The kernel remembers earlier ones for up to a minute more, and every copy of the machine does so by its own clock. A SYN from such a port gets no cookie. It creates a half-open connection in the member instead. Two things then go wrong:

- If the request goes to another member, that member refuses it at first.
- If the request goes to a member with an older half-open connection from the same port, the kernel drops it without an answer.

So before a division the daemon makes the mother answer for each closed connection and resets it, as it does with a stray. For 1,702 closed connections this took 0.07 and 0.67 s in two runs, with the gate open, and all callers were served. A caller whose SYN arrives from such a port at just that moment may have to send it again after a second ([`before.txt`](evidence/m25/before.txt)).

Without this step, callers from such ports were served 1.4 s late. 25 of 1,531 were refused, at about the time when the mother had forgotten the connection and the daughter had not ([`before-old.txt`](evidence/m25/before-old.txt)). In some runs a few of 301 received nothing for a minute ([`hanging.txt`](evidence/m25/hanging.txt), [`hard-failed.txt`](evidence/m25/hard-failed.txt)).

### Callers that arrive during `adopt` or `retire`

- Connections that exist at `adopt` have no known group. They are recorded as the first machine's and stay there in every division.
- A caller whose SYN arrives just as `adopt` takes the port may have to send it again after a second.
- When `retire` gives the port back, the daemon passes on what it has of incomplete requests. With the rest of the request alone, the kernel would find no connection. A caller whose two parts arrive within microseconds of each other at that moment can still be refused.

While a machine was adopted and released eight times in seven seconds, all of 5,601 calls were served, the slowest after 1.8 s ([`e2e-rest.txt`](evidence/m20/e2e-rest.txt)).

## Which member answers

Every member receives every SYN, because a kernel that has produced no cookie for two minutes accepts none. The answer of one member reaches the caller. It is the member whose clock is furthest behind, usually the youngest. There are two reasons:

- The minute in a cookie may lie in the past of the kernel that checks it, but not in its future.
- The timestamps that a caller receives must not go backwards.

Both were measured with a daughter whose clock was 448 ms behind the mother's ([`two.txt`](evidence/m13/two.txt)):

| Answers the SYN | Has the connection afterwards | Result |
|---|---|---|
| mother | daughter | 73 of 8,189 connections were refused, all at a change of the minute. In the others the timestamps went backwards |
| daughter | mother | all 8,189 were served |

The daemon measures the clocks of all members. It chooses the answering member anew when a member is added, is removed or falls behind.

This works as long as the clocks are less than a minute apart. The clock of a machine stands still while virtax has it hibernated, and from virtax 0.1.25 on also while it is paused. If a member is more than 55 seconds behind, no answer is valid both for it and for the others. That member is then left out:

- It keeps the callers it has.
- It gets no new ones. A caller that asks for one of its groups is refused at once.
- New groups go to the other members.

## Reading the request

The daemon keeps the caller's first data until the name is clear, that is, until nothing that follows could change it. For a pattern like `GET /room/([^ /?]+)` that is when the space after the name has arrived.

- A caller that sends its request in many small packets receives acknowledgements from the daemon. A kernel sends no more than ten packets without one.
- The name has to be complete within the first 8 KB and within 30 seconds of the first byte. Otherwise the caller is refused.
- The daemon keeps 16 MiB of such data at most, for all families of a server together, and 64 packets or 128 KiB of one caller. More than 64 packets are merged into one. When there is no room, the caller that has been incomplete for longest is refused, not the next one that arrives.

`amoeba --json family` has two counters for this:

- `turned_away`: callers that found no room for their data, their connection or their group. If the daemon has acknowledged something of such a caller, it refuses the caller. If not, it forgets the caller, whose kernel then sends the request again. Callers that would have to wait [too long for a member's clock](#when-the-member-refuses) are counted here too.
- `damaged`: packets with a wrong checksum, which are dropped. The daemon has to check this itself: it computes the checksums anew, so the member could not detect the error.

## Passing the request on

The request goes to the member as one packet. The daemon repeats it until the member answers, first after 10 ms and then at doubling intervals of up to 160 ms.

### When the member refuses

A refusal (RST) does not always mean that the program refuses. A member that has lost the packet before refuses the next one in the same way. So the daemon accepts a refusal only after it has repeated the request three times.

If the member's clock may be behind that of the member that answered, the daemon also waits until the difference has passed. There are two such cases.

**Two clocks that are almost equal.** When the daemon cannot tell which of two clocks is further behind, the minute may change for the answering member a few milliseconds before it changes for the other. Before this rule, the other member had refused the request and all three repetitions within about a millisecond. In the test `asked grow` one of 480 newcomers lost its connection that way. With the wrong member answering on purpose it was 44 and 28 of 2,000, and with the rule it is none ([`turn.txt`](evidence/m29/turn.txt)).

**A newcomer that arrived while a gate was shut.** The mother has answered it. The daughter, which gets the connection, has a clock that stood still since the capture. The caller has received the mother's timestamp, and its kernel discards whatever the daughter sends with an older one (PAWS, RFC 7323), until the daughter sends it again. So the daemon passes each such request on when the daughter's clock has passed the moment at which that caller was answered. Callers that arrived early behind the gate do not wait for this at all. Only the last ones wait for as long as the clock is behind.

An earlier version made all of them wait for the whole difference, counted from the opening. The table compares the two in six divisions each, in turn on the same quiet server ([`late.txt`](evidence/m32/late.txt)). A version without any wait was worse for the last callers: they had to wait until the discarded packets were sent again.

| | The last caller was served, after the daughter's clock allowed it |
|---|---|
| All wait for the whole difference | 262 to 347 ms |
| Each waits for its own moment | 43 to 102 ms |

If the wait would be longer than 30 seconds, the caller is refused at once.

Two late packets are dropped. A refusal that the daemon reads only after the member has answered belongs to an earlier packet. A SYN-ACK that a member sends only now, because it was stopped, is useless: the caller has another member's.

### An older packet that arrives late

This case is not repaired. When a gate opens, the daemon first passes the callers' held packets to the daughter and then sends the callers what the daughter had sent behind the gate. The daughter may answer a caller's packet at once. That answer can overtake an older packet of the daughter's that is still to be sent. The caller's kernel discards the late packet, since its timestamp is older (PAWS), and the daughter sends it again. In the case we recorded that was 1.5 ms later, and no caller received anything twice or missed anything.

The test `asked late` counts such packets and fails when there is one ([`old-packet.txt`](evidence/m39/old-packet.txt), on a busy server):

| Daemon | Divisions with such a packet |
|---|---|
| 28 December | 4 of 60 |
| v0.4.0 | 1 of 29 |
| the one after v0.4.0 | 3 of 31 |
| on the way to v0.5.0, virtax 0.1.25 and 0.1.26, on a quiet server ([`m46`](evidence/m46/clocks.txt), [`m50`](evidence/m50/again.txt)) | 1 of 20, with five such packets |

## The timestamp field

The daemon changes one field, in the caller's first data: the timestamp that it echoes (TSecr). It holds the clock of the member that answered the SYN. Linux computes the round-trip time from it. With another member's clock the round trip appeared to be up to seconds too long, and lost packets were retransmitted that much later: after 14.1 seconds for a caller that had been silent for 4.5 ([`words-clock-before.txt`](evidence/m13/words-clock-before.txt)).

So the daemon writes the value that the caller would have echoed if this member had answered. Lost packets are now retransmitted after 246 to 276 ms, for every way of sending the request that we try ([`words.txt`](evidence/m13/words.txt)).

With 5 of 100 packets lost at each machine, 82 of 2,001 calls failed before the daemon corrected this field and repeated the request. Since then none of 2,002 has failed ([`lossy-before.txt`](evidence/m13/lossy-before.txt), [`lossy.txt`](evidence/m13/lossy.txt)).

## Where a caller goes

| The caller | Where it goes |
|---|---|
| names a group that a member has | to that member |
| names a new group | to the member with the fewest callers, which then has the group |
| names a group that may move, while a division is in progress | its request waits with the daemon until the group's member is decided, and if the group moves until the gate opens |
| names no group | to the first machine, in every division |
| uses a port that has an entry for an earlier connection | the daemon asks the member that had that connection whether it is closed. If the guest service does not answer, the daemon believes the caller, whose own kernel has reused the port |

A SYN creates no entry in the table of connections. 300,000 SYNs in 0.8 s from callers that do not exist left none ([`flood.txt`](evidence/m13/flood.txt)). The eBPF program keeps the time and the sequence number of each SYN in a table of its own. That table has 65,536 entries and evicts the least recently used one, so a flood cannot fill it. If a caller's entry was evicted, its ACK supplies the sequence number.

## What it cannot do

- The caller has to send first, and unencrypted. SSH servers send first. In TLS only the server's name can be read, and `PATTERN` does not know TLS.
- Only the first request of a connection counts. With a proxy in front that sends requests for several rooms through one connection, rooms are not kept whole.
- The pattern has to match the end of the name as well, for instance the space after it. Otherwise the name is clear only when the caller closes its side.
- A caller that completes the handshake, sends nothing for one to two minutes and then sends its request is refused: the cookie is too old.

## Tests

| Test | What it tries |
|---|---|
| `e2e/asked.py` | the whole mechanism |
| `e2e/one-port.py` | what it rests on: cookies, clocks and secrets of copied kernels |
| `e2e/outside.py rooms` | callers from another network |
