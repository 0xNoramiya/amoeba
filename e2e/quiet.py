#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Checks whether this server's host gives it all of its processors, and runs a measurement only while that is the case.
  python3 e2e/quiet.py                      prints "quiet" or "busy"
  python3 e2e/quiet.py MISSING COMMAND...   waits for a quiet host, runs the command, and stops it when the host is busy
The rule is the same on every server. It was fixed on 27 December 2026, before the runs to which it applies:
  Before a run, three quarters of the processors are kept busy for 20 seconds. The host is quiet if at most 3% of the
  requested processor time is missing. The kernel counts this time as "steal". There are three attempts.
  A run is stopped as soon as more than MISSING processors were missing over a minute: 0.64 for the pause, 0.96 for the
  demo, for callers from outside, for e2e/asked.py, e2e/postgres.py and e2e/watched.py, 1.2 for the soak.
  A run that is not stopped counts, whatever its result. A stopped run does not count, but is kept and listed as well.
The exit code is that of the command, or 75 if the host is busy."""

import collections, os, signal, subprocess, sys, time

HZ, MANY = os.sysconf('SC_CLK_TCK'), os.cpu_count()


def spent():
    """Processor seconds since boot: those missing, and those requested, which is all time but idle and iowait."""
    it = [int(x) / HZ for x in open('/proc/stat').readline().split()[1:9]]
    return it[7], sum(it) - it[3] - it[4]


def quiet():
    before = spent()
    loops = [subprocess.Popen(['timeout', '20', 'sh', '-c', 'while :; do :; done']) for _ in range(MANY * 3 // 4)]
    for it in loops:
        it.wait()
    missing, asked = (b - a for a, b in zip(before, spent()))
    share = 100 * missing / asked
    print(
        (
            f'# {time.strftime("%H:%M:%S", time.gmtime())} UTC, {len(loops)} of {MANY} processors kept busy for 20 s: '
            f'{share:.1f}% of the time was missing, {"quiet" if share <= 3 else "busy"}'
        ),
        flush=True,
    )
    return share <= 3


if len(sys.argv) < 2:
    sys.exit(0 if quiet() else 75)
limit = float(sys.argv[1])
for again in range(3):
    if again:
        time.sleep(20)
    if quiet():
        break
else:
    sys.exit(75)
it = subprocess.Popen(sys.argv[2:], start_new_session=True)
began, first = time.monotonic(), spent()[0]
seen, worst = collections.deque([first], 13), 0
while it.poll() is None:
    try:
        it.wait(5)
    except subprocess.TimeoutExpired:
        pass
    else:
        break
    seen.append(spent()[0])
    if len(seen) == 13:
        worst = max(worst, (seen[-1] - seen[0]) / 60)
    if worst > limit:
        os.killpg(it.pid, signal.SIGTERM)  # a test then removes its machines before it exits
        try:
            it.wait(90)
        except subprocess.TimeoutExpired:
            os.killpg(it.pid, signal.SIGKILL)
        print(
            (
                f'# stopped at {time.strftime("%H:%M:%S", time.gmtime())} UTC: {worst:.2f} of {MANY} processors were '
                f'missing over a minute, and {limit} may be. This run does not count'
            ),
            flush=True,
        )
        sys.exit(75)
print(
    (
        f'# exit {it.returncode}. Of {MANY} processors {(spent()[0] - first) / (time.monotonic() - began):.2f} were '
        f'missing on average, {worst:.2f} over the worst minute. {limit} may be'
    ),
    flush=True,
)
sys.exit(it.returncode)
