<!-- SPDX-License-Identifier: Apache-2.0 -->
# The rig

Divides a real running machine without KVM and without virtax, to test the parts of Amoeba that can be tested that way. It is slow, and its times mean nothing. Its results do.

```sh
sudo apt install clang libbpf-dev libelf-dev zlib1g-dev libzstd-dev gcc make cpio busybox-static qemu-system-x86 python3
bash rig/images.sh                          # builds the programs and two small images
sudo python3 rig/divide.py                  # divides, divides the daughter, sends newcomers to the youngest
sudo python3 rig/divide.py --once --skip gate     # leaves one step out: gate, address, arp or reap
sudo python3 rig/divide.py --abort          # the daughter dies before the gate opens
bash rig/twins.sh && sudo python3 rig/twins.py    # two copies of a machine with a warm Node in it
```

It needs a kernel image in `/boot` with virtio built in (Ubuntu's are) and boots the newest one there. `sudo` is only for reading that file. A server whose kernel comes from outside has none: `sudo apt install --no-install-recommends linux-image-virtual-hwe-24.04` puts one there, and nothing boots into it but the rig.

## What is real and what is not

Four emulated machines. One is a host with three network cards standing for three taps. The others are guests, and a daughter is a QEMU snapshot of her mother, restored beside her: the same memory, sockets and all.

- Real: the eBPF programs on a real kernel, the guests' TCP, the copies, every byte checked end to end.
- Stood in for: virtax's own program at the tap. `standin.bpf.c` applies its two rules that matter here, last in the chain as virtax's is: a machine speaks only from its own addresses, and ARP is answered only when asked in its own name.
- Left out: taps with unfinished checksums and large segments, the ingress node, several workers, and time.

## Reading the result

```
FINAL connections=80 lost=0 hung=0 wrong=0 quiet_unanswered=0 replies=151621 ticks=23137 longest_silence=3.03s
UPSTREAM 10.64.0.2:55666 calls        the first machine's call out, never broken
UPSTREAM 10.64.0.3:41318 calls        the daughter called again, from an address of her own
STAT ... strayed=149 resets=146 ... standin_spoofed=104 standin_arp_refused=0
```

`lost` is a connection that broke, `hung` one that fell silent for good, `wrong` an answer whose running hash or number did not fit. `standin_spoofed` counts what daughters said in the family's name before Amoeba admitted them, which virtax drops by itself. `standin_arp_refused` must be 0.

## The programs

| | |
|---|---|
| `server.c` | the server that divides. Keeps a running hash for each connection, pushes numbered ticks, holds one call upstream. Knows nothing of Amoeba |
| `callers.c` | opens connections and checks every byte. Some stay silent until the end |
| `upstream.c` | a stand-in for a database: checks that heartbeats count up |
| `hostd.c` | Amoeba's host side by hand. Also works on a real worker, with `-` for the stand-in |
| `standin.bpf.c` | virtax's tap program, as far as it matters |
| `wipes.c`, `reseed.c` | a generator like BoringSSL's, and what virtax's guest module does to the kernel's |
