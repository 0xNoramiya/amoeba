#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests a division for which the server has no memory left.
. ~/virtax.env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/room.py [later]
virtax starts a machine only when the memory promised to all of them stays below what the server may promise. The gate
must not be shut for a daughter that has no place: the callers would wait for nothing.
later    there is room when the order comes, and none when the mother's memory has been written, because the mother
         writes another GiB meanwhile. virtax counts that only from rules 13 on"""

import sys
from lab import *

worker = next(m for m in json.loads(vx('node', 'list', '--json'))['members'] if m['kind'] == 'worker')
total, times = worker['memoryTotal'] >> 20, worker.get('overcommit', 2.0)
share = total * 2 // 5
say(f"the server has {total} MiB, may promise {times} times as much, and has {worker['memoryInUse'] >> 20} MiB in use")


def refused(lab, callers, since, d):
    said = sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)
    lab.is_('there is no division, and it says that there is no room', isinstance(d, str) and ' room' in d)
    lab.is_(
        'the gate was never shut for it',
        not re.search(r'^ *gate:', said, re.M),
        re.findall(r'^ *([a-z ]+): [\d.]+ ms', said, re.M),
    )
    lab.is_(
        'she is alone in her family, and nothing is left over',
        lab.members() == [lab.mother] and not lab.left_over(),
        lab.left_over(),
    )
    inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pidof callers)')
    lab.nothing_lost('nobody lost their connection', callers)
    say(f"the longest silence: {re.search('longest_silence=([^ ]*)', callers.until('FINAL', 1))[1]}")


if sys.argv[1:] == ['later']:
    rules = json.loads(vx('cluster', 'version', '--json'))['rules']
    if rules < 13 or times != 1:
        sys.exit(f'this is about rules 13 and a server that promises its memory once, and here are {rules} and {times}')
    # Mother and daughter, 1 GiB for the callers, and what is under the mother: our 2 GiB and about a tenth more when
    # the order comes, and 1 GiB more at the gate.
    share = (total - 1024 - 2048 - 600) // 2
    with Lab('room', memory=f'{share}MiB', holds=1024) as lab:
        fill = 'dd if=/dev/urandom of=/w/x bs=1M count=1024 conv=notrunc 2> /dev/null'
        inside(lab.mother, 'sh', '-c', f'mkdir /w; mount -t tmpfs -o size=2g none /w; {fill}')
        lab.adopt('--written-within', '90')
        callers = lab.callers(80, 20, 600)
        time.sleep(2)
        since = sh('date', '+%F %T').strip()
        # Writing again to a page that a point holds takes the mother about 0.12 ms, so the GiB takes half a minute. The
        # slow disk needs longer than that for the first point. Once the mother is done the disk is fast again, because
        # a division is also given up when the last point takes 5 s.
        with slow_disk(60):
            it = at_the_gate(lab.mother, 'searched')
            inside(lab.mother, 'sh', '-c', fill)
        d = it.communicate()[0].strip()
        say(d)
        refused(lab, callers, since, d)
        code = lab.end()
    sys.exit(code)
with Lab('room', memory=f'{share}MiB', holds=64) as lab:
    lab.adopt()
    callers = lab.callers(80, 20, 600)
    time.sleep(2)
    # Idle machines as large as the mother, until virtax has no place for one more. So there is none for a daughter.
    many = 0
    while many < 9:
        disk = lab.made('disk', 'from-image', BUSYBOX)
        vx('disk', 'wait', disk)
        r = subprocess.run(
            ['vx', 'machine', 'create', *lab.label, '--json', disk, '--memory', f'{share}MiB', '--', 'sleep', '86400'],
            capture_output=True,
            text=True,
        )
        if r.returncode:
            say(f'after {many} others: {r.stderr.strip()[-400:]}')
            break
        m = json.loads(r.stdout)['id']
        waited = subprocess.run(['vx', 'machine', 'wait', m, 'running'], capture_output=True, text=True)
        if waited.returncode:
            say(f'after {many} others: {waited.stderr.strip()[-400:]}')
            lab.gone(m)
            break
        many += 1
    lab.is_('one more has no place', many < 9, many)
    since = sh('date', '+%F %T').strip()
    t = time.monotonic()
    d = amoeba('divide', lab.mother, check=False)
    took = time.monotonic() - t
    say(f'the order took {took:.1f} s: {d if isinstance(d, str) else d["steps"]}')
    refused(lab, callers, since, d)
    for m in [
        x['id']
        for x in json.loads(vx('machine', 'list', *lab.label, '--json'))['machines']
        if x['id'] not in (lab.mother, lab.outside)
    ][:1]:
        lab.gone(m)
    d = amoeba('divide', lab.mother, check=False)
    lab.is_(
        'with one of the others gone she divides',
        isinstance(d, dict),
        d if isinstance(d, str) else f'gate shut {d["gate_shut_ms"]:.0f} ms',
    )
    code = lab.end()
sys.exit(code)
