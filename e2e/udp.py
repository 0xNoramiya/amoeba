#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Shows what happens to UDP callers in a division. Amoeba divides only TCP connections. This script prints what it sees
and checks nothing, and no test depends on it.
  . ~/virtax-one/env; python3 e2e/udp.py [SECONDS]      with SECONDS it stays that long, for callers from outside at
                                                        port 30001, and divides once more halfway"""

import subprocess, sys, time
from lab import *


class Udp(Lab):
    def __init__(self):
        self.name, self.label, self.bad = 'udp', ['--label', 'amoeba.family=udp'], 0
        self.clean()
        self.network = self.made('network', 'create')
        disks = [self.made('disk', 'from-image', NODE) for _ in range(2)]
        for disk in disks:
            vx('disk', 'wait', disk)
        made = lambda disk, name, *w: self.made(
            'machine',
            'create',
            disk,
            '--name',
            name,
            '--net',
            f'eth0={self.network}',
            '--service',
            'amoeba',
            '--',
            'sh',
            '-c',
            *w,
        )
        self.mother, self.outside = (
            made(
                disks[0],
                'server',
                'while [ ! -e /udp.mjs ]; do sleep 0.1; done; sleep 0.5; exec node /udp.mjs serve 5001',
            ),
            made(disks[1], 'caller', 'exec sleep 86400'),
        )
        for m in (self.mother, self.outside):
            vx('machine', 'wait', m, 'running')
            write(m, 'e2e/udp.mjs')
        self.address = address(self.mother)
        vx('port', 'allocate', 'ports', 'udp', '--port', '30001', '--to', f'{self.mother}:eth0:5001', *self.label)
        time.sleep(3)


with Udp() as lab:
    say(f'a UDP server is in {lab.mother}, at {lab.address}, and at port 30001 of this server')
    ask = lambda seconds, where, port: ['node', '/udp.mjs', 'ask', where, str(port), str(seconds)]
    say('a caller on her network, alone with her, hears:', inside(lab.outside, *ask(3, lab.address, 5001)))
    say(
        'a caller on this server, at its own public port, hears:',
        sh('node', 'e2e/udp.mjs', *ask(3, PUBLIC, 30001)[2:]).strip(),
    )
    say(
        'what her kernel knows of her callers (/proc/net/udp):',
        ' | '.join(' '.join(l.split()[1:4]) for l in inside(lab.mother, 'cat', '/proc/net/udp').splitlines()[1:]),
    )
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--port', '5001'))
    it = subprocess.Popen(
        ['vx', 'machine', 'exec', lab.outside, '--', *ask(14, lab.address, 5001)], stdout=subprocess.PIPE, text=True
    )
    time.sleep(2)
    d = amoeba('divide', lab.mother)
    say(
        f"divided, {d['moved']} connections moved, gate {d['gate_shut_ms']:.0f} ms; the daughter is at "
        f"{address(d['daughter'])}"
    )
    say('a caller who was there through the division hears:', it.communicate()[0].strip())
    say('newcomers on her network hear:', [inside(lab.outside, *ask(1, lab.address, 5001)) for _ in range(4)])
    if len(sys.argv) > 1:
        say('waiting for callers from outside')
        time.sleep(int(sys.argv[1]) / 2)
        amoeba('divide', lab.mother)
        say('divided')
        time.sleep(int(sys.argv[1]) / 2)
