<!-- SPDX-License-Identifier: Apache-2.0 -->
# UDP: what was found, nothing built

Amoeba divides TCP connections. This is what was looked at before deciding whether UDP can follow, on 26 December 2026. [`e2e/udp.py`](../e2e/udp.py) and [`e2e/udp.mjs`](../e2e/udp.mjs) are the probes.

## Today

- **All callers stay with the first machine**, those who were there and those who come later ([`udp.txt`](evidence/m18/udp.txt)).
- **A program that speaks up by itself is heard twice.** Its copy in the daughter knows the same callers and goes on telling them things, under the daughter's own address. A caller on the same virtax network heard both halves. A caller from outside heard only the first machine. Whoever checks where a datagram comes from, as a connected socket does, does not see it.

## Does it pass?

Yes, both. virtax publishes UDP ports (`vx port allocate RANGE udp`), and boxd forwards them (`boxd machine proxy add --raw --udp`). A caller outside was answered through both, during a division too ([`outside.txt`](evidence/m18/outside.txt)). On the server itself, calling its own public port, nothing came back: virtax does not see what goes over `lo`.

boxd's forward forgets who asked after 20 to 30 seconds of silence. An answer later than that does not arrive. A caller who speaks again has the same address and port as before, tried up to 60 seconds. [RFC 4787](https://www.rfc-editor.org/rfc/rfc4787) (REQ-5) asks for two minutes at least. [RFC 9000](https://www.rfc-editor.org/rfc/rfc9000#section-10.1.2) says that in practice something has to be sent every 30 seconds.

## Who is a live caller?

The kernel does not know. A UDP server has one socket for everybody, and `/proc/net/udp` shows that socket and no caller. So the guest service cannot tell, and only two can:

- the door. Our program there sees every datagram, and could note when it last saw one from each caller at a port that was named, and when that caller was last answered. That is one more table, with a write for most datagrams. There is no handshake, so any forged address gets an entry, and the table needs a limit for each port;
- the program, if it helps.

## When is an entry forgotten?

Nobody says goodbye in UDP, so only after a silence. Too early, and the caller's next datagram goes where newcomers go, perhaps to the half that knows nothing of what was said since. Too late, and entries of the dead fill the table. The right time is that after which the program itself forgets a caller. Only its owner knows it, so it would be a setting, with RFC 4787's five minutes unless told otherwise.

## What else it takes

- **The answer's address.** A server bound to every address, as many are, answers from the daughter's own address, and her caller takes it for a stranger's. A routing rule in the daughter for what leaves from these ports repairs it without the program's help: tried in a container ([`rig/udp-source.sh`](../rig/udp-source.sh), [`source.txt`](evidence/m18/source.txt)), not on virtax.
- **Silencing the copies.** There is nothing to reset. What either half says to a caller of the other has to be dropped at her tap, for as long as her program remembers the caller.
- **The gate.** Datagrams that come while it is shut can be held and played, as with TCP. For whatever finds no room nobody asks again.
- **QUIC.** A connection there is known by an identifier and may change its address on the way. With the address alone it can be followed only until it does. New identifiers are agreed on under encryption, where nobody at the door can read them.

So datagrams that stand for themselves (one question, one answer) need little of this, and gain little: any load balancer shares those out. Sessions need all of it.
