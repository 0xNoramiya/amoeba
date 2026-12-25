# Notes on virtax

What we found out about virtax 0.1.21 by trying it, each with the command that showed it. The server is `amoeba`, itself a virtual machine: 8 processors, 32 GiB, kernel 6.18.0-boxd6. Times are from there. Raw output is under `docs/evidence/m1/`.

## The questions of milestone 1

**Is our program before virtax's at a tap?** Yes. `bpftool net show dev TAP` during `python3 e2e/by-hand.py`:

```
virtax-x531e7b6(24) tcx/ingress from_guest prog_id 178 link_id 32
virtax-x531e7b6(24) tcx/ingress at_the_machine prog_id 141 link_id 29
virtax-x531e7b6(24) tcx/egress to_guest prog_id 177 link_id 31
```

`at_the_machine` is virtax's. Nothing of its own is at the tap's egress.

**Does a daughter's answer, handed into the door's ingress, pass virtax's program and leave through the ingress node?** Yes. `e2e/by-hand.py --public --bulk 100`: the callers use the server's public address and ports 30000 to 30003, 41 connections move, lost=0 hung=0 wrong=0 (`public-bulk.txt`).

**Do large segments and unfinished checksums survive the redirect?** Yes. In the same run, and in `--twice --bulk 100` over two divisions, 100 MB went each way on a moved connection and the hashes agreed.

**How long is the mother held still by a capture?** At most 31 ms, seen from her callers. `e2e/by-hand.py --capture --talking 4 --quiet 0 --seconds 6`: four connections that ask again as soon as they are answered, two captures in between, longest silence 0.031 s (`capture.txt`). One run, 1 GiB machine that uses little of it.

**Can the mother be captured again at once?** Yes, in the same run: the second capture was asked for as soon as the first point was ready.

**Can the point be removed while the daughter runs?** Yes. Every run does it after the strays are gone.

**After `systemctl restart virtax-worker`, are both programs still attached, in the same order, and the connections alive?** Yes. `e2e/by-hand.py --restart-worker`: virtax puts a new program into its old link (`link_id` stays, `prog_id` changes), ours stay in front, all machines keep running, lost=0 hung=0 wrong=0 (`restart-worker.txt`). What does break is every open `vx machine exec`.

**How long from gate to open?** 391 to 741 ms by hand, over the runs in `docs/evidence/m1/`. Several of them ran side by side, so this is no measurement yet. Alone, one run took 444 ms and one 491 ms. Most of it is waiting for the point to be ready (about 110 ms), the machine's start (about 80 ms) and three `vx machine exec` (about 200 ms).

**Does `create ... wait` return before or after the hook?** After. `python3 e2e/service.py` gives a daughter a birth that takes 1.5 s: `vx machine create` and `vx machine wait running` took 1.77 s together, and the first question to the guest service found her born (`docs/evidence/m3/service.txt`). So `running` includes the birth. virtax gives a guest service 5 s for a hook and carries on without its answer after that, so `amoebad` still has to ask.

## Randomness (milestone 2 and 3)

A warm Node 22 (OpenSSL 3.5.10), unmodified. Two machines from one point, 130 draws from each (`e2e/twins.py`, `docs/evidence/m2/twins.txt` and `m3/twins-service.txt`):

| | same `randomBytes` | same `randomUUID` | same `Math.random` | BoringSSL-like page the same | `/dev/urandom` the same |
|---|---|---|---|---|---|
| as virtax makes them | 130 | 130 | 130 | yes | no |
| `newborn fresh` by hand in one | 0 | 125 | 130 | no | no |
| guest service `amoeba` in both, nothing by hand | 0 | 125 | 130 | no | no |

The 125 UUIDs are what Node had ready in its cache of 128. `Math.random` is seeded once. Neither is covered.

## The steps left out, on real virtax

`e2e/by-hand.py --skip STEP`, 60 talking and 20 silent connections, 40 of them moved:

| Left out | lost | hung | silent ones unanswered | copies left over |
|---|---|---|---|---|
| nothing | 0 | 0 | 0 | 0 |
| the gate | 0 | 30 | 0 | 0 |
| the family address | 0 | 30 | 10 | 41 in the daughter |
| the ARP rule | 0 | 30 | 10 | 41 in the daughter |
| provoking strays | 0 | 0 | 0 | 10 in each |
| (the daughter dies before the gate opens) | 0 | 0 | 0 | 0 |

The same as in the rig.

## Found on the way

- **A machine cannot call a public port of a machine on another network.** The ingress node takes the call and wraps it to the worker, and `from_other_hosts` (`worker/ebpf/src/from_other_hosts.rs`, line 150 at v0.1.21) drops it as `OtherNetwork`: it finds the caller among its own nets and does not ask whether the packet came through the ingress node. From the same network it works. The one-server page of the documentation says a machine reaches a public port "as a caller from outside does". Callers from outside have no net and are not affected. Not reported to virtax yet: that is for the owner to decide.
- **The server cannot call its own public address.** The ingress node takes packets off the card, and these never reach it. So the callers of `--public` run in a machine.
- A disk made by `vx disk copy` has to be waited for before a machine can start from it, else `it is still being made`.
- A machine cannot start from a point before the point is ready, so all that virtax has to write to its pool first is part of the pause.
- **A second point writes only what changed since the first.** A machine with 2 GiB in use: the first point is ready 1,850 ms after the call, the next 67 to 76 ms after, also when the first was removed in between (`e2e/memory.py`, `docs/evidence/m7/memory.txt`).
- **After a capture the first look at each page inside the machine is slow.** Reading 2 GiB once takes 0.7 s before a capture and 22 s right after one. The second time it is as fast as before. This is measured in a machine that runs inside another one; on a server of its own it should be less.
- virtax waits up to 5 seconds for a guest service that does not answer its hook. The start of the machine takes as much longer.
- The guest's kernel, 6.18.66, has neither `CONFIG_MEM_SOFT_DIRTY` nor `CONFIG_USERFAULTFD`. A guest service cannot find out which pages changed since it last looked.
- virtax gives the next address to every new machine and does not reuse one at once.
- What `vx machine exec` starts runs in the namespaces of the machine's command: `/proc` shows only that program and its children, not init and the guest services.
- `virtax-install up` refuses to change a cluster's only worker while a machine runs on it, and changes nothing. A new image of the guest service therefore needs every machine stopped.
- virtax keeps VMM processes ready before anyone asks for a machine. A `virtax-vmm` without a machine is such a spare, not a leak.
- An image registry on loopback is refused. A private address works: `e2e/image.sh` uses the one virtax's single node has for itself.
