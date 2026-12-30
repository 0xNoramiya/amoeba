#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Whether this server's host leaves it its processors, and a measurement that lasts only while it does.
  python3 e2e/quiet.py                      says "quiet" or "busy"
  python3 e2e/quiet.py MISSING COMMAND...   waits for a quiet host, runs the command, and stops it when the host turns busy
The rule is the same on every server. It was written down on 27 December 2026, before the runs it is for:
  Before a run, three quarters of the processors are kept busy for 20 seconds. The host is quiet if at most 3% of the time
  that was asked for is missing. The kernel counts that as "steal". There are three tries.
  A run is stopped as soon as more than MISSING processors were missing over a minute: 0.64 for the pause, 0.96 for the
  demo, for callers from outside, for e2e/asked.py, e2e/postgres.py and e2e/watched.py, 1.2 for the soak.
  A run that is not stopped counts, whatever it says. One that is stopped does not count, and is kept and listed all the same.
It exits as the command does, or with 75 when the host is busy."""

import collections, os, signal, subprocess, sys, time

HZ, MANY = os.sysconf('SC_CLK_TCK'), os.cpu_count()


def spent():
    """Seconds of all processors since the start: missing, and asked for, which is all but idle and waiting for a disk."""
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
        os.killpg(it.pid, signal.SIGTERM)  # a test removes its machines then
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
