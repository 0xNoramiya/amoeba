<!-- SPDX-License-Identifier: Apache-2.0 -->
# Example: a Postgres whose second half is a read-only copy

Divide a database as it is and you have two databases. This is a Postgres that is set up for a division: the first machine keeps all writes, the daughter becomes a read-only copy that follows it, and half of the readers move there without dialing again. In 48 divisions no connection was lost and both halves had the same rows afterwards. The two halves together answered 1.7 to 1.8 times as many reads a second as one machine.

This is not part of the main claim. The program does not have to be changed, but it needs this setup, and Amoeba runs commands in it before and after a division ([help for programs that want it](divide.md#help-for-programs-that-want-it)).

## Setup

| | |
|---|---|
| Program | Postgres 16 with PgBouncer in front. [`demo/postgres/half.sh`](../demo/postgres/half.sh) is all of the setup |
| Machine | 2 processors |
| Callers | 8 writers and 40 readers who ask without a pause |
| Servers | `amoeba-2` with 16 processors, and in the oldest series `amoeba` with 8 |
| virtax | 0.1.23, and 0.1.21 in the older series |
| Test | [`e2e/postgres.py`](../e2e/postgres.py) |

- **Ports.** Writers call 6432. It is one PgBouncer with transaction pooling, and a pinned group: it stays with the first machine. Readers call 6433 to 6436. Each of these ports is a PgBouncer process and a group of its own, and whoever connects there is the role `reader` to Postgres, which can only `SELECT`.
- **A second net.** The daughter calls the first machine over it, since the daughter holds the family's address itself.
- **A publication** of all tables, and `wal_level = logical`, from the start.

```sh
vx machine create DISK --net eth0=NETWORK --net eth1=SECOND --service amoeba \
  --config 'amoeba={"before_division": {"command": ["/bin/sh", "/half.sh", "before"], "seconds": 10},
                    "after_capture": {"command": ["/bin/sh", "/half.sh", "captured"], "seconds": 10},
                    "after_division": {"command": ["/bin/sh", "/half.sh", "after"], "seconds": 10},
                    "on_settled": {"command": ["/bin/sh", "/half.sh", "settled"], "seconds": 30},
                    "on_gone": {"command": ["/bin/sh", "/half.sh", "gone"], "seconds": 10}}' \
  --env WRITER_PASSWORD=... --env READER_PASSWORD=... -- sh /half.sh start
sudo amoeba adopt MACHINE --net eth0 --pin 6432 --group 6433 --group 6434 --group 6435 --group 6436
```

## How it works

| Command of `half.sh` | Runs in | What it does |
|---|---|---|
| `before` | the first machine | makes a logical replication slot for this division. Then `PAUSE` on the writers' PgBouncer: it waits until their transactions have ended, and holds back what they send next |
| (the cut) | | the capture, as in every division. Half of the readers' groups go to the daughter |
| `captured` | the first machine | `RESUME`. Writers go on while the daughter is started. The daughter has their PgBouncer as it was, paused, until `settled` ends it |
| `after` | the first machine | `RESUME` once more, if the command before it did not run or failed. If the division was called off, the slot is dropped |
| `settled` | the daughter | ends its copy of the writers' PgBouncer, refuses writes, finds the cut, drops its copies of the slots, and subscribes from the cut on, with `copy_data = false` and `create_slot = false` |
| `gone` | the first machine | the daughter has retired or died: its slot is dropped, or the log would fill the disk |

**The cut has to be exact.** If the daughter begins too late, rows are missing and nothing reports it. If it begins too early, it stops at the first row it already has. The daughter's own `pg_current_wal_lsn()` is no answer, because the daughter has written to its log since. But both halves have the same log up to the cut, byte for byte, and a different one after it. So each half writes a message of its own into its log, the daughter fetches the first machine's bytes since the slot was made, and the first record in which the two logs differ is where the daughter begins.

**The pause is needed**, and `e2e/postgres.py no-pause` shows for what. A transaction that is under way at the cut is in both halves, and with a PgBouncer in each to finish it, both do. The daughter then has rows of its own, and stops with "duplicate key" when the first machine's rows arrive. That was so in 8 of 12 divisions, with eight writers who never rest ([`no-pause-first.txt`](evidence/m16/no-pause-first.txt), [`no-pause.txt`](evidence/m16/no-pause.txt)).

<a id="numbers"></a>
## Results

A *wait* is the longest time in which one writer or one reader waited for an answer.

### With virtax 0.1.23

`amoeba-2`, 27 December 2026. 24 divisions, 12 in each of two families side by side, and the same once more. In all 48 of 48 no connection was lost, 20 readers moved, both halves had the same rows afterwards, and the daughter refused to write ([`m25/postgres-follow.txt`](evidence/m25/postgres-follow.txt)). Where there are two medians, they are those of the two families:

| | 24 divisions | 24 more |
|---|---|---|
| Gate shut, for the 20 who move | p50 868 and 755 ms, worst 1,844 | p50 757 and 712 ms, worst 1,027 |
| Longest wait of a writer, pause included | p50 2.6 and 2.1 s, worst 3.4 | p50 1.9 and 2.0 s, worst 2.7 |
| Longest wait of a reader | p50 0.9 and 0.8 s, worst 1.9 | p50 0.8 and 0.7 s, worst 1.2 |

Reads a second, and how far the daughter is behind by the first machine's account, in three runs of one division each on the same server and day ([`m25/postgres-rates.txt`](evidence/m25/postgres-rates.txt)):

| | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Reads a second, one machine | 2,339 | 2,372 | 2,498 |
| Reads a second, two halves | 4,282 | 4,320 | 4,226 |
| The daughter is behind, worst | 940 ms | 768 ms | 1,449 ms |

That is 1.7 to 1.8 times as many reads. The daughter was 3 ms behind at p50.

### Writers go on as soon as the machine is copied

In the runs above and below, the writers wait longest: they are paused from before the gate shuts, and at the time of these runs that lasted until after it had opened. Now they go on as soon as the machine is copied (`after_capture`). Measured with that and without it in turn, on `amoeba-2` while it was quiet, virtax 0.1.23, 27 December 2026 ([`m31/postgres-waits.txt`](evidence/m31/postgres-waits.txt), `e2e/postgres.py follow 6` and `late 6`):

| | Without, 12 divisions | With, 18 divisions |
|---|---|---|
| Longest wait of a writer | p50 1.8 s, worst 2.1 | p50 1.4 s, worst 1.8 |
| Longest wait of a reader | p50 0.7 s, worst 1.0 | p50 0.7 s, worst 1.1 |
| Gate shut | p50 687 ms, worst 986 | p50 600 ms, worst 1,070 |

About 90 of the 460 ms that writers gain are the gate, which happened to be shut for less in those runs. A third run without it ended with its first division: virtax took 4.9 seconds to write the machine down, so the division was called off. No connection is lost by that, but the test stops there.

### With virtax 0.1.21

Measured before, on both servers. Each file names its command and commit ([`m16`](evidence/m16), [`m22`](evidence/m22)).

`amoeba-2`, 27 December 2026, the code of v0.2.1. 24 divisions in two families side by side ([output](evidence/m22/postgres-follow.txt)), and 24 more ([output](evidence/m22/postgres-follow-again.txt)). 48 of 48 went well as above:

| | 24 divisions | 24 more |
|---|---|---|
| Gate shut, for the 20 who move | p50 660 ms, worst 906 | p50 627 ms, worst 1,012 |
| Longest wait of a writer, pause included | p50 2.1 s, worst **8.0** | p50 2.0 s, worst 2.6 |
| Longest wait of a reader | p50 0.7 s, worst **7.6** | p50 0.7 s, worst 1.1 |

| [Three runs](evidence/m22/postgres-rates.txt) on `amoeba-2` | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Reads a second, one machine | 2,286 | 2,484 | 2,384 |
| Reads a second, two halves: 1.8 times | 4,126 | 4,363 | 4,229 |
| The daughter is behind, p50 3 ms, worst | 401 ms | 681 ms | 447 ms |

`amoeba`, 26 December 2026:

| | |
|---|---|
| [24 divisions](evidence/m16/follow-1.txt), two families side by side | 20 readers moved each time. No connection was lost, both halves had the same rows afterwards, and the daughter refused to write: 24 of 24 |
| Gate shut, for the 20 who move | p50 994 ms, worst 1,948 |
| Longest wait of a writer, pause included | p50 2.4 s, worst 3.4 |
| Longest wait of a reader | p50 1.1 s, worst 2.0 |
| [Reads a second](evidence/m16/rates.txt), one machine and then two halves, one run | 2,512 and 4,017: 1.6 times |
| The daughter is behind, by the first machine's account | p50 3 ms, worst 600 |
| [No slot is left](evidence/m16/gone.txt) after a daughter was killed, retired or called off | after 0.4 to 0.6 s |
| The same when Amoeba's daemon was stopped meanwhile | 9 s after it was started again |

The last two rows were not measured again on `amoeba-2`.

**The 8 seconds** are one moment, and both families had it in their eleventh division: 8.0 s for a writer in each, 7.6 and 7.0 for a reader. In the other 22 divisions of that run the longest wait was 2.3 s. No gate was shut for long then (660 and 618 ms) and no processor time was missing. But for about 9 seconds nothing on the server was written down, not even the system's own journal, and virtax's worker complained that the control node took too long. So the server's disk stood still, as we had [seen before](virtax-notes.md). That is what the journal lets us conclude, since nothing was watching the disk itself. The second run has [`e2e/freeze.py`](../e2e/freeze.py) beside it, which does watch it: one stop of 0.6 s in six minutes ([`m22/freeze.txt`](evidence/m22/freeze.txt)), and the longest wait was 2.6 s.

The gate is shut longer than the 0.4 s of the small test server in [the pause test](pause.md): this machine is busy with both processors and changes more memory. How much of it is due to which was not measured.

## Limits

- One half takes all writes. This spreads reading and nothing else.
- The copy is behind, usually by a few milliseconds. A reader who has moved can find a row missing that somebody has just written. No reader ever saw an older state than before, or half a transaction.
- While the daughter follows from the cut, `settled` has to work. If it does not, the division has a remark, and the daughter's readers get answers that are ever older until the daughter is retired. The daughter also stops following after an error, "duplicate key" for instance.
- Changes of the schema and values of sequences do not follow: that is a limit of logical replication. Every table that is updated or deleted from needs a primary key. Large objects do not follow.
- Only the first machine can be divided. A daughter refuses. `amoeba watch` divides the busiest member, so when that is a daughter it gets nowhere. It then leaves the family alone for half a minute, and for longer after each further failure.
- Nothing may be written only in a daughter. Its disk is deleted when it retires.
- If a transaction of a writer takes longer than the 10 seconds `before` has, there is no division.
- For writers, prepared statements by name and other things that belong to a session have the limits of PgBouncer's transaction pooling.
- Both halves have the same system identifier. With `archive_mode` on, both would write to the same archive: `half.sh` does not turn it on. Physical standbys were not tried.
- If it cannot be found out that a daughter is gone, 4 GB of the log are kept for it and then no more (`max_slot_wal_keep_size`).

`pg_createsubscriber`, in Postgres since 17, does something similar: it makes a logical replica out of a physical standby, without copying the tables again. It also takes a place in the log, subscribes without a copy and sets the origin to that place. It needs a physical standby, which must not be running when it begins and is restarted on the way, so no connection to it stays open. Here the copy is a running one, with readers who stay.

## Run it

```sh
. ~/virtax-one/env; bash deploy/install.sh
python3 e2e/postgres.py follow 12    # divisions with writers and readers, and then the same rows in both halves
python3 e2e/postgres.py rates        # reads a second before and after, and how far the daughter is behind
python3 e2e/postgres.py late 6       # as follow, but writers wait until the division is over
python3 e2e/postgres.py no-pause 6   # without the pause of the writers
python3 e2e/postgres.py gone         # no slot is left for a daughter that is gone
```

## Raw output

| Files | What they are |
|---|---|
| [`m25/postgres-follow.txt`](evidence/m25/postgres-follow.txt), [`m25/postgres-rates.txt`](evidence/m25/postgres-rates.txt) | `amoeba-2`, virtax 0.1.23 |
| [`m31/postgres-waits.txt`](evidence/m31/postgres-waits.txt) | the writers' wait with `after_capture` and without it |
| [`m22/postgres-follow.txt`](evidence/m22/postgres-follow.txt), [`m22/postgres-follow-again.txt`](evidence/m22/postgres-follow-again.txt), [`m22/postgres-rates.txt`](evidence/m22/postgres-rates.txt), [`m22/freeze.txt`](evidence/m22/freeze.txt) | `amoeba-2`, virtax 0.1.21, v0.2.1 |
| [`m16/follow-1.txt`](evidence/m16/follow-1.txt), [`m16/rates.txt`](evidence/m16/rates.txt), [`m16/gone.txt`](evidence/m16/gone.txt) | `amoeba`, virtax 0.1.21 |
| [`m16/no-pause-first.txt`](evidence/m16/no-pause-first.txt), [`m16/no-pause.txt`](evidence/m16/no-pause.txt) | what happens without the pause |
