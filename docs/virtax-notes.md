<!-- SPDX-License-Identifier: Apache-2.0 -->
# Notes on virtax

These are our laboratory notes on virtax: what we found out by trying it, each with the command that showed it. We used 0.1.21 until 27 December 2026, and 0.1.23 since. All of it was tried again with 0.1.23, or read again in its source, except where a line says otherwise ([the list](evidence/m25/rules12.txt)). The server is `amoeba`, itself a virtual machine: 8 processors, 32 GiB, kernel 6.18.0-boxd6. Times are from there unless a line names another server. Raw output is under `docs/evidence/m1/`.

## What Amoeba does with virtax

virtax itself is not patched.

- **Points.** A division is a point of the mother and a machine started from it, both through the Rust SDK. The call for a capture comes back after 2 ms. The mother is stopped for a moment ([how long](#what-a-division-rests-on)) and then runs on. Before that, while no caller has to wait yet, a first point is taken. It keeps the one that counts small.
- **A guest service.** virtax calls the hook `after-start-from-point` of our guest service `newborn`. It gives the daughter the family's address, and makes the OpenSSL and BoringSSL generators in the daughter's programs draw from new seeds.
- **The taps.** Two tcx programs sit in front of virtax's own at each tap. They decide which member a packet belongs to, and change its hardware addresses and nothing else. virtax's program checks what leaves after them, and what it sees are ordinary packets of the first machine. 27 December 2026: virtax does not offer this place officially, and boxd told us it plans tc plug points in the network path, which would suit the programs better.

## What a division rests on

**Is our program before virtax's at a tap?** Yes. `bpftool net show dev TAP` during `python3 e2e/by-hand.py`:

```
virtax-x531e7b6(24) tcx/ingress from_guest prog_id 178 link_id 32
virtax-x531e7b6(24) tcx/ingress at_the_machine prog_id 141 link_id 29
virtax-x531e7b6(24) tcx/egress to_guest prog_id 177 link_id 31
```

`at_the_machine` is virtax's. Nothing of its own is at the tap's egress.

**Does a daughter's answer, handed into the door's ingress, pass virtax's program and leave through the ingress node?** Yes. `e2e/by-hand.py --public --bulk 100`: the callers use the server's public address and ports 30000 to 30003, 41 connections move, lost=0 hung=0 wrong=0 (`public-bulk.txt`).

**Do large segments and unfinished checksums pass the redirect intact?** Yes. In the same run, and in `--twice --bulk 100` over two divisions, 100 MB went each way on a moved connection and the hashes agreed.

**How long is the mother held still by a capture?** At most 31 ms, as the mother's callers see it. `e2e/by-hand.py --capture --talking 4 --quiet 0 --seconds 6`: four connections that ask again as soon as they are answered, two captures in between, longest silence 0.031 s (`capture.txt`). One run, 1 GiB machine that uses little of it.

**Can the mother be captured again at once?** Yes, in the same run: the second capture was asked for as soon as the first point was ready.

**Can the point be removed while the daughter runs?** Yes. Every run does that after the strays (the copies of the other half's connections) are gone.

**After `systemctl restart virtax-worker`, are both programs still attached, in the same order, and the connections alive?** Yes. `e2e/by-hand.py --restart-worker`: virtax puts a new program into its old link (`link_id` stays, `prog_id` changes), ours stay in front, all machines keep running, lost=0 hung=0 wrong=0 (`restart-worker.txt`). Every open `vx machine exec` does break.

**How long is it from shutting the gate to opening it?** 391 to 741 ms by hand, over the runs in `docs/evidence/m1/`. Several of them ran side by side, so this is not a proper measurement. Runs that had the server to themselves took 444 and 491 ms, one run each. Most of it is waiting for the point to be ready (about 110 ms), the machine's start (about 80 ms) and three `vx machine exec` (about 200 ms).

**Does `create ... wait` return before or after the hook?** After. `python3 e2e/service.py` gives a daughter a hook that takes 1.5 s: `vx machine create` and `vx machine wait running` took 1.77 s together, and at the first question the guest service had already finished the hook (`docs/evidence/m3/service.txt`). So `running` includes the hook. virtax gives a guest service 5 s for a hook and carries on without its answer after that, so `amoebad` still has to ask.

**May a copy be on another network than the machine it is a copy of?** Yes. By hand with `vx`: a point of a machine, a new network, and a machine from the point with its net on that network and `--egress eth0=none`. It starts, has an address there, and reaches neither the machine it is a copy of nor the outside (`docs/evidence/m12/other-network.txt`). `amoeba isolate` starts its daughter like this (`docs/isolate.md`).

## Randomness

A warm Node 22 (OpenSSL 3.5.10), unmodified, and a program with a real BoringSSL (`rig/boring.sh` builds it, from commit `f24cd3c` of BoringSSL). Two machines from one point, 130 draws from each (`e2e/twins.py`, `docs/evidence/m12/twins.txt` and `twins-service.txt`):

| | same `randomBytes` | same `randomUUID` | same `Math.random` | same from BoringSSL | `/dev/urandom` the same |
|---|---|---|---|---|---|
| as virtax makes them | 130 | 130 | 130 | 130 | no |
| `newborn fresh` by hand in one | 0 | 125 | 130 | 0 | no |
| guest service `amoeba` in both, nothing by hand | 0 | 125 | 130 | 0 | no |

The processor is an AMD. On an Intel processor BoringSSL mixes random numbers of the processor into each draw, so the copies would differ by themselves. We have not tried that. The 125 UUIDs are the ones Node had ready in its cache of 128. `Math.random` is seeded once. Neither is covered.

## The steps left out, on real virtax

`e2e/by-hand.py --skip STEP`, 60 talking and 20 silent connections, 40 of them moved:

| Left out | lost | hung | silent ones unanswered | copies left over |
|---|---|---|---|---|
| nothing | 0 | 0 | 0 | 0 |
| the gate, with virtax 0.1.21 | 0 | 30 | 0 | 0 |
| the gate, with 0.1.23, five times | 30, 4, 11, 0, 0 | 0, 26, 19, 30, 30 | 0 | 0 |
| the family address | 0 | 30 | 10 | 41 in the daughter |
| the ARP rule | 0 | 30 | 10 | 41 in the daughter |
| provoking strays | 0 | 0 | 0 | 10 in each |
| (the daughter dies before the gate opens) | 0 | 0 | 0 | 0 |

These are the same results as in the rig.

## Found on the way

- **A machine cannot call a public port of a machine on another network.** The ingress node takes the call and wraps it to the worker, and `from_other_hosts` (`worker/ebpf/src/from_other_hosts.rs`, line 150 at v0.1.23) drops it as `OtherNetwork`: it finds the caller among its own nets and does not ask whether the packet came through the ingress node. From the same network it works. The one-server page of the documentation says a machine reaches a public port "as a caller from outside does". Callers from outside have no net and are not affected. This is not reported to virtax yet. That is for the project's owner to decide.
- **The server cannot call its own public address.** The ingress node takes packets from the network card, and these never reach the card. So the callers of `--public` run in a machine.
- After `vx disk copy` one has to wait for the disk before a machine can start from it. Otherwise virtax answers `it is still being made`.
- **virtax keeps 20 GiB of a server's own disk free.** With 21 GiB left, 0.1.24 did not make a disk from an image of about a gigabyte. virtax reports no error: `vx disk wait` waits, and only `vx disk get` says why, under `waiting`. One of our tests hung for 25 minutes that way, and went on within a minute when there was room again.
- A machine cannot start from a point before the point is ready, so all that virtax has to write to its pool first is part of the pause.
- **virtax may do nothing with a machine for a while before it takes a point of it.** When its worker has asked the machine's process something and got no answer in 2 seconds, it does nothing more with that machine for 5 seconds, the next time for 30, and then for 120 (`AGAIN_AFTER` in `worker/bin/src/work.rs`). And when a point was removed while it was being taken, the next point of the same machine took 20 to 28 seconds in 7 of 24 cases, and mostly 0.2 in the others (`e2e/left.py`, [`m36/waits.txt`](evidence/m36/waits.txt)). A division that was called off removes its point, so the one after it can meet this. It then waits up to two minutes, before the gate is shut, so no caller waits with it. For a few hours our own code took this for a slow disk and refused to divide.
- **A second point writes only what changed since the first.** A machine with 2 GiB in use: the first point is ready 1,850 ms after the call, the next 67 to 76 ms after, also when the first was removed in between (`e2e/memory.py`, `docs/evidence/m7/memory.txt`).
- **After a capture the first look at each page inside the machine is slow.** Reading 2 GiB once takes 0.7 s before a capture and 22 s right after one. The second time it is as fast as before. This is measured in a machine that runs inside another one. On a physical server it should be less. Why, and how to see it with virtax alone: [below](#memory-after-a-point).
- **What a point waits for** (0.1.23, a pool in a file, 27 December 2026). It is ready when two writes are flushed: the memory that changed, and its state, with 14.8 MB beside it that are the same every time (`worker/storage/src/engine/state.rs`). In 305 divisions of small machines on `amoeba-2` both together took 66 ms at p50. In 39 of them they took over 200 ms, up to 1.4 seconds and once 4.9, and in each of those one of the two writes took over 80% of the time: 32 times the state, 7 times the memory. No processor time was missing ([`m31/points.txt`](evidence/m31/points.txt)). This note once said that it was the disk. That holds for the 7, the one of 4.9 seconds among them: they waited for the pool. The state was mostly slow for another reason, which the next item describes.
- **On our servers a point can take 0.4 to 0.9 seconds longer, most often after the server has slept.** Some of a server's memory is slow when it is touched for the first time: 5 to 350 µs a page, and 1 to 2 from then on. After boxd has woken a server this holds for all memory that was in use. We have also seen it on both servers without a sleep, and do not know why. virtax 0.1.23 packs 14.8 MB of its guest files again for every point, in whichever of the storage server's heaps a new thread gets, and there were 127 of them, 5.5 GB. If that heap's memory is slow at that moment, it costs half a second, with the gate shut. After a sleep 194 of 1,281 points took more than 200 ms to pack, and 4 of 300 after all memory had been read once. In the run after that it was 25 of 252 nevertheless ([`m29/slow-points.txt`](evidence/m29/slow-points.txt)). Amoeba has no part in it. So before timing anything, read all memory twice: the second pass shows whether it is as fast as it should be.
- **The same happens to a program in a new machine.** When the program grows, the machine's kernel needs 50 to 90 µs for each page that has not been used before. A Node program that made 200 calls a second stood still for 20 to 100 ms at a time in its first five seconds. It did not when 256 MiB of its machine had been used once and given back ([`m36/late.txt`](evidence/m36/late.txt)). So a time measured in a new machine includes this.
- virtax waits up to 5 seconds for a guest service that does not answer its hook. The start of the machine takes longer by that much.
- The guest's kernel, 6.18.66, has neither `CONFIG_MEM_SOFT_DIRTY` nor `CONFIG_USERFAULTFD`. A guest service cannot find out which pages changed since it last looked.
- virtax gives every new machine the lowest address that is free (`free_address` in `cluster/src/apply.rs`), so a new daughter often gets the address of a daughter that has just gone. This note once said the opposite. It mattered: in the new daughter, a copy of a connection to the old one was then a connection from the new daughter to itself, and could not be reset ([`follow-before-fixes.txt`](evidence/m16/follow-before-fixes.txt)). Now the daughter's kernel accepts, until the copies are gone, packets that claim to come from the daughter's own address.
- What `vx machine exec` starts runs in the namespaces of the machine's command: `/proc` shows only that program and its children, not init and the guest services.
- `virtax-install up` refuses to change a cluster's only worker while a machine runs on it, and changes nothing. A new image of the guest service therefore needs every machine stopped.
- **A `virtax-install up` that is interrupted can leave the control node with its old settings** (0.1.24, 30 December 2026). The SSH connection broke after the new `control.toml` had been written and before the service was restarted. The next `up` found the file as it should be, said that the node is `already up to date`, and did not restart it either. The cluster did not know the guest service that it had been given, and `vx machine create` answered `the configuration has no such guest service`. `sudo systemctl restart virtax-control` on the server repaired it ([`m45/first-run.txt`](evidence/m45/first-run.txt)).
- virtax keeps VMM processes ready before a machine is asked for. A `virtax-vmm` without a machine is such a spare, not a leak.
- An image registry on loopback is refused. A private address works: `e2e/image.sh` uses the one that virtax's single node has for itself.
- **With Docker on the server, virtax's machines reach nothing outside** (seen with 0.1.21). Docker sets the policy of iptables' FORWARD to DROP. `virtax-install` warns of it and changes nothing. Two rules let them out again, until Docker or the server restarts: `iptables -I DOCKER-USER -s 10.64.0.0/10 -j ACCEPT` and `iptables -I DOCKER-USER -d 10.64.0.0/10 -m conntrack --ctstate RELATED,ESTABLISHED -j ACCEPT`. Connections from outside through a public port, and Amoeba's own, are not affected. It cost us two runs with Postgres, whose image fetches PgBouncer at its first start.
- **A cluster of two servers** (`virtax-install` 0.1.21): a pool in a file is refused as soon as there are two workers. An ingress node may not share a server with a worker unless the whole cluster is one server. No node may have an address inside 10.64.0.0/10, the block of the machines. And a control node beside a worker needs an address of its own, since both take the same ports. We gave it one on a VXLAN between the servers.
- **A machine that is slow to read loses packets at its tap, and one connection can then be silent for more than a minute.** With 10,000 players on 16 arena machines a player received nothing for 18.8 s ([`two-servers.md`](two-servers.md)). On 27 December we ran it once more on plain virtax 0.1.21, without our daemon or programs, and counted ([`evidence/m24/lost.txt`](evidence/m24/lost.txt)). This time the longest silence was 80.4 s.
  - *Where they go.* All players are in one machine with 8 processors, and the kernel holds 1,000 packets for each of these processors at the machine's tap. The server's own 8 processors were 100% busy, and the machine did not empty these queues in time. The kernel dropped 2.83 million of the 22.4 million packets for it, 12.6%, evenly from the moment most players were there. At the taps of the 16 arena machines it dropped 53 of 16.5 million, in the server's own queues none, and no machine refused a connection because too many were waiting (`ListenOverflows` 0).
  - *Why it lasts so long.* The arenas sent 2.27 million pieces again. TCP waits twice as long before each further try, so an update that is lost eight times in a row takes more than a minute to arrive. One arena machine had tried one piece seven times by second 55 and eight times at second 99, and at second 123 it was still not through. Everything after it on that connection waits too. With one packet in eight lost and 10,000 connections, this happens to a few of them.
  - *What it means.* The server is full. With 6,000 players on the same 16 machines the longest silence was 0.1 s. Counting took processor time as well, so the game ran at 20.8 ticks a second and not at 28.5. We did not count in the run on two servers, with its 86.8 s. Its players were in the same machine on the same server, so the same cause is likely, but not shown.
- **virtax logs how long a Move held the machine still**: `held_us` in the journal of the worker that the machine left, on the line "the move's switch, step by step".

### Memory after a point

After virtax has taken a point of a machine, each page of its memory is slow to touch once more: in the machine itself, and in every machine started from the point. **A page that is read first and written later costs about twice as much as one that is written at once. In the machine itself both take the same number of faults. The one difference KVM counts is a flush: exactly one more for each page.** virtax 0.1.24 does not change that, and its release notes list it under "Known limits": "A page a machine reads first and writes later still costs one unmap of its own" ([2412](https://github.com/boxd-sh/virtax/issues/2412), open). **0.1.26 changes it for the machine itself:** reading costs nothing there any more, and writing a page that was not read before costs that flush too ([the times](#the-upgrade-to-0126)). What follows was measured with 0.1.23 and 0.1.24.

**How fast the disk is makes no difference to how slow the pages are. It does decide how long a program that is copied twice stays slow.** A program that writes to 1 GiB again and again needed 30.4 s for the first pass after a point with a fast disk, and 30.5 with one slowed to 100 MB a second. The point was ready after 0.9 s and after 12.2, and the program was slow from the first moment, not only from then on ([`m35/cause.txt`](evidence/m35/cause.txt)). A second point makes everything slow again. So a program that is copied twice stands still from the first point until it has gone through its memory once more after the second, and all the time that the disk needs in between counts too.

**A copy that runs beside the machine makes it last longer.** The same program with 512 MiB, on the smaller server: 16.0 and 20.2 s after one point (the disk was slow the second time, 8.3 s for the point). With a copy started from that point, which goes on with the same work as a daughter does, 24.1 and 27.4 s, and as long in the copy itself. That is virtax alone, without Amoeba, two runs each ([`m35/cause.txt`](evidence/m35/cause.txt)). `python3 e2e/stand.py 512 copy 2` repeats it, and `python3 e2e/stand.py 1024 disk 0 100` the one with the slow disk.

It matters to a program that goes through gigabytes all the time, as Java's garbage collector does. [Four Minecraft worlds](minecraft.md#worlds-that-are-too-much-for-one-machine) went from about 10 ticks a second to between 1 and 4, for about 15 seconds, by one point alone. Nothing of Amoeba is needed to see it.

**Exact steps**, on a server with no machine running, with virtax 0.1.23 and with 0.1.24:

```sh
. ~/virtax.env
python3 e2e/touch.py 256
```

[`e2e/touch.py`](../e2e/touch.py) uses `vx` and nothing else: `vx disk from-image public.ecr.aws/docker/library/python:3.13-alpine`, `vx machine create`, `vx machine capture`, `vx point wait`, and a second machine started from the point. One program holds three pieces of 256 MiB, 65,536 pages each, and touches one byte of every page: the first piece it only reads, the second it only writes, the third it reads and then writes. Beside each step we read three of KVM's own counters in `/sys/kernel/debug/kvm`: `pf_taken`, `pf_fixed` and `remote_tlb_flush_requests`. The last one matters: `remote_tlb_flush` leaves out flushes that find no processor running.

**What we expected.** Reading should be as fast as before the point, since a comment in the module says that "a read keeps its PTE on the page now frozen" (`protect` in `worker/kernel/zig/freeze.zig`). The first write to a page should take one fault and one copy, whether the page was read before or not.

**What we saw**, three quiet runs with each version on the same server (8 processors, 32 GiB, itself a virtual machine), 27 December 2026 ([0.1.23](evidence/m33/touch-0123.txt), [0.1.24](evidence/m33/touch-0124.txt)). Before any point, and the second time after one, every step takes 0.1 µs a page or less and no faults.

| First touch of each page after a point, median | 0.1.23 | 0.1.24 | Faults a page, 0.1.23 and 0.1.24 | Flushes a page, both |
|---|---|---|---|---|
| **The machine the point was taken of** | | | | |
| only read | 37.3 µs | 42.7 µs | 1 and 1 | 0 |
| written, not read before | 59.3 µs | 61.5 µs | 2 and 2 | 0 |
| **read, and then written** | **122.4 µs** | **131.1 µs** | 2 and 2 | **1** |
| **A copy started from the point** | | | | |
| only read | 40.6 µs | 44.4 µs | 1 and 1 | 0 |
| written, not read before | 55.1 µs | 47.3 µs | **2 and 1** | 0 |
| **read, and then written** | **133.7 µs** | **131.9 µs** | 2 and 2 | **1** |

In most rows the first of the three runs was the slowest, once by 80 %. So a difference of a few µs between the versions means nothing. The counts were the same in every run.

A second server, with 16 processors and nothing missing from them, gave steadier times, and the same counts again. Three runs with each version there, medians: read 37.2 and 37.8 µs in the machine, 39.8 and 39.6 in the copy; read, and then written 120.9 and 121.5 in the machine, 118.3 and 122.0 in the copy; written without reading 53.2 and 53.3 in the machine, and in the copy **52.4 with 0.1.23 and 41.4 with 0.1.24**, a fifth less ([0.1.23](evidence/m33/touch-0123-second.txt), [0.1.24](evidence/m33/touch-0124-second.txt)).

**What programs notice of the difference between the versions: nothing that we could measure.** On that second server four overloaded Minecraft worlds and a game with 4,000 watchers were divided three times or more with each version. The worlds stood nearly still for as long, and the watchers' longest silence after the first division was 3.0 to 3.9 s with 0.1.23 and 2.1 to 3.9 with 0.1.24. We have not looked into why the gain does not show there ([the runs](evidence/m34/)).

**The flush, and where it comes from.** Before virtax copies a page it takes the page below out of every page table (`Copying.before` in `worker/kernel/zig/fault.zig`). The kernel announces that to KVM. KVM drops its own entry for the page, and only if there was one it makes every processor of the machine drop its cached translations (`tdp_mmu_zap_leafs` in `arch/x86/kvm/mmu/tdp_mmu.c`, then `kvm_flush_remote_tlbs`). After a point the entries are gone, so the first write to a page finds none, and no flush is needed. A read puts an entry back. So the same write after a read costs one flush more, page by page.

**What 0.1.24 made better** ([2449](https://github.com/boxd-sh/virtax/pull/2449)). In a copy, a page that is written without being read first now takes one fault instead of two: virtax unmaps the page below only where that machine itself may have it mapped. That is the row with the medians of 55.1 µs and 47.3. It is the only row whose counts changed.

**What is left.**

- *A page that is read first and written later*, as said above, in both machines.
- *The machine the point was taken of gains nothing.* A freeze marks all its pages as perhaps mapped, so each first write still unmaps, and faults twice. 2412 is about machines started from a point. This one pays the same.
- *Reading faults once a page.*

**Why there are faults at all, as far as the sources say** (virtax at v0.1.24, Linux 6.18):

- *A page that is only read faults once.* `virtax_protect` (`worker/kernel/c/inode.c`) write-protects the pages in the worker's own page table, and there the entry stays, as the comment says. But the kernel announces that to KVM too, and KVM has only one reaction to such an announcement: it drops its own entries for the whole range (`kvm_mmu_notifier_invalidate_range_start` calls `kvm_mmu_unmap_gfn_range`). So the guest exits to KVM once for each page, only to be given the same page again. Pages that were not written since the last point are not protected again, and stay fast.
- *A page that is written faults twice.* The unmap before the copy is an announcement for the very page whose fault is being handled. KVM notices that something changed meanwhile (`is_page_fault_stale` in `arch/x86/kvm/mmu/mmu.c`), throws the result away and lets the guest try again. The second fault finds the copy in place. With 0.1.24 this no longer happens in a copy that has not touched the page before. In the machine the point was taken of it does, because a freeze marks all of that machine's pages as mapped (`markAllMappedBelow` in `freeze.zig`).

**What we do not know.** All of this ran in a server that is itself a virtual machine, where a fault costs far more than on a physical server. The virtax team expects far less there, and is measuring it (2412). The counts should be the same. We have changed nothing in virtax and tried no remedy. Three places look worth a question: whether a run of neighbours could be copied up under one unmap, which the virtax team is weighing already in 2412; whether neighbouring pages could be given back to KVM together after a point (`around` in `fault.zig` does it for pages that were put away, and Linux has had `KVM_PRE_FAULT_MEMORY` since 6.11); and whether the machine that was captured could keep a record of which pages KVM may really have mapped since the freeze.

### A clock that goes back

When a machine goes on after a pause, the server writes the time into a page of the machine's memory, and virtax's module in the machine's kernel sets the wall clock to it (`guest/kernel/c/main.c`). The module does that from a work queue. If the machine's processors are busy, the queue runs late, and the module sets a time that has passed. A division pauses the mother twice, for the point ahead and for the capture. In a Postgres machine with two busy processors the clock went back by up to 20 ms ([`clock-steps.txt`](evidence/m16/clock-steps.txt)). The clock TCP and most timers go by is another one, and runs on evenly.

A program notices when it subtracts one time of day from another. PgBouncer 1.26.1 does so, in numbers that cannot be negative. A client whose wait had begun at a time that was now in the future seemed to have waited for a very long time, and PgBouncer closed its connection with `query_wait_timeout`. At least one client was cut off in 6 of our first 84 divisions of a Postgres ([`follow-before-fixes.txt`](evidence/m16/follow-before-fixes.txt); in the last four the callers recorded why). `demo/postgres/half.sh` turns those timeouts off, and `e2e/postgres.py clock` turns the clock back on purpose.

The same can happen without Amoeba, at any point that is taken of a busy machine. We have not told virtax.

### A clock that stands still

While a machine is hibernated by virtax, the clock that its kernel counts by stands still, and nothing puts it forward when the machine is woken: after 70 seconds a mother was 70.5 seconds behind its daughter (0.1.24, `e2e/asked.py hibernated`). TCP goes by that clock, for the minute in a SYN cookie and for the time in every packet. A pause did not do that up to 0.1.24. From 0.1.25 on the clock leaves out every pause too, also the short ones in which a point is taken (virtax's pull request 2463). After a pause of 70 seconds a machine was 70.2 seconds behind (`e2e/asked.py paused`). The short ones add up to little: after 50 divisions the first machine was 0.2 seconds behind an older daughter that had not divided, and 0.2 ahead of it before (`e2e/asked.py often`, [`m40/clocks.txt`](evidence/m40/clocks.txt)).

For a machine by itself it does not matter. In a family that asks newcomers for their group one member answers for all, so their clocks have to be close. What we do about it, and what does not work after more than 55 seconds, is in [`divide.md`](divide.md#groups-that-are-asked-for) and in the [limits](limits.md).

## What virtax's issues and pull requests say

Read on 26 December 2026, all 82 issues and the pull requests that touch points, starts, moves, hooks, the network or the storage server, when 0.1.21 was the newest release. On 27 December 0.1.22 and 0.1.23 were out, and we read their release notes in full and the source of what we use. Everything in the main branch that we were waiting for is released in 0.1.22. So is a fix for every issue here that was open, but not for 2109, which is meant to be so.

| | What it says | Released in | What it means here |
|---|---|---|---|
| 2138, 2139 | Merging layers of memory read pages back from a file while it held the module's one lock. Everything else that needed the module waited, 3.5 s in virtax's own test | 0.1.22 | Only with `put_away` set in the cluster. Ours does not set it, so this is not what made our server stand still |
| 2140 | A point counted as ready only once the local copy of its frozen disk layers was synced to the server's disk | 0.1.22 | Two points for each division, and the gate is shut for the second. It is not why the server stood still, but how that reached us: see below |
| 2137, 2160 | Two waits less, one until a point is ready, one while a machine is built | 0.1.22 | Both are in the pause: [what changed](pause.md) |
| 2078, for 2070 | An answer goes back the way its flow was opened last, by a SYN through the ingress node or directly. Before, a machine that called another through its public port and also directly lost direct calls at random | 0.1.22 | This is decided at the ingress of the first machine's tap, where we hand in what daughters send. Callers from both ways pass the tests |
| 2141 | A command run with `vx machine exec` was ended in a machine made from a point | 0.1.22 | The case it describes, an end within 30 seconds, is repaired. In our daughters all such commands still end as soon as one of them prints something: see [`divide.md`](divide.md#the-daughter-differs-from-the-mother-in-the-following-ways) |
| 2174 | A machine made from a point could reach everything outside, whatever its source could | 0.1.22, by rules 11 | This does not affect a daughter: we give it the mother's rules, and an isolated one no way out at all (`crates/amoebad/src/cluster.rs`, `birth`) |
| 2090 | A secret file stayed in a machine that was no longer given that secret | 0.1.22 | It broke `amoeba isolate`: see "The hole" |
| 2089 | A secret that a point still named could be removed, and a machine made from it then ran without it or with an old file | 0.1.22 | It matters little: our points live for seconds |
| 2352 | A guest service in a machine made from a point was not told that machine's own id | 0.1.22 | `newborn` is configured again before its hook. It keeps nothing of a configuration that a division needs |
| 2110 | A disk could be given away or removed while its worker still held it. Now that is refused (`DiskNotLetGo`) until the worker has let go | 0.1.22, for removing by rules 11 | We remove a daughter's disks right after the daughter has stopped |
| 2198 | A guest service that answered a hook with `done: false` counted as having done it | 0.1.22 | We never relied on it: `amoebad` asks `newborn` for a report, and calls the division off without one |
| 2050 | A network card that was changed right after a start got its earlier address back ten seconds later | 0.1.22 | We never change a card |
| 2175 | With less than 20 GiB free on the server's disk, machines hang at their first write | 0.1.22 warns before an upgrade | In the README's instructions |
| 2088 (2097) | A machine is made from a point only over that point's own disks | 0.1.22 | We give the daughter copies of exactly those |
| 2109 (closed) | A page a machine frees reads afterwards as it was at the last capture | not to be changed | The real secret can come back into free pages of an isolated daughter. In [`isolate.md`](isolate.md) |
| 2412 (open), and 2449 | A write to a page that the machine has read since the point takes the page out of its tables first, and stops all its processors for a moment. That is so for each page of 4 KiB | 0.1.24 in part: a write to a page that only another machine has mapped no longer does it | Both the daughter and the mother pay for it after each division: [memory after a point](#memory-after-a-point). In [a program with thousands of connections](watchers.md#why-watchers-wait-so-long) we think it is most of what the daughter's callers wait for once the gate is open: KVM counted 12,000 to 16,000 pages in the daughter's first second |
| 2413 | A machine made from a point can take twice its memory on the server or more, and the check for room counts it once | 0.1.25, in full by rules 13 | The same holds for a family. Now virtax refuses a member that the server cannot hold, where the kernel would have killed one later. About half as many fit: [what it costs](#the-upgrade-to-0125) |
| 2447 | A machine's own clock went on during a pause, but not while the machine was hibernated | 0.1.25 | Now it stands still in both, and a family notices: [a clock that stands still](#a-clock-that-stands-still) |

**The hole.** virtax writes a machine's secret files each time something it tells the machine has changed: a secret, the machine's name, or because virtax's worker restarted. It would have written the real secret over the fakes of an isolated daughter, and after a rotation the new one. So virtax no longer gives secrets to such a daughter. That is done after the fakes are in place: since 0.1.22 virtax removes the secret files it no longer has for a machine, but leaves a file that another program has written into. Until 0.1.23 we did it before the fakes, and with that release the file was gone ([the test that failed](evidence/m25/isolate-before.txt)). `e2e/isolate.py` changes a secret, restarts the worker, and checks that the fakes are still there.

**When the server stands still.** `e2e/freeze.py` runs beside `make soak`. It times an fsync, a read from the disk, a sleep and a question to virtax's control node, all the time. When one of them takes too long it records dirty pages, pages in writeback, the disk's queue, the processors, and every task that waits uninterruptibly, with the functions of the kernel it waits in. Tasks in virtax's module are marked. It changes nothing in virtax.

It saw two freezes in the first soak of 26 December (`docs/evidence/m10/freezes.txt`), and in both the server's disk had stopped finishing writes. No task waited in virtax's module, and `put_away` is off, so 2138 and 2139 are ruled out for these two. 2140 is not the cause either: the storage server waited for its fsync like every other program. With 2140 a point would no longer wait for that one sync. Our pool file is on the same disk, though, so we do not expect it to help much here. More in [`pause.md`](pause.md#what-is-left).

## The upgrade to 0.1.23

Done on `amoeba` as a user would, with `virtax-install up` and a new version in `cluster.toml`, once straight from 0.1.21 and once by way of 0.1.22, and then on `amoeba-2` ([the logs](evidence/m25/upgrade.txt)). 0.1.23 may follow 0.1.21 directly: it still applies the rules of that release ([virtax's page on it](https://docs.virtax.dev/setup/upgrades)).

- It took 87 and 86 seconds directly, and 98 and 80 in two steps. Every machine has to be stopped or hibernated first: with one worker there is nowhere to move them, and `up` refuses.
- Nothing went wrong. Our daemon kept running and had to be built again only because `isolate` needed a change ("The hole", above). `asked hard` failed in the first run, but that was an older fault of ours and has nothing to do with the release ([`divide.md`](divide.md#groups-that-are-asked-for), what closed connections do).
- `vx` is not upgraded along with the cluster. `install-vx.sh` has to run again.
- The host module is new in 0.1.22 and the same in 0.1.23. So a cluster that came by way of 0.1.22 goes on with the module that says 0.1.22. That is correct, and `deploy/install.sh` checks the worker's release instead.
- An hour after the last node has the new release, the cluster raises its rules from 10 to 12. From then on `virtax-install` cannot bring the old release back.
- The old release could be brought back from a copy of the stopped cluster: its state, its programs and units, and its host module. We tried that before the rules were raised, and `e2e/smoke.sh` passed on it.

## The upgrade to 0.1.24

Done in place on both servers, `amoeba` on 27 December and `amoeba-2` the night after. It took 93 seconds on `amoeba-2`. No machine may run meanwhile. The host module is a new one. Our code needed no change, except that the check in `deploy/install.sh` had to accept the release.

- For what Amoeba does it is neither faster nor slower that we could measure ([Minecraft](minecraft.md#worlds-that-are-too-much-for-one-machine), [watchers](watchers.md#what-was-tried), [memory](#memory-after-a-point)). The 45 tests of `make e2e` and the ones by hand have passed with it, some only in a second run on a quiet server ([every run](numbers.md#every-run-on-the-final-code)). On `amoeba-2` the 53 tests that there are now have passed in one run ([`m36/list.txt`](evidence/m36/list.txt)), and so have the 1,000 divisions, `pause.py 20` and three times `make demo` ([`m36`](evidence/m36)).
- **The way back also works when the rules have been raised.** `virtax-install` would refuse the old release then. Restoring a copy of the stopped cluster (its state, programs, units and host module) does not involve `virtax-install`: it took 23 seconds back to 0.1.23, and 16 to 0.1.24 again ([`m34/way-back.txt`](evidence/m34/way-back.txt)). The same from 0.1.25 with rules 13 took 27 seconds back to 0.1.24 and 12 forth again. On both a division and the newcomers of `asked.py grow` went as they should ([`m40/way-back.txt`](evidence/m40/way-back.txt)).

## The upgrade to 0.1.25

Done in place on `amoeba` on 28 December, in about 90 seconds, with no machine running. The host module is a new one. No version of Amoeba was released for 0.1.25. Two changes matter to a family, and both needed new code. The raw outputs are in [`m40`](evidence/m40), and [every run is listed](numbers.md#next-25), the failed ones too.

**virtax promises less memory.** A worker that cannot put memory away (`put_away` in `cluster.toml`, which we do not set) used to promise its machines twice the memory it has. Now it promises that once. About an hour after the upgrade, when the cluster's rules are 13, it also counts what points have left under its machines. So fewer members fit on a server:

| Memory of a machine, and what its program works on | 0.1.24 | 0.1.25, rules 12 | 0.1.25, rules 13 |
|---|---|---|---|
| 512 MiB, 64 | 32, the most a family may have | 32 | 32 |
| 2 GiB, 512 MiB | 30 | 15 | 13 |
| 4 GiB, 1 GiB | 15 | 7 | 7 |
| 6 GiB, 4 GiB | not measured | 5 | 4 |
| 8 GiB, 2 GiB | 7 | 3 | 3 |

These are members of one family on `amoeba`, 32 GiB, divided until there was no room (`e2e/fits.py`, [`fits.txt`](evidence/m40/fits.txt)). A machine of 1 GiB with the 320 callers ran beside them. Nobody was cut off.

- This is a gain too. Up to 0.1.24 virtax could promise a server's memory to machines that then used it up, and the kernel ended one of them. Now a member that does not fit is refused.
- virtax refuses when the daughter is to start, and by then the gate is shut: callers wait 0.37 seconds for nothing (`e2e/room.py`, [`room.txt`](evidence/m40/room.txt)). So the daemon reckons first, as virtax does, and refuses after 0.1 to 0.4 seconds with the gate open. The longest silence for a caller was then 14 ms.
- virtax counts what is under a machine in places of its pool, 64 MiB each, and a layer with one page takes a whole one. We counted bytes at first, and the fourteenth member of a family of 2 GiB machines was refused behind the gate ([`fits-before.txt`](evidence/m40/fits-before.txt)). The module says how many layers there are and not how large each is, so the daemon counts up to one place too much for each.
- What a machine writes while its memory is written down ends up under it too. A machine of 11 GiB with 8 GiB of random numbers had room before those 71 seconds and none after them, and was refused behind the gate ([`much.txt`](evidence/m40/much.txt)). So the daemon reckons again when the last point ahead of the gate is written.
- To divide a machine, a server needs room for its size twice, and for all the memory it has written to. virtax counts 31.4 GiB on `amoeba`. That leaves 9.4 GiB for what a machine of 11 has written to, and 7.4 for one of 12.
- An owner can have the promise of 0.1.24 back with `overcommit = 2.0` under `[cluster.worker]` in virtax's `cluster.toml`. Then 28 members of 2 GiB fit and 14 of 4, still with what is under them counted, and nobody was cut off ([`fits.txt`](evidence/m40/fits.txt)). But then the server has promised memory that it does not have, as before, and the programs of these members work on a quarter of what they were given. We leave it at virtax's 1.0: a refused division costs nobody a connection, and a member that the kernel kills costs all of its own.

**A clock stands still while a machine is paused.** What that means for a family with `--group-by` is [above](#a-clock-that-stands-still), and what we do about it in [Rooms behind one port](group-by.md#which-member-answers).

**Nothing is faster or slower that we could tell apart from the server.** `touch.py 256` and `pause.py 20`, three times each on the same server while its host was quiet, before the upgrade and after it ([`times.txt`](evidence/m40/times.txt)):

| | 0.1.24, v0.4.0 | 0.1.25, the daemon made for it |
|---|---|---|
| First read of a page after a point | 37 to 44 µs | 36 to 39 µs |
| First write to a page that was not read | 56 to 66 µs | 52 to 60 µs |
| First write to a page that was read | 126 to 148 µs | 120 to 124 µs |
| Page faults for these three | 1, 2 and 2 | the same |
| Gate shut, p50 of 20 divisions | 414, 429 and 585 ms | 352, 382 and 456 ms |
| Silence for a caller that moves, p50 | 429, 444 and 588 ms | 369, 390 and 457 ms |
| Start of the daughter, p50 | 333, 344 and 348 ms | 279, 288 and 290 ms |
| Search of the mother's memory, p50 | 99, 102 and 112 ms | 87, 90 and 94 ms |

The last row is work of ours that virtax has no part in, and it is faster by as much. Before the upgrade the server's host kept 0.15 to 0.28 of 8 processors to itself, and after it 0.01. So we put the difference down to the hour and not to the release.

## The upgrade to 0.1.26

Done in place on `amoeba` on 30 December, in 94 seconds, with no machine running. The host module is a new one. Our code needed no change but the version it asks for. The raw outputs are in [`m46`](evidence/m46), and [every run is listed](numbers.md#next-26).

**As many members fit as before**: 32 of 512 MiB, 13 of 2 GiB, 7 of 4 GiB and 3 of 8 GiB ([`fits.txt`](evidence/m46/fits.txt)). **A machine's clock behaves as before** in every test that looks at it: a member paused for 70 seconds was 70.2 behind and its callers were served, and after a division the daughter's clock was 142 to 184 ms behind the mother's, with 0.1.25 it was 140 to 186 ([`clocks.txt`](evidence/m46/clocks.txt)).

**Reading memory after a point costs nothing any more.** Up to 0.1.25 the first look at each page after a point took a page fault, in the machine that went on. 0.1.26 leaves the pages in the processors' sight. Copies are as before. Three runs each of `touch.py 256` on the same server and day, µs a page, with the faults and the flushes that each page took ([`times.txt`](evidence/m46/times.txt)):

| After a point | 0.1.25 | 0.1.26 |
|---|---|---|
| The machine: first read | 36, 1 fault | **3, none** |
| first write to a page not read before | 50 to 51, 2 faults | **77 to 78, 2 faults and a flush** |
| first write to a page that was read | 114 to 116, 2 and a flush | 119 to 121, the same |
| The copy: first read | 38 to 39, 1 fault | 38 to 40, the same |
| first write to a page not read before | 39, 1 fault | 39 to 42, the same |
| first write to a page that was read | 115 to 118, 2 and a flush | 117 to 121, the same |

So a mother that mostly reads is hardly slowed by a division now, and one that writes to pages without having read them is slowed by half as much again.

Under rules 14, that evening, the same came out: 3 for the first read in the machine, 74 to 75 and 111 to 114 for the two kinds of write, and 37, 38 to 41 and 114 to 115 in the copy.

**A point alone no longer tells how long a program is slow in a division.** A program that reads and then writes every page is through its memory faster after a point, but not in the daughter, where each page still takes a fault to read. [The rule in the manual](divide.md#choosing-the-limit) counted on the old ratio, and [a test failed by it](evaluation.md#what-v050-adds).

**The pause is as before.** One series of three runs with rules 13 had 12 divisions of 60 in which virtax took up to 300 ms longer to write down the state of the snapshot. The series with rules 14 had none. We suspect the disk: [the numbers](evaluation.md#what-v050-adds).

**0.1.27 does not install on our servers.** Its installer asks for the kernel module `nf_conntrack_netlink`, with which the worker removes the connections that a rule no longer allows. The kernel of a boxd machine (6.18.0-boxd6) does not have it, neither built in nor as a module, and the module does not build there from the unchanged source of the kernel, which lacks functions that it needs. The installer said so before it changed anything, and 0.1.25 ran on. So this Amoeba is made for 0.1.26, and we have not tried it on 0.1.27.

## Before an upgrade

Nothing measured with one release is known to hold for the next until all of this has passed on it. We did it for 0.1.23 and for 0.1.24, and for 0.1.25 and 0.1.26 all of it but the soak:

```sh
make decide && make e2e                       # the programs packet by packet, and every way a division can go
python3 e2e/by-hand.py --public --bulk 100    # callers through the ingress node
python3 e2e/by-hand.py --twice --bulk 100
python3 e2e/by-hand.py --restart-worker
python3 e2e/family.py layers
python3 e2e/disk.py slow                      # does virtax's module still say how much a machine has to write?
python3 e2e/twins.py && python3 e2e/twins.py --service
python3 e2e/unreachable.py                    # with a guest service of its own, see there
python3 e2e/pause.py 20                       # and correct docs/pause.md and the README
make soak
make demo
```

Also check again the answer to "Is our program before virtax's at a tap?" at the top: if virtax attaches its program differently, none of the other results hold. It is the same in 0.1.23 and in 0.1.26: we looked at 133 and at 229 taps during the tests, and our program came first each time.
