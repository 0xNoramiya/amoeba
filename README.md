<!-- SPDX-License-Identifier: Apache-2.0 -->
# Amoeba

Amoeba divides a running [virtax](https://github.com/boxd-sh/virtax) machine in two without dropping its callers: each live TCP connection goes on with exactly one half.

![One machine with 2,001 connections becomes eight. The red grain is one caller, who never dials again.](docs/dish.webp)

The demo's page, at twice its speed. Each cell is a machine, each grain a player's connection, each cluster a room of the game, and the red one is the browser that was filmed.

The game wants to make 30 ticks a second. With 2,000 players one machine makes about 16, and the eight it becomes make about 30. Ticks a second that the players heard, in three runs (`make demo`, [`m8/demo.txt`](docs/evidence/m8/demo.txt), 26 December 2026):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| One machine | 16.58 | 15.30 | 16.25 |
| The eight it became | 29.67 | 30.37 | 29.61 |

Each of these is one second, and on one machine they go up and down. All players were in one room then, and it was split with the machine. The demo has 16 rooms now, none of them is split, and it takes the mean of ten seconds: 18.5, 16.3 and 15.1 on one machine in three runs, and 30.0, 30.0 and 30.2 on eight ([`m12/demo.txt`](docs/evidence/m12/demo.txt)).

virtax can fork a machine while it runs. The fork has a new address, so everybody who is connected stays with the original, however busy it is. virtax can also move a machine to another server, connections included, and then it is still one machine. With Amoeba half of the callers go along with the copy. Nobody dials again, and neither the callers nor the program in the machine are asked.

## Run it

From an empty server to a machine that is divided, and back. You need an x86-64 server with Ubuntu 24.04 or later, KVM, a kernel of 6.17 or later ([how to get one](https://docs.virtax.dev/setup/install/servers#what-you-need)) and 90 GiB of free disk, and a computer with Linux that reaches it over SSH as a user with passwordless `sudo`. The first line of the first block is the only one to change.

**On your own computer:** [virtax](https://docs.virtax.dev/setup/install/one-server) 0.1.21. We have tried no other release ([what to repeat before an upgrade](docs/virtax-notes.md#before-an-upgrade)). Its pool file takes 64 GiB. Leave 20 beside it: with less, machines hang at their first write. It builds a kernel module, so the server needs its kernel's headers first. If Docker is on the server, `virtax-install` says that machines reach nothing outside, and which two rules change that. The commands below do not need them.

```sh
SERVER=ubuntu@203.0.113.10
AT=$(ssh "$SERVER" ip -4 route get 1.1.1.1 | sed -n 's/.* src \([^ ]*\).*/\1/p')
CARD=$(ssh "$SERVER" ip -4 route get 1.1.1.1 | sed -n 's/.* dev \([^ ]*\).*/\1/p')
ssh "$SERVER" 'sudo apt-get update && sudo apt-get install -y linux-headers-$(uname -r)'
mkdir -p ~/virtax-one && cd ~/virtax-one
curl -fsSL https://storage.googleapis.com/virtax-releases/install-virtax-install.sh | VIRTAX_VERSION=0.1.21 sh
./virtax-install init --example single-node
sed -i "s/ubuntu@192.0.2.10/$SERVER/; s/192.0.2.10/$AT/; s/\"eth0\"/\"$CARD\"/; s/\"latest\"/\"0.1.21\"/" cluster.toml
./virtax-install up cluster.toml
ssh "$SERVER" 'umask 077; cat > virtax.env' <<< "export VIRTAX_API=$AT VIRTAX_API_KEY=$(cat .virtax-state/api-key)"
```

**On the server:** what Amoeba is built with, virtax's command `vx`, and this repository.

```sh
sudo apt-get update
sudo apt-get install -y git curl jq make clang gcc libbpf-dev libelf-dev zlib1g-dev libzstd-dev musl-tools golang-go
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -t x86_64-unknown-linux-musl
curl -fsSL https://storage.googleapis.com/virtax-releases/install-vx.sh | VIRTAX_VERSION=0.1.21 sh
git clone https://github.com/0xNoramiya/amoeba ~/amoeba
```

**On your own computer again**, in the same shell: our guest service. `e2e/image.sh` builds it, puts it into a small registry that only the server reaches, and prints its name. No machine may be running when `virtax-install` brings it to the worker.

```sh
IMAGE=$(ssh "$SERVER" '. ~/.cargo/env; bash ~/amoeba/e2e/image.sh')
cat >> cluster.toml <<E

[[cluster.guest_services]]
name = "amoeba"
image = "$IMAGE"
command = ["/newborn", "serve"]
hooks = ["after-start-from-point"]
E
./virtax-install up cluster.toml
```

**On the server**, in one shell of `bash`: a machine whose server repeats what it hears, two callers, and a division.

```sh
. ~/virtax.env; . ~/.cargo/env; PATH=~/.local/bin:$PATH; cd ~/amoeba
make install                                    # the daemon, as a service

NET=$(vx network create --name first --json | jq -r .id)
DISK=$(vx disk from-image docker.io/library/busybox:1.37 --json | jq -r .id)
vx disk wait "$DISK"
M=$(vx machine create "$DISK" --net "eth0=$NET" --service amoeba --json -- nc -ll -p 7000 -e cat | jq -r .id)
vx machine wait "$M" running
AT=$(vx machine get "$M" --json | jq -r '.shape.devices[] | select(.kind == "net").address')

exec 3<> "/dev/tcp/$AT/7000" 4<> "/dev/tcp/$AT/7000"
sudo amoeba adopt "$M" --port 7000              # the connections on port 7000 may move, each by itself
sudo amoeba divide "$M"
sudo amoeba family                              # two machines, with one caller each
for caller in 3 4; do echo "caller $caller is still here" >&$caller; read -rt 10 said <&$caller; echo "$said"; done
```

**And back:** the callers hang up, the daughter goes, then the first machine. The last two lines take Amoeba off the server.

```sh
exec 3>&- 4>&-
D=$(sudo amoeba --json family "$M" | jq -r '.families[0].family.members[1].machine')
sudo amoeba retire "$D" --drain
sudo amoeba retire "$M"
vx machine stop "$M" --force --wait; vx machine remove "$M"; vx disk remove "$DISK"; vx network remove "$NET"

sudo systemctl disable --now amoeba; sudo systemctl stop amoeba-registry
sudo rm -rf /sys/fs/bpf/amoeba /run/amoeba /var/lib/amoeba /etc/amoeba /etc/systemd/system/amoeba.service /usr/local/bin/amoeba
```

With a server of your own in the machine the rest is the same. `sudo amoeba watch MACHINE --above 85%` has it divide when it is busy, and shrink when it is not.

If callers of yours belong together, as the players of a room do, give each such group a port of its own and say `--group` instead: `sudo amoeba adopt MACHINE --group 7000-7015`. If all rooms are behind one port, say how a caller asks for one: `sudo amoeba adopt MACHINE --port 8080 --group-by 'GET /room/([^ /?]+)'`. More on both [below](#connections-that-belong-together).

`make demo` shows it without anything of yours: an arena of 2,000 players in one machine, which becomes eight by itself. The page is at `http://127.0.0.1:8090` on the server. From your own computer: `ssh -L 8090:127.0.0.1:8090 -L 30000:ADDRESS:7000 SERVER`, with the address the demo prints, and open `http://127.0.0.1:8090/?player=30000`. Then you play too, and are the red grain. The connection that moves from machine to machine is then the one ssh opens on the server for you. To have your own moved, say `make demo DISH=ADDRESS:8090` with an address of the server that others reach, and open `http://ADDRESS:8090/?player=30000`. Whoever reaches that address then sees the page. `make rig` divides a machine in QEMU, without virtax and without KVM.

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
| Connections | all go along with the machine | both halves remember all of them, and each goes on with exactly one. The other half's copy is reset. Those of a group stay together |
| Address | goes along | both halves hold it, and packets are led to whoever has the connection |
| The program | goes on | goes on twice, and in each half the other half's callers have hung up |
| Pause, p50 and p99 | 31 and 55 ms | 200 callers connected, 100 moving: 378 and 416 ms for those who move, 49 and 65 for those who stay |
| | | 2,000 connected, 1,000 moving: 851 and 990 ms for those who move, 363 and 551 for those who stay |

The two pauses are not measured the same way. [virtax's figure](https://docs.virtax.dev/internals/performance) is how long the machine is held still: from stopping its processors until the other server says that it runs, over 390 moves between two servers with an AMD EPYC 9354 each. Ours is the longest silence a caller hears, on one virtual server, over 20 divisions with 200 connected and 6 with 2,000. With nothing dividing, the longest silence in the same time is 14 ms at p50 and 27 at worst with 200 connected, and 107 and 205 with 2,000. 2,000 callers are more than the machine's one processor keeps up with, so then those who stay wait long too ([`docs/pause.md`](docs/pause.md)). We have not measured a Move: it takes a second server.

We expect ours to be longer on the same servers too. A Move prepares the machine at its new place while the old one runs on, and holds it still only for what it wrote last. We have to stop the moving connections before the copy is made, because the daughter would not know what the mother says on them afterwards, and then wait until there is a second machine. Of the 362 ms the gate is shut at p50 with 200 connected, virtax takes 59 to write the point and 294 to start a machine from it. The mother runs on meanwhile.

## How a division goes

Every step is there because of what happens without it. The right column is measured on virtax by leaving the step out, with 60 connections that talk and 20 that are silent, 40 of which move (`e2e/by-hand.py --skip STEP`). *Open* was measured by itself, with a daemon that throws away what was held, over 20 divisions with 200 connected.

| Step | Left out |
|---|---|
| **Gate.** Packets of the moving connections are stopped, both ways, and held. | 30 of 30 that talk heard nothing more until the test ended, 20 seconds later: they had heard answers the daughter does not know she gave |
| **Capture** the mother, and start the daughter from the point. | |
| **Address.** The daughter wakes up holding the family's address. | the same 30 hear nothing more, and the 10 silent ones get no answer |
| **ARP rule.** She asks for hardware addresses in her own name. | the same: virtax refuses her questions as forged, and she never sends a packet |
| **Open.** The moving connections are hers from here on, and what was held is passed on. | callers wait for their own retransmission timer: their answer comes after 415 ms at p50, not 367. Their longest silence hardly differs: 467 ms at worst, not 433 ([`docs/pause.md`](docs/pause.md#opening-by-itself)) |
| **Reap.** Each half's copies of the other's connections are made to speak, and reset. | callers notice nothing, and 10 dead connections stay in each half |

If anything fails before the gate opens, it is lifted, the daughter destroyed, and the mother goes on with everyone. The gate is also a small TLA+ model (`make model`): TLC goes through all its states and finds no broken connection, and finds one in seven steps when the gate is left out.

[`docs/divide.md`](docs/divide.md) is the manual page: what a daughter inherits and what she does not, as `fork(2)` has it for processes.

A program needs to know nothing of all this. One that wants to can: it can have commands run before a division and after it, read in both halves who moved to the other, and call its mother from the daughter ([Help for programs that want it](docs/divide.md#help-for-programs-that-want-it)). The arena reads who moved, so nobody in the room is told that half the players have left. Two examples need such help: [a Postgres](docs/postgres.md) whose daughter becomes a read-only copy that follows the first machine, and [one room with many watchers](docs/watchers.md), of whom each daughter takes half along.

## Connections that belong together

A division halves the callers, and two players of one room must not end up in two machines. So connections can be put in groups, and a group is never split: it moves whole or stays whole, and whoever dials later is led to where the group is.

The first packet of a caller says who calls and which port, and nothing else about where they belong. There are two ways to know more. The app gives each room a port, and the owner names them:

```sh
sudo amoeba adopt MACHINE --group 7000-7015             # sixteen groups, one at each port
sudo amoeba adopt MACHINE --group 7000,7001 --port 80   # one group at two ports, and callers at 80 each by themselves
```

The app itself does not change otherwise, and whoever names no group has it as before: each connection by itself. While a machine divides, newcomers to its groups wait too, 706 ms at most in the test below.

`e2e/rooms.py` shows it with the arena. In every tick a player is told how many are in the room, and the swarm counts the players from whose room somebody was missing. With eight rooms that are not named all 200 players are among them after one division. With the same rooms named it is nobody, from 1 machine to 8, while 480 players join ([`m14/apart.txt`](docs/evidence/m14/apart.txt), [`m14/e2e.txt`](docs/evidence/m14/e2e.txt)). The demo checks it too, with 16 rooms and 2,000 players.

Or all rooms are behind one port, and a group is what a newcomer asks for:

```sh
sudo amoeba adopt MACHINE --port 8080 --group-by 'GET /room/([^ /?]+)'
```

By the time somebody says which room they want, their connection is open. So one half answers the call and the other can take the connection from the first words on: both have the secret from which Linux makes SYN cookies, since one is a copy of the other. No sequence number, address or port is changed: only the timestamp that the first words echo. How it works, and what it needs, is in [`docs/divide.md`](docs/divide.md#groups-that-are-asked-for).

A group that must stay with the first machine is named with `--pin` instead of `--group`, or with `--pin-name` beside `--group-by`: the port of those who write to a database, or the one room that may exist once only.

What it cannot do is under [Limits](#limits).

## Numbers

All from one server: a boxd machine with 8 processors and 32 GiB, itself virtual, so virtax's machines are nested. The callers were machines on the same server, but for the one line that says otherwise. Kernel 6.18.0-boxd6, virtax 0.1.21, 26 December 2026. Each line names its command, and the output is under `docs/evidence/`.

| | 200 callers connected, 100 moving, 20 divisions | 2,000 connected, 1,000 moving, 6 divisions |
|---|---|---|
| How long a caller who moves hears nothing | p50 378 ms, p99 416, worst 418 | p50 851 ms, p99 990, worst 1,028 |
| How long one who stays hears nothing | p50 49 ms, p99 65, worst 66 | p50 363 ms, p99 551, worst 568 |
| The same with nothing dividing | p50 14 ms, p99 27, worst 27 | p50 107 ms, p99 151, worst 205 |
| How long the gate is shut | p50 362 ms, worst 399 | p50 594 ms, worst 607 |
| | `e2e/pause.py 20`, `m12/pause-200.txt` | `e2e/pause.py 6 2000`, `m12/pause-2000.txt` |

Series differ, mostly in the tail. Three earlier ones had 433, 449 and 569 ms at worst for those who move with 200 connected, and 1,017, 1,029 and 1,075 with 2,000 (`m12/pause-with-open.txt`, `m10/pause.txt`, `m11/pause.txt`, `m12/pause-2000-earlier.txt`, `m7/2000-callers.txt`). The 569 are one of 20 divisions, in which virtax took 488 ms to start the machine instead of 276.

| | |
|---|---|
| 1,000 divisions and retirements, four families at once | 800 connections and 749,000 short ones: none lost, none hanging, no wrong byte. Gate shut p50 687 ms, p99 1,359, worst 2,210. One division was called off after 5 s, while the server's disk stood still, and `make soak` counted that as a failure then. Since, up to 1 in 100 may be called off, and the number is always printed (`make soak`, `m12/soak.txt`) |
| The arena, from 1 machine to 8 | 2,000 players, nobody cut off, in each of three runs with one room (`m8/demo.txt`) and three with 16, none of which was split (`make demo`, `m12/demo.txt`). The longest any player heard nothing in those three was 2,021, 1,702 and 1,731 ms. That is longer than the 1,028 above, which were measured with a small test server and not with the arena |
| Eight rooms, from 1 machine to 8 while 480 players join | no tick in which a room was not whole. Gate shut 456 to 540 ms (`e2e/rooms.py grow`, `m12/e2e.txt`) |
| Callers from outside: a runner of GitHub Actions, over the internet and raw TCP forwards | 100 connections, three divisions: none lost, none hanging, no wrong byte, longest silence 450 ms. All 100 begin with the same sequence numbers at both ends, both ways. So nothing in between ended TCP, and it was the callers' own connections that were divided (`e2e/outside.py`, the workflow `outside`, `m12/outside.txt`) |
| Sixteen rooms behind one port, with callers from outside the same way | 1,060 players, 740 of whom joined while the machine divided three times, over 6 changes of the minute. No room was split, and nobody was lost. Of 3,701 short calls beside them all were served: p50 0.8 s, p99 4.0, slowest 47.6. The same calls to a program on the server itself, without a machine: 6 of 3,701 reset, p50 0.9 s, p99 3.0, slowest 5.2. The gates were shut for 0.6, 2.6 and 3.3 s, and the longest any player heard nothing was 27 s. The arena sends more than the server's way out passes, and [`docs/pause.md`](docs/pause.md#what-is-left) says what that does (`e2e/outside.py rooms`, `m13/outside.txt`) |
| The same with callers on the server itself | 37,001 of 37,001 short calls served, 100 a second: p50 6 ms, p99 18, slowest 1.4 s. The gates were shut for 771, 461 and 469 ms, and all 1,060 players played on (`e2e/asked.py minutes`, `m13/e2e.txt`) |
| A Postgres with 8 writers and 40 readers, set up for it | 24 divisions, in each of which 20 readers moved: nobody lost, and the same rows in both halves afterwards. 2,512 reads a second in one half, 4,017 in two. The copy was 3 ms behind at p50 and 600 at worst (`e2e/postgres.py`, `m16/follow-1.txt`, `follow-2.txt`, `rates.txt`) |
| One room with 50 players and 4,000 who watch, in a program that helps | 20.5 ticks a second in one machine, 30.0 in the four it became. Nobody lost. The longest a watcher heard nothing was 2.5 s, and a player 0.5 s (`e2e/watched.py 50 4000 3`, `m17/watched-4000.txt`) |
| The model of the gate | 195,777 states, no broken connection (`make model`, `m12/model.txt`) |

## Limits

- It is for servers whose connections do not depend on each other, or only within a group: game rooms, WebSocket gateways, SSH, streaming. Divide a database and you have two databases. A Postgres can be [set up for it](docs/postgres.md): then one half takes all writes, and the other is a copy for readers that lags a little.
- Many rooms behind one port are split, unless the whole port is one group or `--group-by` can tell them apart. A family has at most 1,024 named ports.
- `--group-by` needs callers who speak first and unencrypted. SSH cannot use it, and of TLS one could see the server's name at most, which is not built. Only the first request of a connection counts, so it does not work behind a proxy that sends requests for several rooms through one connection. Callers who were connected before `adopt` have no known group and stay with the first machine: adopt before they come. One who dials and says nothing for one to two minutes is refused when they speak, and so is one who does not finish the name within 30 seconds. It sets `tcp_syncookies=2` and `tcp_max_tw_buckets=0` in the machine. A server has room for 65,536 groups, of all its families together. When it is full, newcomers to a new group are turned away until some are empty.
- One server keeps track of 262,144 connections of families, for at least two seconds each. A SYN flood at a port named with `--port` or `--group` alone can fill that. Then newcomers to a group that lives in a daughter are dropped, and counted as `no_room` in `amoeba --json family`, and all other newcomers stay with the first machine.
- A machine with one group cannot be divided, however busy it is. Groups are shared out by how many callers they have, so one large group and a few small ones do not halve the work. Those who only watch a room can be shared out, if [the program helps](docs/watchers.md).
- A daughter who is leaving keeps her groups, newcomers included, until each has been empty once. A room that is never empty keeps her.
- `amoeba isolate` takes one caller out of their group, on purpose.
- To the program, the other half's callers have disconnected, all at once, and some of them while they were still being let in. If it tells the world about that (marks a user offline, saves and closes a session), both halves will, unless it looks into the file that says [who moved](docs/divide.md#help-for-programs-that-want-it). If it falls over it, it takes its half of the callers along: the game of our own demo did once ([`m11/arena-crash.txt`](docs/evidence/m11/arena-crash.txt)).
- virtax sets the mother's wall clock twice in a division, and if she is busy it can go back by some hundredths of a second. A program that measures waits by the time of day can stumble over that: [PgBouncer did](docs/virtax-notes.md#a-clock-that-goes-back).
- What a machine does on its own account both halves do from then on: timers, queue consumers, cron.
- Calls the machine made stay with the mother. The daughter's copies are reset, and her program has to call again. She cannot call the first machine at the family's address, which she holds herself: that takes [a second net](docs/divide.md#help-for-programs-that-want-it).
- TCP over IPv4 only. Callers over UDP all stay with the first machine, and a daughter's copy of a program that speaks to them by itself does so too, under her own address ([what was found](docs/udp.md)). TCP in IP fragments is not followed: a fragment goes to the first machine, whoever has the connection. Only `oci` machines: the others run no guest service.
- The first machine is the door. All packets of callers come in at her tap, and she has to live as long as the family. All members are on one worker, 32 at most. What we measured between two servers is in [`docs/two-servers.md`](docs/two-servers.md).
- A terminal or a command that somebody runs in the mother with `vx machine exec` does not go on in the daughter: virtax 0.1.21 ends it there as she starts. SSH sessions do.
- Random numbers: the kernel's, OpenSSL 3's and BoringSSL's are made new. A generator a program seeded itself goes on the same in both halves: `Math.random` in Node does, and so do up to 128 UUIDs Node keeps ready.
- When the server's disk stops answering while a gate is shut, the callers behind it wait too. After 5 seconds the division is called off and the mother goes on with everyone. It happened once in the 1,000 divisions above, and the longest silence was 7.2 seconds ([`docs/pause.md`](docs/pause.md#what-is-left)).
- The daemon is needed to divide, not to run: connections go on without it, and it takes up its families when it is back. New callers are then spread by the last counts it wrote down.
- `amoeba isolate` moves a connection and does not clean the mother: what that caller left running there still runs. The fakes cover files and the memory of processes, not free pages of the kernel, and only secrets that lie there as they are, not encoded or encrypted.

## What is new here

One running machine becomes two, and its open client connections are divided between them, without changing the program. That is our claim.

A second one goes with rooms behind one port: the two halves share a secret, so either one can finish the other's handshake. Linux can answer a call with a SYN cookie, a number made with a secret that each kernel draws once, and then remembers nothing about the caller. A copied kernel has the same secret. So one half answers whoever calls, and the half that has their room takes the connection from their first words on. We found no earlier use of this.

[A Postgres that divides](docs/postgres.md) and [one room with many watchers](docs/watchers.md) are apart from both claims: the one needs a setup, and in the other the program has to help.

All of it was made during the hackathon, and the ideas in it have older roots:

- **Connections that go on while their machine changes servers:** live migration ([Clark et al., NSDI 2005](https://www.usenix.org/conference/nsdi-05/live-migration-virtual-machines)), and virtax's own [Move](https://docs.virtax.dev/build/move). One machine before, and one after.
- **Live flows divided between copies of a machine:** Split/Merge ([Rajagopalan et al., NSDI 2013](https://www.usenix.org/conference/nsdi13/technical-sessions/presentation/rajagopalan)). It adds and removes replicas of virtual middleboxes, such as an intrusion detection system, and moves the state of single flows between them while a switch leads the packets along. The flows pass through a middlebox and end elsewhere, and its program is ported to a library that knows which state belongs to which flow. Here the connections end in the machine, and the program is as it was.
- **A connection given to the server that has what was asked for, once the request is read:** TCP handoff in LARD ([Pai et al., ASPLOS 1998](https://doi.org/10.1145/291069.291048)). A front end accepts the connection, reads the request and hands the open connection to a server behind it, which answers the client itself. Programs stay as they are, and both kernels need an addition for it.
- **A handshake begun in one place and finished in another:** [US patent 9,749,354](https://patents.google.com/patent/US9749354B1/en) (Amazon, filed in 2015). A network device answers with a SYN cookie and, when the client's acknowledgement comes, sends the cookie on to a host, which takes the connection over. And in [fcvm](https://github.com/ejc3/fcvm), which restores clones of Firecracker machines, a clone could finish a handshake that its source had begun. There that is a defect, and [pull request 2124](https://github.com/ejc3/fcvm/pull/2124) makes clones refuse it.
- **Cloning machines to take load:** SnowFlock (Lagar-Cavilla et al., EuroSys 2009) and Kaleidoscope (Bryant et al., EuroSys 2011).
- **Moving one attacker's session to a decoy:** honey-patches (Araujo et al., CCS 2014).
- **Making a connection say its sequence number by provoking an acknowledgement:** `killcx`.
- **Memory a library wants wiped in a copy:** BoringSSL and `MADV_WIPEONFORK`.
- **Forking whole clusters with the connections inside them:** k7d.

Copied machines repeating random numbers is a known problem, and others repair it too. We do it because a clean division needs it, not as something new.

## Licences

`bpf/` is GPL-2.0-only, since the kernel lends some of its functions only to that. `bpf/amoeba.h` is GPL-2.0-only or MIT. Everything else is Apache-2.0.
