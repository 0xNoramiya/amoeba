<!-- SPDX-License-Identifier: Apache-2.0 -->
# The rig

The rig divides a real running machine without KVM and without virtax. It tests the parts of Amoeba that can be tested that way. It is slow, and its times mean nothing. Its results do.

## What it needs

```sh
sudo apt install clang libbpf-dev libelf-dev zlib1g-dev libzstd-dev gcc make cpio busybox-static qemu-system-x86 python3
```

It also needs a kernel image in `/boot` with virtio built in, as Ubuntu's have. It boots the newest one there. `sudo` is needed only to read that file.
`rig/twins.sh` also needs Node, which it copies into its image.

A server whose kernel comes from outside has no image in `/boot`. This command puts one there, and nothing but the rig boots it:

```sh
sudo apt install --no-install-recommends linux-image-virtual-hwe-24.04
```

## How to run it

```sh
bash rig/images.sh                                # builds the programs and two small images
sudo python3 rig/divide.py                        # divides, divides the daughter, sends newcomers to the youngest member
sudo python3 rig/divide.py --once --skip gate     # leaves one step out: gate, address, arp or reap
sudo python3 rig/divide.py --abort                # the daughter dies before the gate opens
bash rig/twins.sh && sudo python3 rig/twins.py    # two copies of a machine with a warm Node in it
```

## What is real and what is not

The rig is four emulated machines. One is a host, with three network cards that stand for three taps. The others are guests. A daughter is a QEMU snapshot of its mother, restored beside it, with the same memory and the same sockets.

- **Real:** the eBPF programs on a real kernel, the TCP of the guests, and the copies. Every answer is checked end to end.
- **Replaced:** virtax's own program at the tap. `standin.bpf.c` applies the two rules of it that matter here: a machine sends only from its own addresses, and an ARP question is answered only if it is asked from the machine's own address. It is last in the chain, as virtax's program is.
- **Left out:** taps with unfinished checksums and large segments, the ingress node, several workers, and time.

## What it shows

```
FINAL connections=80 lost=0 hung=0 wrong=0 quiet_unanswered=0 replies=151621 ticks=23137 longest_silence=3.03s
UPSTREAM 10.64.0.2:55666 calls        the first machine's call out, never broken
UPSTREAM 10.64.0.3:41318 calls        the daughter called again, from its own address
STAT ... strayed=149 resets=146 ... standin_spoofed=104 standin_arp_refused=0
```

| | |
|---|---|
| `lost` | connections that broke |
| `hung` | connections that fell silent for good |
| `wrong` | answers whose running hash or number did not match |
| `standin_spoofed` | packets that daughters sent from the family address before Amoeba admitted them. virtax drops these by itself |
| `standin_arp_refused` | ARP questions from an address that is not the machine's own. It must be 0 |

`FINAL` also prints `dialed` and `longest_dial`. Both are 0 here, because no connection is opened again.

## The programs

| | |
|---|---|
| `server.c` | the server in the machine that is divided. It keeps a running hash for each connection, sends numbered ticks, and holds one connection to `upstream`. It knows nothing about Amoeba |
| `callers.c` | opens connections and checks the number and the hash in every answer. Some stay silent until the end |
| `upstream.c` | stands in for a database, and checks that heartbeats count up |
| `hostd.c` | Amoeba's host side for use by hand. It also works on a real worker, with `-` in place of the stand-in |
| `standin.bpf.c` | virtax's program at the tap, as far as it matters here |
| `wipes.c`, `reseed.c` | a generator like BoringSSL's, and what virtax's guest module does to the kernel's generator |

The other C programs here are for `make decide` and for the tests in `e2e/`. The first line of each says what it is for and how it is called.
