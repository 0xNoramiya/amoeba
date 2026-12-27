<!-- SPDX-License-Identifier: Apache-2.0 -->
# Dividing a Postgres

Divide a database as it is and you have two databases. This is a Postgres that is set up for it: the first machine keeps all writes, the daughter becomes a read-only copy that follows her, and half of the readers move there without dialing again. It is not part of the main claim. The program does not have to be changed, but it needs this setup, and Amoeba runs commands in it before and after ([help for programs that want it](divide.md#help-for-programs-that-want-it)).

[`demo/postgres/half.sh`](../demo/postgres/half.sh) is all of it: Postgres 16 with PgBouncer in front. [`e2e/postgres.py`](../e2e/postgres.py) tries it on virtax.

## The setup

- **Ports.** Writers call 6432. It is one PgBouncer with transaction pooling, and a pinned group: it stays with the first machine. Readers call 6433 to 6436. Each is a PgBouncer process and a group of its own, and whoever comes in there is the role `reader` to Postgres, which can only `SELECT`.
- **A second net.** The daughter calls the first machine over it, since she holds the family's address herself.
- **A publication** of all tables, and `wal_level = logical`, from the start.

```sh
vx machine create DISK --net eth0=NETWORK --net eth1=SECOND --service amoeba \
  --config 'amoeba={"before_division": {"command": ["/bin/sh", "/half.sh", "before"], "seconds": 10},
                    "after_division": {"command": ["/bin/sh", "/half.sh", "after"], "seconds": 10},
                    "on_settled": {"command": ["/bin/sh", "/half.sh", "settled"], "seconds": 30},
                    "on_gone": {"command": ["/bin/sh", "/half.sh", "gone"], "seconds": 10}}' \
  --env WRITER_PASSWORD=... --env READER_PASSWORD=... -- sh /half.sh start
sudo amoeba adopt MACHINE --net eth0 --pin 6432 --group 6433 --group 6434 --group 6435 --group 6436
```

## What happens

| | In | |
|---|---|---|
| `before` | the first machine | makes a logical slot for this division. Then `PAUSE` on the writers' PgBouncer: it waits until their transactions have ended, and holds back what they say next |
| the cut | | as in every division. Half of the readers' groups go to the daughter |
| `captured` | the first machine | `RESUME`. Writers go on while the daughter is started. She has their PgBouncer as it was, paused, until she ends it |
| `after` | the first machine | `RESUME` once more, if the command before it did not run or failed. If the division was called off, the slot is dropped |
| `settled` | the daughter | ends her copy of the writers' PgBouncer, refuses writes, finds the cut, drops her copies of the slots, and subscribes from the cut on, with `copy_data = false` and `create_slot = false` |
| `gone` | the first machine | the daughter has retired or died: her slot is dropped, or the log would fill the disk |

**The cut** has to be exact. If the daughter begins too late, rows are missing and nothing says so. If she begins too early, she stops at the first row she already has. Her own `pg_current_wal_lsn()` is no answer: she has written to her log since. But both halves have the same log up to the cut, byte for byte, and another one after it. So each writes a message of its own into its log, the daughter fetches the first machine's bytes since the slot was made, and the first record in which they differ is where she begins.

**The pause** is needed, and `e2e/postgres.py no-pause` shows for what. A transaction that is under way at the cut is in both halves, and with a PgBouncer in each to finish it, both do. The daughter then has rows of her own, and stops with "duplicate key" when the first machine's arrive. That was so in 8 of 12 divisions, with eight writers who never rest ([`no-pause-first.txt`](evidence/m16/no-pause-first.txt), [`no-pause.txt`](evidence/m16/no-pause.txt)).

## Numbers

Postgres in a machine with two processors, 8 writers and 40 readers who ask without a pause. 27 December 2026 on `amoeba-2`, with virtax 0.1.23 ([`m25/postgres-follow.txt`](evidence/m25/postgres-follow.txt), [`m25/postgres-rates.txt`](evidence/m25/postgres-rates.txt)):

| | |
|---|---|
| 24 divisions, two families side by side, and once more | 20 readers moved each time. Nobody lost a connection, both halves had the same rows afterwards, and the daughter refused to write: 48 of 48 |
| gate shut, for the 20 who move | p50 868 and 755 ms in the first two families, worst 1,844. Once more: 757 and 712, worst 1,027 |
| longest wait of a writer, pause included | p50 2.6 and 2.1 s, worst 3.4. Once more: 1.9 and 2.0, worst 2.7 |
| longest wait of a reader | p50 0.9 and 0.8 s, worst 1.9. Once more: 0.8 and 0.7, worst 1.2 |
| reads a second, one half and then two | three runs: 2,339 and 4,282, 2,372 and 4,320, 2,498 and 4,226: 1.7 to 1.8 times |
| how far the daughter is behind, by the first machine's account | p50 3 ms, worst 940, 768 and 1,449 |

Before that it was measured twice with virtax 0.1.21, on two servers. Each line comes with its command and commit in [`m16`](evidence/m16) and [`m22`](evidence/m22).

| | 26 December 2026, `amoeba` | 27 December 2026, `amoeba-2`, code of v0.2.1 |
|---|---|---|
| 24 divisions, two families side by side | [20 readers moved](evidence/m16/follow-1.txt) each time. Nobody lost a connection, both halves had the same rows afterwards, and the daughter refused to write: 24 of 24 | [the same](evidence/m22/postgres-follow.txt), and [once more](evidence/m22/postgres-follow-again.txt): 48 of 48 |
| gate shut, for the 20 who move | p50 994 ms, worst 1,948 | p50 660, worst 906. Once more: 627 and 1,012 |
| longest wait of a writer, pause included | p50 2.4 s, worst 3.4 | p50 2.1 s, worst **8.0**. Once more: 2.0 and 2.6 |
| longest wait of a reader | p50 1.1 s, worst 2.0 | p50 0.7 s, worst **7.6**. Once more: 0.7 and 1.1 |
| reads a second, one half and then two | [2,512 and 4,017](evidence/m16/rates.txt): 1.6 times | [three runs](evidence/m22/postgres-rates.txt): 2,286 and 4,126, 2,484 and 4,363, 2,384 and 4,229: 1.8 times |
| how far the daughter is behind, by the first machine's account | p50 3 ms, worst 600 | p50 3 ms, worst 401, 681 and 447 |
| [no slot is left](evidence/m16/gone.txt) after a daughter was killed, retired or called off | 0.4 to 0.6 s | not measured again |
| the same when Amoeba's daemon was stopped meanwhile | 9 s after it was started again | not measured again |

**The 8 seconds** are one moment, and both families had it in their eleventh division: 8.0 s for a writer in each, 7.6 and 7.0 for a reader. In the other 22 divisions of that run nobody waited longer than 2.3 s. No gate was shut for long then (660 and 618 ms) and no processor time was missing. But for about 9 seconds nothing on the server was written down, not even the system's own journal, and virtax's worker complained that the control node took too long. So the server's disk stood still, as we had [seen before](virtax-notes.md). That is what the journal lets us conclude, since nothing was watching the disk itself. The second run has [`e2e/freeze.py`](../e2e/freeze.py) beside it, which does: one stop of 0.6 s in six minutes ([`m22/freeze.txt`](evidence/m22/freeze.txt)), and nobody waited longer than 2.6 s.

The gate is shut longer than the 0.4 s of the small server in [the pause test](pause.md): this machine is busy with both processors and changes more memory. How much of it is which was not measured. The writers wait longest: they are paused from before the gate shuts, and at the time of these runs that lasted until after it had opened.

**Now they go on as soon as the machine is copied.** Measured with that and without it in turn, on the same quiet server on 27 December 2026 ([`m31/postgres-waits.txt`](evidence/m31/postgres-waits.txt), `e2e/postgres.py follow 6` and `late 6`):

| | Without, 12 divisions | With, 18 divisions |
|---|---|---|
| longest wait of a writer | p50 1.8 s, worst 2.1 | p50 1.4 s, worst 1.8 |
| longest wait of a reader | p50 0.7 s, worst 1.0 | p50 0.7 s, worst 1.1 |
| gate shut | p50 687 ms, worst 986 | p50 600 ms, worst 1,070 |

About 90 of the 460 ms that writers gain are the gate, which happened to be shut for less in those runs. A third run without it ended with its first division: virtax took 4.9 seconds to write her down, so it was called off. Nobody loses a connection by that, but the test stops there.

## Limits

- One half takes all writes. This spreads reading and nothing else.
- The copy is behind, usually by a few milliseconds. A reader who has moved can find a row missing that somebody has just written. No reader ever saw an older state than before, or half a transaction.
- While the daughter follows from the cut, `settled` has to work. If it does not, the division has a remark, and her readers get answers that are ever older until she is retired. She does not follow either after an error, "duplicate key" for instance.
- Changes of the schema and values of sequences do not follow: that is logical replication's limit. Every table that is updated or deleted from needs a primary key. Large objects do not follow.
- Only the first machine can be divided. A daughter refuses. `amoeba watch` divides whoever is busiest, so when that is a daughter it gets nowhere, and leaves the family alone for half a minute each time.
- Nothing may be written only in a daughter. Her disk is deleted when she retires.
- A transaction of a writer that takes longer than the 10 seconds `before` has, and there is no division.
- For writers, prepared statements by name and other things that belong to a session have the limits of PgBouncer's transaction pooling.
- Both halves have the same system identifier. With `archive_mode` on, both would write to the same archive: `half.sh` does not turn it on. Physical standbys were not tried.
- If nobody can say that a daughter is gone, 4 GB of the log are kept for her and then no more (`max_slot_wal_keep_size`).

`pg_createsubscriber`, in Postgres since 17, does something similar: it makes a logical replica out of a physical standby, without copying the tables again. It also takes a place in the log, subscribes without a copy and sets the origin to that place. It needs a physical standby, which must not be running when it begins and is restarted on the way, so nobody stays connected to it. Here the copy is a running one, with readers who stay.
