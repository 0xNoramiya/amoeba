#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests which random numbers an unmodified Java draws in the two halves of a divided machine.
  . ~/virtax-one/env; bash deploy/install.sh; python3 e2e/java.py
A program (e2e/Draws.java) draws from each of Java's generators every millisecond. The machine is divided, and the
rounds that both halves have drawn since are compared."""

import sys
from lab import *

JAVA = 'public.ecr.aws/docker/library/eclipse-temurin:25-jdk'
NAMES = (
    'SecureRandom',
    'UUID.randomUUID',
    'SecureRandom "SHA1PRNG"',
    'SecureRandom "DRBG"',
    'new Random()',
    'ThreadLocalRandom',
    'Math.random',
    'RandomGenerator.getDefault()',
)


class Draws(Lab):
    def __init__(self):
        self.name, self.label, self.bad = 'java', ['--label', 'amoeba.family=java'], 0
        self.clean()
        self.network = self.made('network', 'create')
        disk = self.made('disk', 'from-image', JAVA)
        vx('disk', 'wait', disk)
        self.mother = self.made(
            'machine',
            'create',
            disk,
            '--name',
            'mother',
            '--net',
            f'eth0={self.network}',
            '--service',
            'amoeba',
            '--',
            'sh',
            '-c',
            'while [ ! -e /go ]; do sleep 0.1; done; exec java /Draws.java > /said 2>&1',
        )
        vx('machine', 'wait', self.mother, 'running')
        write(self.mother, 'e2e/Draws.java')
        inside(self.mother, 'touch', '/go')
        while 'SecureRandom is' not in inside(self.mother, 'cat', '/said', check=False):
            time.sleep(0.2)
        say(f'{self.mother}: java {inside(self.mother, "cat", "/said")}')

    def drawn(self, m):
        rows = (line.split(' ') for line in inside(m, 'bash', '-c', 'cat < /dev/tcp/127.0.0.1/7001').splitlines())
        return {int(it[0]): (int(it[1]), it[2:]) for it in rows}


with Draws() as lab:
    time.sleep(2)
    say(amoeba('adopt', lab.mother, '--port', '7000', '--group', '7002-7003'))
    d = amoeba('divide', lab.mother)
    time.sleep(2)
    say(f'divided, remarks: {d["remarks"]}')
    mothers, hers = lab.drawn(lab.mother), lab.drawn(d['daughter'])
    both = sorted(mothers.keys() & hers.keys())
    # The daughter's clock jumps by the time it took to create the daughter. The first round after the jump is the first
    # that it drew by itself.
    cut = max(both[1:], key=lambda it: hers[it][0] - hers[it - 1][0] if it - 1 in hers else 0)
    since = [it for it in both if it >= cut]
    say(
        f'round {cut} is the first she drew by herself, {hers[cut][0] - hers[cut - 1][0]} ms after the one '
        f'before; {len(since)} rounds since then in both'
    )
    lab.is_('before it the two are one', all(mothers[it][1] == hers[it][1] for it in both if it < cut - 1))
    for at, name in enumerate(NAMES):
        same = [it for it in since if mothers[it][1][at] == hers[it][1][at]]
        early = [it - cut for it in same[:5]]
        say(f'{name}: {len(same)} of {len(since)} the same{f", the first in rounds {early}" if same else ""}')
        if at < 2:
            lab.is_(f'{name} differs', not same, len(same))
    code = lab.end()
sys.exit(code)
