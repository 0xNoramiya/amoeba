#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Measures how long a program stalls when virtax takes a point of its machine. Amoeba is not involved. The program
(rig/ticks.c) writes to every page of MIB MiB of memory every 250 ms, and prints how long each pass took. After a point
one pass takes long.
  . ~/virtax-one/env; bash rig/images.sh; python3 e2e/stand.py MIB WHAT
  disk SLOW...  one point for each SLOW, with the server's disk limited to SLOW MB a second, or not limited if SLOW is 0
  copy ROUNDS   one point and two points in a row, each without and with a copy that is started from the last point and
                goes on with the same work, as in a division
"""

import statistics
from lab import *

MIB, what, rest = int(sys.argv[1]), sys.argv[2], [int(a) for a in sys.argv[3:]]
LOG = '/tmp/ticks'


class One(Lab):
    """A machine that runs this program, without any callers."""

    def __init__(self):
        self.name, self.label, self.bad = 'stand', ['--label', 'amoeba.family=stand'], 0
        self.clean()
        self.network = self.made('network', 'create')
        disk = self.made('disk', 'from-image', BUSYBOX)
        vx('disk', 'wait', disk)
        self.mother = self.made(
            'machine',
            'create',
            disk,
            '--name',
            'ticks',
            '--cpus',
            '2',
            '--memory',
            f'{MIB + 512}MiB',
            '--net',
            f'eth0={self.network}',
            '--',
            'sleep',
            '86400',
        )
        vx('machine', 'wait', self.mother, 'running')
        write(self.mother, 'rig/ticks')
        inside(self.mother, 'sh', '-c', f'setsid /ticks {MIB} > {LOG} 2>&1 < /dev/null &')
        while len(self.turns(self.mother)) < 12:
            time.sleep(0.5)

    def turns(self, m):
        """The start and the duration of each of the last passes, in seconds."""
        rows = [l.split() for l in inside(m, 'tail', '-n', '400', LOG, check=False).splitlines()]
        return [(float(r[0]), float(r[2]) / 1000) for r in rows if len(r) == 4 and r[0][:1].isdigit()]

    def slow(self, m, since):
        """The passes since then that took over a second, once they are complete. A pass still running has printed
        nothing."""
        t = time.monotonic()
        while time.monotonic() - t < 180:
            it = self.turns(m)
            late = [round(took, 1) for at, took in it if at + took > since and took > 1]
            if late and it[-1][0] > since + 1 and it[-1][1] < 0.5:
                return late
            time.sleep(0.5)
        sys.exit(f'{m} is not through: {self.turns(m)[-3:]}')

    def points(self, many):
        since, them = time.time(), []
        for _ in range(many):
            them.append(self.made('machine', 'capture', self.mother))
            vx('point', 'wait', them[-1], timeout=600)
        return since, them, time.time() - since

    def copy(self, point):
        disk = self.made('disk', 'copy', json.loads(vx('point', 'get', point, '--json'))['disks'][0]['disk'])
        vx('disk', 'wait', disk)
        m = self.made('machine', 'create', disk, '--point', point, '--net', f'eth0={self.network}')
        vx('machine', 'wait', m, 'running')
        return m


with One() as lab:
    say(f'before any point: {1000 * statistics.median(took for _, took in lab.turns(lab.mother)):.0f} ms for {MIB} MiB')
    if what == 'disk':
        for much in rest:
            with slow_disk(much):
                since, _, ready = lab.points(1)
                say(
                    f'{f"{much} MB a second at most" if much else ("the disk as it is")}, one point: written after {
                        ready:.1f} s, and the program stood still for {lab.slow(lab.mother, since)} s'
                )
            time.sleep(2)
    if what == 'copy':
        found = {}
        for nth in range(rest[0]):
            ways = [(1, False), (2, False), (1, True), (2, True)]
            for many, copied in ways if nth % 2 == 0 else ways[::-1]:
                since, them, ready = lab.points(many)
                m = lab.copy(them[-1]) if copied else None
                runs = time.time() - since
                hers = lab.slow(m, since) if m else []
                mothers = lab.slow(lab.mother, since)
                found.setdefault((many, copied), []).append((sum(mothers), sum(hers)))
                say(
                    f'points: {many}, written after {ready:.1f} s. '
                    + (f'A copy runs after {runs:.1f} s. ' if m else '')
                    + f'The program stood still for {mothers} s'
                    + (f', and in the copy for {hers}' if m else '')
                )
                if m:
                    vx('machine', 'stop', '--wait', m)
                    vx('machine', 'remove', m)
                time.sleep(2)
        for (many, copied), them in sorted(found.items()):
            say(
                (
                    f'points: {many}, {"with a copy" if copied else "no copy"}: '
                    f'{statistics.median(a for a, _ in them):.1f} s in the middle'
                )
                + (f', and {statistics.median(b for _, b in them):.1f} in the copy' if copied else '')
            )
