<!-- SPDX-License-Identifier: Apache-2.0 -->
<p align="center"><img src="docs/banner.svg" width="100%" alt="Amoeba. Split a live machine. Stay connected."></p>

<p align="center">
  <a href="https://github.com/0xNoramiya/amoeba/actions/workflows/check.yml"><img src="https://github.com/0xNoramiya/amoeba/actions/workflows/check.yml/badge.svg?branch=main" alt="check"></a>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/release-v0.5.0-2f80b8?labelColor=211f22" alt="release: v0.5.0"></a>
  <a href="https://github.com/boxd-sh/virtax"><img src="https://img.shields.io/badge/virtax-0.1.26%2C%20unmodified-7359b2?labelColor=211f22" alt="virtax: 0.1.26, unmodified"></a>
  <a href="#run-it"><img src="https://img.shields.io/badge/Linux-6.17%2B%20x86--64-2b8a61?labelColor=211f22" alt="Linux: 6.17 or later, x86-64"></a>
  <a href="#find-your-way"><img src="https://img.shields.io/badge/built%20with-Rust%20and%20eBPF-c1544a?labelColor=211f22" alt="built with Rust and eBPF"></a>
  <a href="#licences"><img src="https://img.shields.io/badge/licence-Apache--2.0%2C%20eBPF%20GPL--2.0-9a6419?labelColor=211f22" alt="licence: Apache-2.0, eBPF GPL-2.0"></a>
</p>

<p align="center">
  <a href="https://youtu.be/IYIWkPVZpPo"><img src="docs/button-film.svg" height="44" alt="Watch the film (2:50)"></a>
  <a href="https://halves.amoeba-2.boxd.sh"><img src="docs/button-site.svg" height="44" alt="Split a machine yourself"></a>
</p>

