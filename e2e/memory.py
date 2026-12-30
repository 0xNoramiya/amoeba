#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""What a capture costs a machine that holds much memory: how long until the point is ready, for the first and for those
after it, and how long it then takes to read all of the memory once, which is what the search for generators does.
  . ~/virtax-one/env; make newborn; bash rig/images.sh; python3 e2e/memory.py [MIB]"""

import sys
from lab import *

HOLDS = int(sys.argv[1]) if len(sys.argv) > 1 else 2048
with Lab('memory', memory=f'{HOLDS + 1024}MiB', holds=HOLDS) as lab:
    write(lab.mother, 'target/x86_64-unknown-linux-musl/release/newborn')

    def search(when):
        t = time.monotonic()
        inside(lab.mother, '/newborn', 'fresh', timeout=600)
        say(f'a search {when}: {time.monotonic() - t:.2f} s')

    def capture(what):
        t = time.monotonic()
        p = lab.made('machine', 'capture', lab.mother)
        asked = time.monotonic()
        vx('point', 'wait', p, timeout=600)
        say(f'{what}: the call {1000 * (asked - t):.0f} ms, ready after {1000 * (time.monotonic() - t):.0f} ms')
        return p

    search('before any capture')
    search('again')
    first = capture('the first point')
    second = capture('the second')
    vx('point', 'remove', first)
    capture('the third, with the first removed')
    search('after a capture')
    search('again')
sys.exit(lab.end())
