<!-- SPDX-License-Identifier: Apache-2.0 -->
# Death at every step

What is left when somebody dies in the middle of a division? `e2e/deaths.py` kills the daemon, the command that ordered the division, the daughter, or the daughter and the daemon together, at every step, while callers check every answer. Each connection has to end up with exactly one half, or its caller has to be told that it is lost.

## How it is tested

A process that dies leaves behind what it had done by then to the kernel, to virtax and to its files. Between two such acts it does not matter when it dies. So `rig/nth.c` counts the daemon's system calls that can change something outside of it, holds the daemon as it is about to make the N-th one, and the test kills somebody there. A division has about 290 such calls, and the full run goes through every N.

Each round divides a machine with 60 callers of its own: 40 that send something all the time, each on its own connection, and 20 that are quiet until the end of the round. In each answer a caller checks the number and a hash of all that it sent before. After the death the test looks until all of this holds, for 20 seconds at most:

- every open connection is in the half that owns it according to `OWNERS`, and in no other,
- no connection waits behind a gate, and no entry names a member that does not exist,
- no machine, point, disk or network is left over.

Then every caller asks once more, and the test compares who was cut off with who may have been: nobody when the daemon or the command dies, and otherwise only callers that had moved to the daughter or were just moving. A caller that was cut off has to be told, by a reset, and the daemon and the answer have to say that the daughter died.

## What happened

On 30 December 2026, on `amoeba` with virtax 0.1.26 and the repaired daemon. The first five rows are one full run of two and a half hours, 737 deaths. **No caller was cut off that had not moved to the daughter or was just moving, none hung, and none got a wrong answer.** Every caller that was cut off was told.

| Who dies | Deaths | What became of the callers | All in order again after |
|---|---|---|---|
| The daemon | 293, at each of the calls 1 to 293 | nobody was cut off. In 88 rounds the next daemon called the division off, in 205 there are two halves | 1.2 s, at worst 1.8 |
| The command | 73, at every fourth call | nobody was cut off. The daemon finishes the division without it | 0.8 s, at worst 1.5 |
| The daughter | 220, at each call from 75 on, which is when it has just started | in the 13 rounds before the gate begins to open nobody was cut off, and the division was called off. After that it is the 30 that had moved or were just moving, in every round | 0.7 s, at worst 5.6 |
| The daughter and the daemon | 70, at every third call from 85 on | 1,903 were cut off, all of whom had moved. The others stayed with the mother | 1.4 s, at worst 5.5 |
| The same, and the daemon comes back only when virtax has removed the daughter | 81, at every third call from 86 on, and at every 24th from 85 | 2,174 were cut off, all of whom had moved | 0.8 s, at worst 1.3 |

The last column has the median and the worst of all deaths in the row, counted from the end of the command. More than 2.5 s, namely 5.2 to 5.6, it took only when the daughter died within the last ten calls of a division.

**Seven of these rounds are marked as failed, by a fault of the test.** The daughter died when the division was over and only the answer was still to be sent. The answer said "divided", which was true when it was written, but the test wanted to read there that the daughter had died. The callers were told, and the log had it. Now the test asks that only while the division is still going on. With that change the last steps were done again, ten deaths of the daughter and eight of both, and all passed ([`daughter.txt`](evidence/m48/daughter.txt), [`both.txt`](evidence/m48/both.txt)).

Raw outputs: [`daemon.txt`](evidence/m48/daemon.txt), [`command.txt`](evidence/m48/command.txt), [`daughter.txt`](evidence/m48/daughter.txt), [`both.txt`](evidence/m48/both.txt), [`late.txt`](evidence/m48/late.txt).

## What it found

All of these were in v0.4.1 too. None of them concerns a division in which nobody dies.

- **A daughter that was dead got the callers behind the gate.** If it died in the few milliseconds between its first report and the opening of the gate, the daemon opened the gate to it all the same. Nothing had passed on those connections, so the mother could have gone on with all of them. In one round all 30 callers that were to move were cut off for nothing ([`before-open.txt`](evidence/m48/before-open.txt), call 87). Now the daemon looks whether a process holds the daughter's tap, and if none does, it calls the division off.
- **The answer said "divided"** and not that the daughter was dead already. Only the log said so.
- **When the daemon died with the daughter and came back late, callers hung.** systemd starts the daemon again after a tenth of a second. Then the daughter's tap is still there, and everything is put right. But if the daemon came back only after virtax had taken that tap away, it forgot at once who had owned the connections that had moved. So they belonged to the mother again, which had copies of them from the moment of the capture. The callers were further than these copies, so neither side could go on and neither was told: 6 of 60 callers hung in the first of 12 rounds and 20 in each of the others ([`late-before.txt`](evidence/m48/late-before.txt)). Now the daemon resets those copies first.
- **The dead daughter's machine and disk stayed** until the family divided again. Now they are removed at once.
- **In a family adopted with `--stateful` they did not stay long enough.** The next division, or a restart of the daemon, deleted a disk that could hold the only copy of what a room had written ([`e2e/state.py`](../e2e/state.py)). Now nothing but an order of the owner removes it ([more](divide.md#a-family-that-keeps-something)).

One more fault came out beside these. **If the daemon died more than five times within ten seconds, it stayed dead.** systemd stops there unless it is told not to, and our service file told it in the wrong section, where systemd ignores the line. Until somebody starts the daemon by hand, nothing divides then, and callers behind a gate go on waiting. `e2e/broken.py often` kills it eight times in a row: before the repair the daemon came back five times, and now each time ([`often.txt`](evidence/m48/often.txt)).

## What it does not show

- The first machine and virtax's worker do not die here. If the first machine dies, the family ends. `e2e/divide.py stalled` and `e2e/by-hand.py --restart-worker` stop and restart virtax.
- The daughter dies because its process is killed. One that runs on and whose guest service does not answer is another case: `e2e/helped.py silent` and `e2e/asked.py silent`.
- The number of callers is small, so that a round is short. What a division does with many is in the [evaluation](evaluation.md).

## Run it

```sh
. ~/virtax.env; bash rig/images.sh; bash deploy/install.sh
python3 e2e/deaths.py daemon 3 60        # five deaths, in about a minute
python3 e2e/deaths.py daemon             # all of them, about an hour
python3 e2e/deaths.py daughter 74
python3 e2e/deaths.py both 85
python3 e2e/deaths.py late 85            # the daemon comes back only when virtax has removed the daughter
python3 e2e/deaths.py command
```
