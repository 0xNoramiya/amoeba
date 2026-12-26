<!-- SPDX-License-Identifier: Apache-2.0 -->
# Amoeba

Amoeba divides a running [virtax](https://github.com/boxd-sh/virtax) machine in two without dropping its callers: each live TCP connection goes on with exactly one half.

![One machine with 2,001 connections becomes eight. The red grain is one caller, who never dials again.](docs/dish.webp)

The demo's page, at twice its speed. Each cell is a machine, each grain a player's connection, and the red one is the browser that was filmed.

virtax can fork a machine while it runs. The fork has a new address, so everybody who is connected stays with the original, however busy it is. virtax can also move a machine to another server, connections included, and then it is still one machine. With Amoeba half of the callers go along with the copy. Nobody dials again, and neither the callers nor the program in the machine are asked.

## Run it

You need a server that virtax runs on (x86-64, KVM, a kernel its installer accepts) with Rust, clang, libbpf and Go.

1. Install [virtax](https://github.com/boxd-sh/virtax) 0.1.21 on it, with the cluster file for one host that comes with its installer. Leave 20 GiB of the disk free beside the pool file: with less, machines hang at their first write. We have tried no other release ([what to repeat before an upgrade](docs/virtax-notes.md#before-an-upgrade)).
2. `bash e2e/image.sh` builds our guest service, puts it into a small registry on the server and prints its name. Add it to `cluster.toml` and run `virtax-install up cluster.toml` again. No machine may be running then.

```toml
[[cluster.guest_services]]
name = "amoeba"
image = "WHAT e2e/image.sh PRINTED"
command = ["/newborn", "serve"]
hooks = ["after-start-from-point"]
```

3. With `VIRTAX_API` and `VIRTAX_API_KEY` in your environment, on the server:

```sh
make install                             # the daemon, as a service
vx machine create DISK --net eth0=NETWORK --service amoeba -- YOUR-SERVER
sudo amoeba adopt MACHINE --port 7000    # the connections on port 7000 may move
sudo amoeba divide MACHINE
sudo amoeba family                       # who has how many callers
sudo amoeba watch MACHINE --above 85%    # divide when busy, shrink when not
```

`make demo` shows it without anything of yours: an arena of 2,000 players in one machine, which becomes eight by itself. The page is at `http://127.0.0.1:8090` on the server. From your own computer: `ssh -L 8090:127.0.0.1:8090 -L 30000:ADDRESS:7000 SERVER`, with the address the demo prints, and open `http://127.0.0.1:8090/?player=30000`. Then you play too, and are the red grain. The connection that moves from machine to machine is then the one ssh opens on the server for you. `make rig` divides a machine in QEMU, without virtax and without KVM.

## What it does with virtax

- **Points.** A division is a point of the mother and a machine started from it, both through the Rust SDK. The capture takes 2 ms, and the mother runs on. A second point, taken before anybody has to wait, keeps the one that counts small.
- **A guest service.** `newborn` is told `after-start-from-point`. It gives the daughter the family's address, and makes the OpenSSL and BoringSSL generators in her programs draw from new seeds.
- **The taps.** Two tcx programs sit in front of virtax's own at each tap. They decide which member a packet belongs to, and change its hardware addresses and nothing else. virtax's program judges what leaves after them, and sees honest packets of the first machine.

virtax itself is not patched. What we learned about it is in [`docs/virtax-notes.md`](docs/virtax-notes.md).

## Move and Amoeba

virtax has a live [Move](https://docs.virtax.dev/build/move): a running machine goes to another server, and its connections go with it. So a connection that outlives a change of machine is nothing new, and not ours. A Move relocates a machine. Amoeba divides one.

| | Move | Amoeba |
|---|---|---|
| Before and after | one machine, then the same one on another server | one machine, then two on the same server |
| Good for | emptying a server, or evening out several | a machine with too many callers, or one caller who should be alone |
| Connections | all go along with the machine | both halves remember all of them, and each goes on with exactly one. The other half's copy is reset |
| Address | goes along | both halves hold it, and packets are led to whoever has the connection |
| The program | goes on | goes on twice, and in each half the other half's callers have hung up |
| Pause, p50 and p99 | 31 and 55 ms | 372 and 444 ms for those who move, 49 and 124 for those who stay |

The two pauses are not measured the same way. [virtax's figure](https://docs.virtax.dev/internals/performance) is how long the machine is held still: from stopping its processors until the other server says that it runs, over 390 moves between two servers with an AMD EPYC 9354 each. Ours is the longest silence a caller hears, over 20 divisions on one virtual server, and 33 ms of silence are normal there, from one tick to the next ([`docs/pause.md`](docs/pause.md)). We have not measured a Move: it takes a second server.

We expect ours to be longer on the same servers too. A Move prepares the machine at its new place while the old one runs on, and holds it still only for what it wrote last. We have to stop the moving connections before the copy is made, because the daughter would not know what the mother says on them afterwards, and then wait until there is a second machine. Of the 359 ms the gate is shut at p50, virtax takes 59 to write the point and 284 to start a machine from it. The mother runs on meanwhile.

## How a division goes

Every step is there because of what happens without it. The right column is measured on virtax by leaving the step out, with 60 connections that talk and 20 that are silent, 40 of which move (`e2e/by-hand.py --skip STEP`).

| Step | Left out |
|---|---|
| **Gate.** Packets of the moving connections are stopped, both ways, and held. | 30 of 30 that talk hang for ever: they heard answers the daughter does not know she gave |
| **Capture** the mother, and start the daughter from the point. | |
| **Address.** The daughter wakes up holding the family's address. | the same 30 hang, and the 10 silent ones get no answer |
| **ARP rule.** She asks for hardware addresses in her own name. | the same: virtax refuses her questions as forged, and she never sends a packet |
| **Open.** The moving connections are hers from here on, and what was held is passed on. | callers wait for retransmission timers: 1,083 ms at worst, not 563 ([`docs/pause.md`](docs/pause.md)) |
| **Reap.** Each half's copies of the other's connections are made to speak, and reset. | callers notice nothing, and 10 dead connections stay in each half |

If anything fails before the gate opens, it is lifted, the daughter destroyed, and the mother goes on with everyone. The gate is also a small TLA+ model (`make model`): TLC goes through all its states and finds no broken connection, and finds one in seven steps when the gate is left out.

[`docs/divide.md`](docs/divide.md) is the manual page: what a daughter inherits and what she does not, as `fork(2)` has it for processes.

## Numbers

All from one server: a boxd machine with 8 processors and 32 GiB, itself virtual, so virtax's machines are nested. The callers were machines on the same server. Kernel 6.18.0-boxd6, virtax 0.1.21, 26 December 2026. Each line names its command, and the output is under `docs/evidence/`.

| | |
|---|---|
| How long a caller who moves hears nothing | p50 372 ms, p99 444, worst 449: 2,000 callers over 20 divisions (`e2e/pause.py 20`, `m10/pause.txt`) |
| How long one who stays hears nothing | p50 49 ms, p99 124, worst 129. From one tick to the next it is 33 |
| How long the gate is shut | p50 359 ms, worst 395 |
| 1,000 divisions and retirements, four families at once | 800 connections and 733,000 short ones: none lost, none hanging, no wrong byte. Gate shut p50 639 ms, p99 1,149, worst 4,786. One division was called off (`make soak`, `m10/soak.txt`) |
| The arena, from 1 machine to 8 | 2,000 players, nobody cut off, in each of three runs (`make demo`, `m8/demo.txt`) |
| The model of the gate | 195,777 states, no broken connection (`make model`, `m6/model.txt`) |

## Limits

- It is for servers whose connections do not depend on each other: game rooms, WebSocket gateways, SSH, streaming. Divide a database and you have two databases.
- To the program, the other half's callers have disconnected. If it tells the world about that (marks a user offline, saves and closes a session), both halves will.
- What a machine does on its own account both halves do from then on: timers, queue consumers, cron.
- Calls the machine made stay with the mother. The daughter's copies are reset, and her program has to call again.
- TCP over IPv4 only. No UDP, no QUIC. Only `oci` machines: the others run no guest service.
- The first machine is the door. All packets of callers come in at her tap, and she has to live as long as the family. All members are on one worker, 32 at most.
- A terminal or a command that somebody runs in the mother with `vx machine exec` does not go on in the daughter: virtax 0.1.21 ends it there as she starts. SSH sessions do.
- Random numbers: the kernel's, OpenSSL 3's and BoringSSL's are made new. A generator a program seeded itself goes on the same in both halves: `Math.random` in Node does, and so do up to 128 UUIDs Node keeps ready.
- When the server's disk stops answering while a gate is shut, the callers behind it wait too. After 5 seconds the division is called off and the mother goes on with everyone. It happened once in the 1,000 divisions above, and the longest silence was 7.6 seconds ([`docs/pause.md`](docs/pause.md#what-is-left)).
- The daemon is needed to divide, not to run: connections go on without it, and it takes up its families when it is back. New callers are then spread by the last counts it wrote down.
- `amoeba isolate` moves a connection and does not clean the mother: what that caller left running there still runs. The fakes cover files and the memory of processes, not free pages of the kernel, and only secrets that lie there as they are, not encoded or encrypted.

## What is new here

All of it was made during the hackathon. What is ours is that each connection goes on with exactly one of two halves that both remember it, decided and carried out from outside. The ideas have older roots:

- connections that go on while their machine changes servers: live migration (Clark et al., 2005), and virtax's own Move
- cloning machines to take load: SnowFlock (Lagar-Cavilla et al., 2009) and Kaleidoscope (Bryant et al., 2011)
- moving one attacker's session to a decoy: honey-patches (Araujo et al., 2014)
- making a connection say its sequence number by provoking an acknowledgement: `killcx`
- memory a library wants wiped in a copy: BoringSSL and `MADV_WIPEONFORK`
- forking whole clusters with the connections inside them: k7d

## Licences

`bpf/` is GPL-2.0-only, since the kernel lends some of its functions only to that. `bpf/amoeba.h` is GPL-2.0-only or MIT. Everything else is Apache-2.0.