**Amoeba divides a running virtual machine in two and distributes its open TCP connections between the halves.** Each connection continues with exactly one half. No client reconnects, and neither the program, the guest kernel, the clients nor the hypervisor is changed. The machine runs a small service of ours beside the program. It works with [virtax](https://github.com/boxd-sh/virtax) 0.1.26.

<p align="center"><a href="https://halves.amoeba-2.boxd.sh"><img src="docs/visit.webp" width="100%" alt="A visitor swims in machine A among programs and presses Split machine. The page says that the memory is being copied, and messages keep coming. Then none come for 0.53 seconds, and there are two machines. The visitor is in B, and the page says: You moved from A to B. Same connection. No messages missed."></a></p>

*One visit to the live page on 30 December 2026, at its real speed. The page runs v0.4.1. The pink one is the visitor, a test program in a real browser, and the robots are programs too. Six of the twelve connections moved, and none was lost. The page received nothing for 0.53 s ([what the page and the server recorded](docs/evidence/m45/site.txt)).*

**Try it: [halves.amoeba-2.boxd.sh](https://halves.amoeba-2.boxd.sh).** You press a button, and the machine that serves you is divided while you are connected to it. What moves there is the TCP connection that boxd's web proxy holds into the machine for you, one for each visitor. The server may be asleep or closed for the day. [How the page works](site/README.md).

## Why it is hard

virtax can already start a copy of a running machine. Both then hold the same TCP sockets, but each client exists only once. If both answer, the client receives two different streams. If the copy starts from a snapshot that is even one answer too old, the client has acknowledged bytes that the copy never sent, and that connection can never continue: [in six runs of six](docs/design.md#why-each-step-is-needed), all 30 connections that were to move and were exchanging data were lost.

So each connection needs one owner at every moment, and the change of owner has to fall exactly on the snapshot, for hundreds of connections at once, under load, and with a way back if the copy does not start.

## How it works

<!-- figure where -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="docs/figures/where-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="docs/figures/where-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/figures/where-dark.svg">
  <img src="docs/figures/where.svg" width="760" alt="Callers reach a family at one TCP address. Their packets arrive at the tap of the first machine, called the door. Two eBPF programs of Amoeba are attached to the tap of each machine: to_guest for packets to the machine, and from_guest for packets from it, ahead of virtax's own program. Packets of the daughter's callers are redirected from the door to the daughter's tap and back. The daemon amoebad records in eBPF maps which member owns which connection, holds packets while a gate is shut, and asks virtax through its public API for a snapshot and for a machine started from it. The guest service newborn runs in each machine beside the program.">
</picture>

**Where Amoeba sits.** Green is Amoeba, the rest is there without it. virtax is not changed: Amoeba uses its public API and attaches its programs ahead of virtax's own at each tap. A *family* is a machine and all that descend from it. The packets of all its callers (its clients) arrive at the tap of the first machine, its network interface on the host. In this role it is the *door*. In the code: [the eBPF programs](bpf/amoeba.bpf.c), [the daemon](crates/amoebad/src), [the guest service](crates/newborn/src).
<!-- end of figure -->

1. **Gate.** Half of the connections are chosen. From now on none of their packets passes: what the clients send is held, and what the machine sends is dropped.
2. **Capture.** virtax takes a snapshot of the machine, the *mother*, which runs on. virtax answers this call after 2.5 ms at the median and 4.7 at worst.
3. **Birth.** virtax starts the copy, the *daughter*. Our guest service gives it the family's address and new random seeds.
4. **Open.** The held connections now belong to the daughter, and what was held is delivered. What the mother sent behind the gate the daughter sends itself: it has the same data in its memory.
5. **Reap.** In each half, the daemon resets the copies of the other half's connections.

<!-- figure course, short -->
<picture>
  <source media="(max-width: 640px) and (prefers-color-scheme: dark)" srcset="docs/figures/course-narrow-dark.svg">
  <source media="(max-width: 640px)" srcset="docs/figures/course-narrow.svg">
  <source media="(prefers-color-scheme: dark)" srcset="docs/figures/course-dark.svg">
  <img src="docs/figures/course.svg" width="760" alt="The gate is shut for 390 ms at the median of 20 divisions, 356 ms at least and 436 ms at most. Of this, virtax takes 341 ms to start the daughter and answers the capture call after 2.5 ms. The mother runs on after the capture. Callers that stay continue throughout. Callers that move receive nothing while the gate is shut, and then hear from the daughter.">
</picture>

**The course of one division, to scale.** v0.4.1, virtax 0.1.24, `amoeba-2`, 16 processors, its host not busy: 20 divisions one after another, with 200 callers connected and 100 of them moving. The gate is shut for 390 ms at the median and 436 ms at worst, and most of that is virtax starting the daughter. The gap in the line of the mother is the capture call, 2.5 ms at the median. How long the mother stands still for it was not measured by itself. Callers that stay are drawn as continuing. How much they notice is measured in the evaluation. Raw output: [every step of the 20](docs/evidence/m44/steps.txt), [the test](docs/evidence/m42/pause.txt).
<!-- end of figure -->

If something fails before the gate begins to open, the division is called off: the daughter is destroyed, and the mother goes on with every connection. That holds when the daemon, the command or the daughter [is killed there](docs/deaths.md), too. A daughter that dies later takes along the callers that had moved or were just moving. The [design](docs/design.md) has the path of each packet, the invariant, and what breaks without each step.

**State is copied, not synchronized.** Both halves start with the same memory and disk, and each goes its own way. This suits servers whose connections are independent of each other or fall into groups, such as rooms, that [move as a whole](docs/divide.md#groups). A database divided as it is becomes two databases.

## Contributions

1. **A division of a live machine that keeps every connection**, by a hold on the moving connections around the snapshot. The program, guest kernel, clients and hypervisor are not changed. *Evidence:* [2,000 connections, open through seven divisions](docs/evidence/m42/demo-1.txt), and [1,000 divisions under 726,918 connections of 1 to 3 seconds](docs/evidence/m42/soak.txt), none lost in either.
2. **An argument that the hold is enough, and that connections break without it.** In a TLA+ model of one connection, all 195,777 states keep the invariant, and it breaks when nothing holds what the mother sends. Leaving out one step at a time on real machines shows what each is for. *Evidence:* [model](docs/design.md#the-invariant-and-the-model), [ablation](docs/design.md#why-each-step-is-needed).
3. **Either half can complete a TCP handshake that the other began**, because the copied kernel holds the same SYN cookie secret. This lets connections to one port be assigned by what they request, with no proxy in the connection and no socket state moved. The daemon holds only a client's first request, and passes it on. *Evidence:* [a recorded handshake](docs/group-by.md), [320 players in 16 rooms, none split](docs/evidence/m25/outside-rooms.txt).
4. **An implementation for unmodified virtax**, tested by [killing the daemon, the command and the daughter at every step](docs/deaths.md) of a division, and measurements that include the runs that failed. *Evidence:* [evaluation](docs/evaluation.md), [notebook](docs/numbers.md), and 68 tests. **The full list ran twice on virtax 0.1.26 and did not pass as a whole either time**: [64](docs/evidence/m50/list.txt) and then [65](docs/evidence/m51/list.txt) of 68 passed. The four that failed first [passed when repeated](docs/evidence/m50/again.txt), two of them with the test corrected. But then a fifth, `disk fast`, failed twice and cut off callers, until we [gave its program more time](docs/numbers.md#conditions). In the second run two failed and `disk fast` was not tested, because of a slow disk and a mistake in a test. These three [passed when repeated](docs/evidence/m51/again.txt), one of them once it ran alone. [Why each failed](docs/evaluation.md#runs-that-failed).

The idea of 1 is older than Amoeba: a [US patent filed in 2010](docs/related-work.md) has an overloaded VM cloned and its sessions shared out between the two. We found no implementation of it from before this hackathon, and no earlier use of 3, when we searched on 26 and 30 December 2026. Also not ours: that a connection can outlive a change of machine, which live migration and virtax's own [Move](docs/move.md) do, that machines can be copied while they run, and that copies must draw new random numbers. [Related work](docs/related-work.md) says what each did and how this differs, and [questions](docs/questions.md) has short answers to what a sceptical reader asks. All of this repository was made during the hackathon.

## Results

v0.4.1 on virtax 0.1.24, 29 December 2026, one server with 16 processors, callers on the same server. v0.5.0 was measured on another server, with 8: [what differs](docs/virtax-notes.md#the-upgrade-to-0126).

**No connection was lost, hung or got a wrong answer in any of these runs.** *Silence* is the longest time in which one client received nothing.

| | Median | Worst | Runs | Raw output |
|---|---|---|---|---|
| Silence of a client that moves, one division at a time | 405 ms | 464 ms | 20 divisions, 200 clients | [pause](docs/evidence/m42/pause.txt) |
| of a client that stays | 50 ms | 84 ms | the same | |
| with nothing dividing | 15 ms | 35 ms | 10 runs | |
| Gate shut, four divisions at a time | 567 ms | 1,020 ms | 1,000 divisions, none called off, 800 clients that dial again every 1 to 3 s | [soak](docs/evidence/m42/soak.txt) |
| Silence of any client in these | | 1,244 ms | the same | |
| Silence of any player while one busy game server becomes eight | | 2,045 ms | 3 runs, 2,000 players each | [1](docs/evidence/m42/demo-1.txt), [2](docs/evidence/m42/demo-2.txt), [3](docs/evidence/m42/demo-3.txt) |

That game should make 30 ticks a second. One machine made 13.5, 12.9 and 14.7 in the three runs, and eight made 30.1, 30.0 and 30.1.

virtax's Move, which takes a whole machine to another server, is quicker: 164 ms at the median and 441 at worst, measured under other conditions. It prepares the machine at its new place while the old one runs on. The [evaluation](docs/evaluation.md) has the setup, the distributions, older results with Postgres, Minecraft and callers from another network, the runs that failed, and what these numbers do not show.

**A program that nobody changed.** An [Etherpad](docs/etherpad.md), a server for texts that people write together, was divided while they wrote. People who share a text stayed together, nobody connected again, and every word was there exactly once. With browsers it needs a small proxy in the same machine.

**Death at every step.** We killed the daemon, the command that ordered the division, the daughter, or the daughter and the daemon together, at every step of a division. Each connection ended up with exactly one half, or its caller was told that it is lost: [what that found](docs/deaths.md).

## Run it

**Without a server of your own:** fork this repository, open *Actions*, allow workflows if GitHub asks, choose *try* and press *Run workflow*. In six to eight minutes GitHub installs virtax on one of its free runners, divides a machine there while callers talk to it, and says on the page of the run what became of them ([the workflow](.github/workflows/try.yml), [what it printed for us](docs/evidence/m49/try-1.txt)).

**On your server:** these commands go from an empty server to a divided machine, and back. You need

- an x86-64 server with KVM, Ubuntu 24.04 or later, a kernel of 6.17 or later ([how to get one](https://docs.virtax.dev/setup/install/servers#what-you-need)) and 90 GiB of free disk;
- a computer with Linux that reaches it over SSH as a user with passwordless `sudo`.

Only the first line has to be changed.

**1. On your own computer:** install [virtax](https://docs.virtax.dev/setup/install/one-server) 0.1.26, the only release this version runs on ([v0.4.1](https://github.com/0xNoramiya/amoeba/tree/v0.4.1) is for 0.1.24). Its pool file takes 64 GiB. Leave 20 beside it, or machines hang at their first write.

```sh
SERVER=ubuntu@203.0.113.10
AT=$(ssh "$SERVER" ip -4 route get 1.1.1.1 | sed -n 's/.* src \([^ ]*\).*/\1/p')
CARD=$(ssh "$SERVER" ip -4 route get 1.1.1.1 | sed -n 's/.* dev \([^ ]*\).*/\1/p')
ssh "$SERVER" 'sudo apt-get update && sudo apt-get install -y linux-headers-$(uname -r)'
mkdir -p ~/virtax-one && cd ~/virtax-one
curl -fsSL https://storage.googleapis.com/virtax-releases/install-virtax-install.sh | VIRTAX_VERSION=0.1.26 sh
./virtax-install init --example single-node
sed -i "s/ubuntu@192.0.2.10/$SERVER/; s/192.0.2.10/$AT/; s/\"eth0\"/\"$CARD\"/; s/\"latest\"/\"0.1.26\"/" cluster.toml
./virtax-install up cluster.toml
ssh "$SERVER" 'umask 077; cat > virtax.env' <<< "export VIRTAX_API=$AT VIRTAX_API_KEY=$(cat .virtax-state/api-key)"
```

**2. On the server:** install the build tools, virtax's command `vx`, and this repository.

```sh
sudo apt-get update
sudo apt-get install -y git curl jq make clang gcc libbpf-dev libelf-dev zlib1g-dev libzstd-dev musl-tools golang-go
curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -t x86_64-unknown-linux-musl
curl -fsSL https://storage.googleapis.com/virtax-releases/install-vx.sh | VIRTAX_VERSION=0.1.26 sh
git clone https://github.com/0xNoramiya/amoeba ~/amoeba
```

**3. On your own computer again**, in the same shell: add our guest service to the cluster. No machine may be running while `virtax-install` does this. If it is interrupted, repeat its last line, and then `sudo systemctl restart virtax-control` on the server ([why](docs/virtax-notes.md#found-on-the-way)).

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

**4. On the server**, in one `bash` shell: start a machine with an echo server, connect two callers, and divide it.

```sh
. ~/virtax.env; . ~/.cargo/env; PATH=~/.local/bin:$PATH; cd ~/amoeba
make install                                    # the daemon, as a service

NET=$(vx network create --name first --json | jq -r .id)
DISK=$(vx disk from-image docker.io/library/busybox:1.37 --json | jq -r .id)
vx disk wait "$DISK"
M=$(vx machine create "$DISK" --net "eth0=$NET" --service amoeba --json -- nc -ll -p 7000 -e cat | jq -r .id)
vx machine wait "$M" running
AT=$(vx machine get "$M" --json | jq -r '.shape.devices[] | select(.kind == "net").address')

until (exec 3<> "/dev/tcp/$AT/7000") 2>/dev/null; do sleep 0.1; done    # until the echo server listens
exec 3<> "/dev/tcp/$AT/7000" 4<> "/dev/tcp/$AT/7000"
sudo amoeba adopt "$M" --port 7000              # the connections on port 7000 may move, each by itself
sudo amoeba divide "$M"
sudo amoeba family                              # two machines, with one caller each
for caller in 3 4; do echo "caller $caller is still here" >&$caller; read -rt 10 said <&$caller; echo "$said"; done
```

**5. And back**, in the same shell. The last two lines remove Amoeba from the server.

```sh
exec 3>&- 4>&-
D=$(sudo amoeba --json family "$M" | jq -r '.families[0].family.members[1].machine')
sudo amoeba retire "$D" --drain
sudo amoeba retire "$M"
vx machine stop "$M" --force --wait; vx machine remove "$M"; vx disk remove "$DISK"; vx network remove "$NET"

sudo systemctl disable --now amoeba; sudo systemctl stop amoeba-registry
sudo rm -rf /sys/fs/bpf/amoeba /run/amoeba /var/lib/amoeba /etc/amoeba /etc/systemd/system/amoeba.service /usr/local/bin/amoeba
```

[What these five blocks print](docs/evidence/m45/first-run.txt), run word for word on 30 December 2026 with v0.4.1 and virtax 0.1.24: from an empty server and back in four and a half minutes. With 0.1.26 we ran the first four [on a runner of GitHub](docs/evidence/m49/try-4.txt), and [the last two](docs/evidence/m50/blocks.txt) on our server.

`make demo` starts a game with 2,000 players that divides from one machine to eight ([a recording, and how to see its page](docs/numbers.md#seeing-the-demo)). `make rig` divides a machine in QEMU, without virtax and without KVM. The [manual](docs/divide.md) has every command, among them `amoeba watch`, with which a machine divides by itself when it is busy.

## Limits

The most important ones. [All of them](docs/limits.md).

- **A large, busy program on a slow disk can end itself.** Four Minecraft servers did, and 24 players were cut off. Amoeba now [measures the disk first and refuses](docs/divide.md#when-the-disk-is-slow), which helps most programs and is no promise. A program that cannot stand still for long needs [a limit of its own](docs/divide.md#choosing-the-limit), or no division.
- To the program, the other half's callers seem to have hung up all at once. If it tells the world, both halves do.
- Timers, queue consumers and calls to the outside continue in both halves.
- When a daughter retires or dies, what only it changed is lost, unless it was saved outside the machine.
- The first machine has to live as long as the family, and all members are on one server.
- TCP over IPv4 only. Groups that are named in the request need clients that speak first and unencrypted.
- Random generators that a program seeded itself continue alike in both halves.
- It runs on virtax 0.1.26 only, on x86-64.

## Find your way

| | |
|---|---|
| [`docs/`](docs/README.md) | [Design](docs/design.md), [evaluation](docs/evaluation.md), [manual](docs/divide.md), [limits](docs/limits.md), [questions a reader asked](docs/questions.md), [related work](docs/related-work.md), examples, laboratory notes, and a [glossary](docs/README.md#terms) |
| [`docs/evidence/`](docs/evidence/README.md) | Raw outputs, by claim |
| [`bpf/amoeba.bpf.c`](bpf/amoeba.bpf.c) | The two eBPF programs that decide which half a packet belongs to |
| [`crates/amoebad/`](crates/amoebad/src/divide.rs) | The daemon. `divide.rs` has the steps of a division |
| [`crates/newborn/`](crates/newborn/src/service.rs) | The guest service in each machine |
| [`crates/swarm/`](crates/swarm/src/main.rs) | The load generator |
| [`model/`](model/Division.tla) | The TLA+ model |
| [`rig/`](rig/README.md), [`e2e/`](e2e/all.sh) | Tests in QEMU, and tests and measurements on virtax |
| [`demo/`](demo/demo.py), [`site/`](site/README.md) | The game and the examples, and the live page |

[Build and test](docs/build.md) says what `make check`, `make decide`, `make model` and `make rig` need. [CHANGELOG](CHANGELOG.md), [how to cite](CITATION.cff).

## Licences

`bpf/` is GPL-2.0-only, because the kernel offers some of its functions only to such programs. `bpf/amoeba.h` is GPL-2.0-only or MIT. Everything else is Apache-2.0.
