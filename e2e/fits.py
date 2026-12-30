#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Counts how many members of a family fit on this server.
. ~/virtax.env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/fits.py [SIZE:HOLDS[:WITHIN] ...]
Divides a machine of SIZE MiB whose program works on HOLDS MiB, then always the member with the most callers, until
there is no room for one more, or until the family has 32 members, the most it may have. WITHIN is how many seconds the
memory of the mother may take to write. It writes more in that time, and that counts too."""

from lab import *

bad = 0


def node():
    return next(m for m in json.loads(vx('node', 'list', '--json'))['members'] if m['kind'] == 'worker')


def server():
    it = node()
    return f"given {(it.get('memoryGiven') or 0) / 2**30:.1f} GiB, in use {it['memoryInUse'] / 2**30:.1f}"


for size, holds, *within in (
    map(int, it.split(':')) for it in sys.argv[1:] or ('512:64', '2048:512', '4096:1024', '8192:2048')
):
    it = node()
    say(
        f"machines of {size} MiB that work on {holds}. The server has {it['memoryTotal'] / 2**30:.1f} GiB "
        f"and may promise {it.get('overcommit', 2.0)} times as much; {server()}"
    )
    with Lab('fits', memory=f'{size}MiB', holds=holds) as lab:
        lab.adopt()
        callers = lab.callers(320, 0, 3600)
        time.sleep(1)
        many, d, slow = 1, None, 0
        while many < 32:
            since = sh('date', '+%F %T').strip()
            spread = lab.spread()
            d = amoeba('divide', max(spread, key=spread.get), *(f'--written-within={it}' for it in within), check=False)
            # A refusal because of a slow disk says nothing about room. The disk gets two minutes to become faster.
            if isinstance(d, str) and ' room' not in d and slow < 12:
                slow += 1
                say(f'{many} members, not divided: {d.strip()[-300:]}')
                time.sleep(10)
                continue
            if isinstance(d, str):
                break
            many += 1
            say(f"{many} members, gate {d['gate_shut_ms']:.0f} ms; {server()}")
        if isinstance(d, str):
            said = sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)
            shut = bool(re.search(r'^ *gate:', re.sub(r'\x1b\[[0-9;]*m', '', said), re.M))
            say(f"no more: {d.strip()[-600:]}")
            lab.is_('it was for want of room', ' room' in d)
            lab.is_('it was refused before the gate was shut', not shut)
        inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pidof callers)')
        lab.nothing_lost('nobody lost their connection', callers)
        say(f'RESULT {size}:{holds}: {many} members, the first machine among them')
        bad += lab.bad
sys.exit(bool(bad))
