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

**Does `create ... wait` return before or after the hook?** Open until milestone 3, which has a guest service to try it with.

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
- virtax gives the next address to every new machine and does not reuse one at once.
- What `vx machine exec` starts runs in the namespaces of the machine's command: `/proc` shows only that program and its children, not init and the guest services.
