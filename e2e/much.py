#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Divides a machine that holds gigabytes in several processes, each of which draws random numbers out of memory of its own
that a fork would wipe (rig/much.c). The daughter has to be ready in time, and what the halves draw has to differ from the moment
on when her kernel has a new seed.
  . ~/virtax-one/env; bash deploy/install.sh; python3 e2e/much.py [PROCESSES [MIB]]     (4, 2048)"""

import sys
from lab import *

MANY, MIB = (int(it) for it in (sys.argv[1:] + ['4', '2048'][len(sys.argv) - 1 :]))
# glibc 2.43. The C library of the server that builds the program does not matter.
UBUNTU = 'public.ecr.aws/docker/library/ubuntu:26.04'


class Much(Lab):
    def __init__(self):
        self.name, self.label, self.bad = 'much', ['--label', 'amoeba.family=much'], 0
        self.clean()
        sh('gcc', '-O2', '-o', 'rig/much', 'rig/much.c', '-lpthread')
        self.network = self.made('network', 'create')
        disk = self.made('disk', 'from-image', UBUNTU)
        vx('disk', 'wait', disk)
        self.mother = self.made(
            'machine',
            'create',
            disk,
            '--name',
            'mother',
            '--cpus',
            '2',
            '--memory',
            f'{MANY * MIB * 5 // 4 + 1024}MiB',
            '--net',
            f'eth0={self.network}',
            '--service',
            'amoeba',
            '--',
            'sh',
            '-c',
            f'while [ ! -e /go ]; do sleep 0.1; done; exec /much {MANY} {MIB}',
        )
        vx('machine', 'wait', self.mother, 'running')
        write(self.mother, 'rig/much')
        inside(self.mother, 'touch', '/go')
        while not all(self.drawn(self.mother, nth, check=False) for nth in range(MANY)):
            time.sleep(0.5)
        say(f'{self.mother} holds {MANY} times {MIB} MiB')

    def drawn(self, m, nth, **k):
        return {
            int(at): (int(ms), number)
            for at, ms, number in map(
                str.split, inside(m, 'bash', '-c', f'cat < /dev/tcp/127.0.0.1/{7001 + nth}', **k).splitlines()
            )
        }


with Much() as lab:
    marked = inside(
        lab.mother,
        'bash',
        '-c',
        'for p in /proc/[0-9]*; do [ "$(cat $p/comm)" != much ] || grep -c " wf.* dp\\| dp.* wf" $p/smaps; done',
    ).split()
    lab.is_(
        'each of them draws out of memory that a fork would wipe',
        len(marked) == MANY and all(int(it) for it in marked),
        marked,
    )
    # Eight gigabytes to write down, and nobody in her who minds: two minutes, as it was before the daemon looked at the
    # disk.
    say(amoeba('adopt', lab.mother, '--port', '7000', '--group', '7101-7102', '--written-within', '120'))
    d = amoeba('divide', lab.mother)
    time.sleep(2)
    say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}')
    lab.is_('she is ready in time, and all of it is fresh', not d['remarks'], d['remarks'])
    for nth in range(MANY):
        mothers, hers = lab.drawn(lab.mother, nth), lab.drawn(d['daughter'], nth)
        both = sorted(mothers.keys() & hers.keys())
        # What both drew at the same millisecond is of before the copy. From the first round on that is not the same in
        # both, each has drawn by herself.
        cut = next(it for it in both if mothers[it] != hers[it])
        since = [it for it in both if it >= cut]
        same = [it - cut for it in since if mothers[it][1] == hers[it][1]]
        lab.is_(
            f'process {nth + 1}: before the copy they are one, and at most the first numbers since are the same',
            cut > both[0] and len(since) > 1000 and same == list(range(len(same))) and len(same) < 200,
            (
                f'{len(same)} of {len(since)}, after {len(both) - len(since)} from before it, in '
                f'{hers[min(cut + len(same), both[-1])][0] - hers[cut][0]} ms'
            ),
        )
    code = lab.end()
sys.exit(code)
