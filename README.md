<!-- SPDX-License-Identifier: Apache-2.0 -->
# Amoeba

**One running machine becomes two, and its open client connections are divided between them, without changing the program.** Each live TCP connection goes on with exactly one half, and nobody dials again.

**Either half can finish the other's handshake, because they share a secret.** So rooms behind one port can be kept whole: one half answers the call, and the half that has the room takes the connection from the caller's first words on.

Amoeba does this with machines of [virtax](https://github.com/boxd-sh/virtax), which it does not patch.

![One machine with 2,001 connections becomes eight. The red grain is one caller, who never dials again.](docs/dish.webp)

The demo's page at twice its speed. A cell is a machine, a grain a player's connection, a cluster a room of the game. The red grain is the browser that was filmed.

The game wants to make 30 ticks a second. With 2,000 players in 16 rooms one machine does not keep up, and the eight it becomes do. Three runs on `amoeba-2`, a server with 16 processors (`make demo`, 29 December 2026, with virtax 0.1.24, output [1](docs/evidence/m42/demo-1.txt), [2](docs/evidence/m42/demo-2.txt), [3](docs/evidence/m42/demo-3.txt)):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Ticks a second, one machine | 13.5 | 12.9 | 14.7 |
| Ticks a second, the eight it became | 30.1 | 30.0 | 30.1 |
| Players cut off, and rooms split | 0 and 0 | 0 and 0 | 0 and 0 |
| The longest any player heard nothing | 1.8 s | 1.7 s | 2.0 s |

Ten [other runs](docs/numbers.md#the-demo) with older code, on the two days before, had 1.7 to 2.3 s there, and 11.7 to 17.5 ticks in one machine.

virtax can fork a running machine, but whoever is connected stays with the original, however busy it is. With Amoeba half of the callers go along with the copy.

## What about state?

Nothing is synced. Both halves start with the same memory and the same disk, and from then on each goes its own way.

- **A room lives on in one half**, with everybody in it. The other half has a copy of it too, which goes on without callers, and nobody sees that. So there are no two timelines for anyone who plays.
- **Callers who affect each other are one group**, and a group is never split. [You say who belongs together](#connections-that-belong-together): Amoeba cannot know. If everybody is in one world, that world is one group, and it stays in one machine.
- **Where a half needs what the other one does, it has to follow it**, and the program or its setup does that: [a Postgres](docs/postgres.md) whose second half is a copy for readers, [a room with thousands of watchers](docs/watchers.md), and [one world in several machines](docs/one-world.md).
- **What a daughter's rooms changed is only with her.** When she retires, it is lost, unless it was saved outside the machine. Adopt a machine that keeps something with `--stateful`, and no daughter goes without [an order that says so](docs/divide.md#a-family-that-keeps-something).

## Run it

From an empty server to a machine that is divided, and back. You need an x86-64 server with Ubuntu 24.04 or later, KVM, a kernel of 6.17 or later ([how to get one](https://docs.virtax.dev/setup/install/servers#what-you-need)) and 90 GiB of free disk, and a computer with Linux that reaches it over SSH as a user with passwordless `sudo`. Only the first line has to be changed.

**On your own computer:** [virtax](https://docs.virtax.dev/setup/install/one-server) 0.1.25, the only release this version runs on ([v0.4.0](https://github.com/0xNoramiya/amoeba/tree/v0.4.0) is for 0.1.24). Its pool file takes 64 GiB. Leave 20 beside it, or machines hang at their first write.

```sh
SERVER=ubuntu@203.0.113.10
AT=$(ssh "$SERVER" ip -4 route get 1.1.1.1 | sed -n 's/.* src \([^ ]*\).*/\1/p')
CARD=$(ssh "$SERVER" ip -4 route get 1.1.1.1 | sed -n 's/.* dev \([^ ]*\).*/\1/p')
ssh "$SERVER" 'sudo apt-get update && sudo apt-get install -y linux-headers-$(uname -r)'
mkdir -p ~/virtax-one && cd ~/virtax-one
curl -fsSL https://storage.googleapis.com/virtax-releases/install-virtax-install.sh | VIRTAX_VERSION=0.1.25 sh
./virtax-install init --example single-node
sed -i "s/ubuntu@192.0.2.10/$SERVER/; s/192.0.2.10/$AT/; s/\"eth0\"/\"$CARD\"/; s/\"latest\"/\"0.1.25\"/" cluster.toml
./virtax-install up cluster.toml
ssh "$SERVER" 'umask 077; cat > virtax.env' <<< "export VIRTAX_API=$AT VIRTAX_API_KEY=$(cat .virtax-state/api-key)"
```

**On the server:** what Amoeba is built with, virtax's command `vx`, and this repository.

```sh
sudo apt-get update
sudo apt-get install -y git curl jq make clang gcc libbpf-dev libelf-dev zlib1g-dev libzstd-dev musl-tools golang-go
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -t x86_64-unknown-linux-musl
curl -fsSL https://storage.googleapis.com/virtax-releases/install-vx.sh | VIRTAX_VERSION=0.1.25 sh
git clone https://github.com/0xNoramiya/amoeba ~/amoeba
```

**On your own computer again**, in the same shell: our guest service. No machine may be running when `virtax-install` brings it to the worker.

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

**And back.** The last two lines take Amoeba off the server.

```sh
exec 3>&- 4>&-
D=$(sudo amoeba --json family "$M" | jq -r '.families[0].family.members[1].machine')
sudo amoeba retire "$D" --drain
sudo amoeba retire "$M"
vx machine stop "$M" --force --wait; vx machine remove "$M"; vx disk remove "$DISK"; vx network remove "$NET"

sudo systemctl disable --now amoeba; sudo systemctl stop amoeba-registry
sudo rm -rf /sys/fs/bpf/amoeba /run/amoeba /var/lib/amoeba /etc/amoeba /etc/systemd/system/amoeba.service /usr/local/bin/amoeba
```

`make demo` shows it without anything of yours. The page is then at `http://127.0.0.1:8090` on the server; [how to see it from elsewhere, and play](docs/numbers.md#seeing-the-demo). `sudo amoeba watch MACHINE --above 85%` has a machine divide when it is busy, and shrink when it is not. `make rig` divides a machine in QEMU, without virtax and without KVM.

## How it works

1. **Gate.** Half of the connections are chosen. Their packets are stopped, both ways, and held.
2. **Capture.** virtax takes a point of the machine, the *mother*. That stops her for a moment, [at most 31 ms](docs/virtax-notes.md#what-a-division-rests-on) by what her callers heard, and she runs on.
3. **Birth.** virtax starts the *daughter* from the point. Our guest service gives her the family's address, and has OpenSSL and BoringSSL in her draw from new seeds.
4. **Open.** The moving connections are hers from here on, and what was held is passed on.
5. **Reap.** Each half's copies of the other's connections are reset.

Two eBPF programs at each machine's tap decide which half a packet belongs to. They change its hardware addresses and nothing else. They sit in front of virtax's own program, a place virtax does not offer officially. boxd told us it plans tc plug points in the network path, which would suit them better. If anything fails before the gate opens, the daughter is destroyed and the mother goes on with everyone.

Without the gate, 30 of 30 connections that talked were lost, each time: they had heard answers the daughter does not know she gave. So it goes for [each step that was left out](docs/divide.md#without-a-step). The gate is also a TLA+ model (`make model`): no broken connection in 195,777 states, and one after seven steps without the gate.

[`docs/divide.md`](docs/divide.md) is the manual page: what a daughter inherits and what she does not, as `fork(2)` has it for processes.

## Connections that belong together

Two players of one room must not end up in two machines. So connections can be put in groups, and a group moves whole or stays whole. Either each has a port, or it is what a newcomer asks for:

```sh
sudo amoeba adopt MACHINE --group 7000-7015                                  # sixteen groups, one at each port
sudo amoeba adopt MACHINE --port 8080 --group-by 'GET /room/([^ /?]+)'       # one for each room behind one port
```

In the second case the call has to be answered before anybody knows the room. Linux can do that with a SYN cookie, a number made with a secret, and then remembers nothing about the caller. A copied kernel has the same secret, so the other half can go on from there ([how](docs/divide.md#groups-that-are-asked-for)). On the way the daemon changes one field, the timestamp that the caller's first packet echoes, and nothing else. First words that come in several packets go on as one. `--pin` names a group that always stays with the first machine.

A program needs to know nothing of all this. One that wants to can have commands run before and after a division, read who moved, and call its mother ([help for programs](docs/divide.md#help-for-programs-that-want-it)). Three examples need that, and are not what Amoeba does by itself: [a Postgres](docs/postgres.md) whose daughter becomes a read-only copy that follows the first machine, [one room with thousands of watchers](docs/watchers.md), and [one world whose players are in several machines](docs/one-world.md).

## Move and Amoeba

virtax has a live [Move](https://docs.virtax.dev/build/move): a running machine goes to another server, connections included. So a connection that outlives a change of machine is nothing new, and not ours. **A Move relocates one machine. Amoeba divides one into two.**

| | Move | Amoeba |
|---|---|---|
| Afterwards | one machine, on another server | two machines, on the same server |
| Connections | all go along | each goes on with exactly one half |
| Longest silence of a caller, p50 and p99 | 164 and 238 ms with 100 connected, between our two servers, with virtax 0.1.21 | 200 connected: 414 and 456 ms for those who move, 55 and 109 for those who stay |
| | | 2,000 connected: 939 and 1,245 ms, and 413 and 715 |

We measured both. A Move is quicker: it holds the machine still only for what she wrote last, for 68 ms at p50 between our servers and [31 by virtax's figures](https://docs.virtax.dev/internals/performance). In a division the moving connections wait until there is a second machine. [More on both](docs/move.md).

## Numbers

Kernel 6.18.0-boxd6, virtax 0.1.23, 27 December 2026. Both servers are boxd machines in Frankfurt, virtual themselves: `amoeba` with 8 processors, `amoeba-2` with 16. The callers were machines on the same server, or came from outside where it says so.

| | | Server |
|---|---|---|
| The gate is shut | p50 401 ms, worst 443 with 200 connected; 653 and 721 with 2,000 | `amoeba-2` |
| The longest silence with nothing dividing | p50 16 ms, worst 29 with 200; 119 and 230 with 2,000 | `amoeba-2` |
| 1,000 divisions, four families at once | all went through. 800 connections and 722,402 short ones: none lost. The gate shut p50 567 ms, worst 1,738 | `amoeba-2` |
| 100 callers from outside, three divisions | none lost, longest silence 445 ms, the same sequence numbers at both ends | `amoeba-2` |
| Sixteen rooms behind one port, callers from outside | 320 players, at most 9,801 packets a second: no room split, nobody lost, longest silence 0.66 s. With 1,060 players the server's way out was full, and it was [12.0 s](docs/pause.md#rooms-with-callers-from-outside) | `amoeba-2` |
| A Postgres with 8 writers and 40 readers | 48 divisions, nobody lost, the same rows in both halves. 2,372 reads a second in one, 4,320 in two. [A writer waited 3.4 s at worst](docs/postgres.md#numbers), and with virtax 0.1.21 once 8.0, when the server's disk stood still | `amoeba-2` |
| One room with 50 players and 4,000 watchers | 22.5 ticks a second in one machine, 29.9 in four, in the middle one of three runs. A watcher heard nothing for [3.4 s](docs/watchers.md#why-watchers-wait-so-long) at worst | `amoeba-2` |
| One world with 2,000 players, in a program that helps | 18.2 ticks a second in one machine, 29.9 in two and 30.0 in four, in the middle one of three runs. While it divides, half of those who stay wait for [1.3 s](docs/one-world.md#what-it-was-measured-to-do) or less and half of those who move for 2.6. At worst it was 3.4, when the server's disk was slow | `amoeba-2` |

[`docs/numbers.md`](docs/numbers.md) has every line with its command, the earlier series and the runs that failed. [`docs/pause.md`](docs/pause.md) says what the pause consists of and what shortened it.

## Limits

One line each. [`docs/limits.md`](docs/limits.md) says more.

- It is for servers whose connections do not depend on each other, or only within a group. Divide a database and you have two.
- To the program, the other half's callers have all hung up at once. If it tells the world, both halves do; if it falls over that, it takes its half along.
- Timers, queue consumers and cron go on in both halves.
- Calls the machine made stay with the mother, and the daughter has to call again.
- The daughter cannot call the first machine at the family's address. That takes a second net.
- A random generator that a program seeded itself goes on the same in both halves: `Math.random` does, and [in Java even `SecureRandom.getInstance("DRBG")`](docs/divide.md#what-java-draws).
- The mother's wall clock can go back by some hundredths of a second.
- Rooms behind one port are split unless `--group-by` can tell them apart.
- `--group-by` needs callers who speak first and unencrypted: no SSH, no TLS.
- Only the first request of a connection counts, so no proxy may mix rooms in one.
- Callers from before `adopt` have no known group and stay with the first machine.
- Whoever dials just as a port is adopted or let go may have to dial again.
- With `--group-by`, one who says nothing for one to two minutes, or does not finish the name in 30 seconds, is refused.
- With `--group-by`, one who dials while a gate is shut waits for up to a second, and for two when a copy is slow.
- `--group-by` sets `tcp_syncookies=2` and `tcp_max_tw_buckets=0` in the machine.
- A machine with one group cannot be divided, and one large group beside small ones does not halve the work.
- When a daughter retires or dies, her disk is deleted, and her groups go on elsewhere as they were at the division. What they changed since is lost, unless it was saved outside. With `--stateful` nobody retires her by mistake, but [she can still die](docs/divide.md#a-family-that-keeps-something).
- Without groups, a caller who dials again may get to the half that does not know what they did before.
- A daughter who is leaving stays until each of her groups has been empty once.
- A family has at most 1,024 named ports and 32 members, and a server 65,536 groups.
- A server keeps track of 262,144 connections. A SYN flood at a port named with `--port` or `--group` alone can fill that, and newcomers to a daughter's group are then dropped.
- TCP over IPv4 only. UDP callers stay with the first machine, and a daughter's copy of the program may speak to them too.
- TCP in IP fragments is not followed.
- The first machine is the door: all packets come in at her tap, and she has to live as long as the family.
- All members are on one server. A second one gained our game [2% with 10,000 players](docs/two-servers.md#what-came-out).
- Only virtax 0.1.25, x86-64 and `oci` machines.
- What runs under `vx machine exec` ends in the daughter as soon as any of it says something. SSH sessions go on.
- Every member needs her whole size of the server's memory, and what points have left under her besides. A server of 32 GiB holds [13 members of 2 GiB, or 3 of 8](docs/virtax-notes.md#the-upgrade-to-0125). When there is no room, `divide` says so and nothing is done.
- A program that uses gigabytes all the time is slow for seconds around the gate, not only behind it: [four Minecraft worlds](docs/minecraft.md#what-was-tried) made 2 to 9 of 20 ticks a second for 4 to 8 seconds before it. Four that were too much for one machine went [from about 10 ticks a second to between 17.7 and 20](docs/minecraft.md#worlds-that-are-too-much-for-one-machine) when the server's disk was fast. **When it was slow, all four servers ended themselves and their 24 players were cut off.** `divide` now looks at the disk first, and [refuses](docs/divide.md#when-the-disk-is-slow). That is no promise: a program that ends itself sooner than Minecraft does needs a shorter limit than ours, and only its owner can know.
- Whoever pauses or hibernates a member by hand stops her callers for that long, and hibernating the first machine stops everybody. **v0.4.0 does worse, so take v0.4.1:** it cuts off all callers of a member who hibernates, ends the whole family when it is the first machine, and can leave a point behind when a division is given up.
- If the server's disk stops while the gate is shut, callers wait, up to 5 seconds. Then the division is called off.
- Without the daemon connections go on, but nothing divides, and newcomers are spread by the last counts.
- `amoeba isolate` takes a caller out of their group, does not clean the mother of what they left running, and its fakes cover only plain secrets in files and in the memory of processes.

## What is new here

One running machine becomes two, and its open client connections are divided between them, without changing the program: that is our claim. The second: the two halves share a secret, so either one can finish the other's handshake. We found no earlier use of that. The Postgres, the watchers and the shared world are apart from both: the first needs a setup, and in the other two the program has to help. That several servers have one world [is older too](docs/one-world.md#who-did-it-before): MultiPaper does it for Minecraft.

All of it was made during the hackathon, on older ideas: live migration (Clark et al., 2005) and virtax's Move, Split/Merge (2013), TCP handoff in LARD (1998), a handshake finished elsewhere (US patent 9,749,354, and fcvm, where it is a defect), SnowFlock and Kaleidoscope, honey-patches, `killcx`, BoringSSL's `MADV_WIPEONFORK`, and k7d. [What each did, and how this differs](docs/older-work.md).

Copied machines repeating random numbers is a known problem, and others repair it too. We do it because a clean division needs it, not as something new.

## Licences

`bpf/` is GPL-2.0-only, since the kernel lends some of its functions only to that. `bpf/amoeba.h` is GPL-2.0-only or MIT. Everything else is Apache-2.0.
