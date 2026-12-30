<!-- SPDX-License-Identifier: Apache-2.0 -->
# Build and test

To install Amoeba on a server, follow [Run it](../README.md#run-it). This page is for those who want to change or check it.

## What is where

| Folder | |
|---|---|
| `bpf/` | The two eBPF programs that decide which member a packet belongs to, in C |
| `crates/amoebad/` | The daemon and the command `amoeba`, in Rust |
| `crates/newborn/` | The guest service that runs in every machine, in Rust. `guest/newborn.c` is its first version, kept to compare the two |
| `crates/swarm/` | The load generator |
| `proto/` | The interfaces to virtax and to the guest service |
| `model/` | The TLA+ model of the gate |
| `rig/` | A division between two QEMU machines, without virtax; test programs in C; the packet-by-packet test of the eBPF programs |
| `e2e/` | The tests and measurements on a virtax server |
| `demo/` | The arena and the programs of the examples |
| `site/` | [The public page](../site/README.md) on which visitors divide a machine themselves |
| `deploy/` | The installer and the unit of the daemon |
| `tools/` | Formatting, lint, and the script that draws the figures |
| `docs/evidence/` | [Raw outputs](evidence/README.md) |

## On any computer

Linux on x86-64, without root, KVM or virtax. On Ubuntu 24.04:

```sh
sudo apt-get install -y clang libbpf-dev libelf-dev zlib1g-dev libzstd-dev musl-tools
rustup toolchain install stable --profile minimal -c clippy,rustfmt -t x86_64-unknown-linux-musl
```

`make check` also needs Python 3.12, Node 22 or later, and [uv](https://docs.astral.sh/uv/). It fetches the formatters in fixed versions with `uvx` and `npx`.

| Command | What it checks |
|---|---|
| `make check` | Format of all sources (`rustfmt`, `ruff`, `clang-format`, `shfmt`, `prettier`), lines of at most 120 columns, links in the documents, figures that no longer fit their data, `clippy`, and the unit tests in Rust, JavaScript and Python |
| `make format` | Formats everything |
| `make figures` | Draws the figures from `docs/evidence` and writes their captions and tables into the documents |
| `make model` | Has TLC visit every state of the [model](design.md#the-invariant-and-the-model) in four configurations, two of which must fail. Needs Java 11 |

## With root

| Command | Needs | What it checks |
|---|---|---|
| `make decide` | `clang`, `gcc`, `libbpf` | Loads the eBPF programs and runs them on one packet for each case they distinguish |
| `make rig` | also QEMU, `busybox-static`, `cpio` and a kernel image that can be read | Divides a QEMU machine with 80 connections, twice, without virtax. Works without KVM, slowly |
| `make ablate` | the same | The same with one step left out at a time |
| `make twins` | the same | Whether two copies of a machine draw the same random numbers |
| `make same` | the same | Whether the guest service in Rust answers as the one in C |

## On a virtax server

With virtax 0.1.26, `VIRTAX_API` and `VIRTAX_API_KEY` set, the package `strace`, and our guest service in the cluster:

| Command | |
|---|---|
| `make install` | Builds the daemon and runs it as a service |
| `make e2e` | The 68 tests, about an hour. They kill, stall and remove things on purpose: not for a server that others use |
| `make soak` | 1,000 divisions |
| `make demo` | A game with 2,000 players that divides from one machine to eight, and a page that shows it. [How to see the page from elsewhere](numbers.md#seeing-the-demo) |

Not among the 68, because they download images and programs of others: the examples with [Minecraft](minecraft.md) and [Etherpad](etherpad.md#run-it).

`make e2e` has a few deaths of `e2e/deaths.py`. [All of them](deaths.md#run-it) take two hours.

How to repeat a measurement is [in the evaluation](evaluation.md#how-to-repeat-it).

## On a free runner of GitHub

The workflow [`try`](../.github/workflows/try.yml) needs no server. It turns an `ubuntu-24.04` runner, which has 4 processors, 16 GB and `/dev/kvm`, into one with [`e2e/runner.sh`](../e2e/runner.sh), runs blocks 1 to 4 of the README's "Run it" word for word, and then [`e2e/try.py`](../e2e/try.py), which divides one machine into four while 220 callers are connected. It fails when a caller is cut off, hangs or gets a wrong answer. Start it by hand under *Actions*, in this repository or in a fork, or push a branch called `try`.

It shows that Amoeba works on a server that is not ours. Its times are not measurements: nobody knows what else runs beside the runner.

## Rules that a change must keep

1. The gate is shut before the capture. Otherwise [connections hang](design.md#the-invariant-and-the-model).
2. An eBPF program that does not judge a packet returns `TCX_NEXT`, so that virtax's own program sees it. `TCX_PASS` would end the chain and go around virtax's rules.
3. The eBPF programs change hardware addresses and nothing else.
4. `OWNERS` is a plain hash map, never an LRU. An entry that is evicted silently would lose a connection.
5. virtax is used as it is released. What we found in it is in [virtax-notes.md](virtax-notes.md).
6. A number in a document has a raw output in `docs/evidence`, which names its command, commit and date. Some of the oldest do not; for them the commit is the one that added the file.
7. A defect gets a failing test before it is repaired.
