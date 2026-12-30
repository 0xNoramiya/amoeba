<!-- SPDX-License-Identifier: Apache-2.0 -->
# UDP: what was found, nothing built

Amoeba divides TCP connections. This page is what we looked at, on 26 December 2026, before deciding whether UDP can follow. Today all UDP callers stay with the first machine, and a program that sends to them by itself does so from both halves. Dividing them would need a table of callers at the door, a rule for when a caller is forgotten, and a way to silence the copies. **None of that is built.**

## Setup

| | |
|---|---|
| Probes | [`e2e/udp.py`](../e2e/udp.py) and [`e2e/udp.mjs`](../e2e/udp.mjs), and [`rig/udp-source.sh`](../rig/udp-source.sh) in a container |
| Server | `amoeba`, with virtax 0.1.21 |
| Callers | on the same virtax network, on the server itself, and outside, through a UDP forward of boxd |

## Results

**What happens to UDP callers today**

- **All callers stay with the first machine**, those who were there and those who come later ([`udp.txt`](evidence/m18/udp.txt)).
- **What a program sends by itself is sent twice.** Its copy in the daughter knows the same callers and goes on sending to them, under the daughter's own address. A caller on the same virtax network received the packets of both halves. A caller from outside received only those of the first machine. A caller that checks where a datagram comes from, as a connected socket does, does not see the daughter's.

**Does UDP pass through virtax and boxd?** Yes, through both. virtax publishes UDP ports (`vx port allocate RANGE udp`), and boxd forwards them (`boxd machine proxy add --raw --udp`). A caller outside was answered through both, during a division too ([`outside.txt`](evidence/m18/outside.txt)). On the server itself, calling its own public port, nothing came back: virtax does not see what goes over `lo`.

**How long does boxd's forward remember a caller?** 20 to 30 seconds of silence. An answer later than that does not arrive. A caller who sends again has the same address and port as before, tried up to 60 seconds. [RFC 4787](https://www.rfc-editor.org/rfc/rfc4787) (REQ-5) asks for two minutes at least. [RFC 9000](https://www.rfc-editor.org/rfc/rfc9000#section-10.1.2) says that in practice something has to be sent every 30 seconds.

## What it would take

**Who is a live caller?** The kernel does not know. A UDP server has one socket for all callers, and `/proc/net/udp` shows that socket and no caller. So the guest service cannot tell, and only two can:

- the door. Our program there sees every datagram. It could note when it last saw one from each caller at a port that was named, and when that caller was last answered. That is one more table, with a write for most datagrams. There is no handshake, so any forged address gets an entry, and the table needs a limit for each port;
- the program, if it helps.

**When is an entry forgotten?** UDP has no end of a connection, so only after a silence. If it is too early, the caller's next datagram goes where newcomers go, perhaps to the half that knows nothing of what was sent since. If it is too late, entries of dead callers fill the table. The right time is that after which the program itself forgets a caller. Only its operator knows it, so it would be a setting, with RFC 4787's five minutes unless told otherwise.

**The answer's address.** A server bound to every address, as many are, answers from the daughter's own address, and the daughter's caller takes the answer for one from a stranger. A routing rule in the daughter for what leaves from these ports repairs it without the program's help. We tried that in a container (`rig/udp-source.sh`, [`source.txt`](evidence/m18/source.txt)), not on virtax.

**Silencing the copies.** There is nothing to reset. What either half sends to a caller of the other has to be dropped at that half's tap, for as long as its program remembers the caller.

**The gate.** Datagrams that come while it is shut can be held and passed on, as with TCP. But no one sends again what finds no room there.

**QUIC.** A connection there is known by an identifier and may change its address on the way. With the address alone it can be followed only until it does. New identifiers are agreed on under encryption, where no program at the door can read them.

So datagrams that stand for themselves (one question, one answer) need little of this, and gain little: any load balancer shares those out. Sessions need all of it.

## Run it

```sh
. ~/virtax-one/env; bash deploy/install.sh
python3 e2e/udp.py                                   # with SECONDS it stays so long, for callers from outside
sudo unshare --net --mount bash rig/udp-source.sh    # the answer's address, without virtax
```

## Raw output

[`udp.txt`](evidence/m18/udp.txt), [`outside.txt`](evidence/m18/outside.txt) and [`source.txt`](evidence/m18/source.txt), all of 26 December 2026.
