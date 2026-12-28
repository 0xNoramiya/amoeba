#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A division while the server's disk is slow. The mother's program works on its memory all the time, and ends itself when one turn of
that takes too long, as game servers do. After every point its memory is slow to touch, and on a slow disk a division takes minutes.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/disk.py WHAT
  fast    the disk as it is: the same program is divided and lives, so what the others show is the disk
  slow    the disk writes 30 MB a second from before the order on
"""
from lab import *
what = sys.argv[1]; HOLDS, LIMIT, SLOW = 768, 60, 30
if what not in ('fast', 'slow'): sys.exit(f'no such test: {what}')
with Lab('disk-' + what, memory='1536MiB', holds=HOLDS, limit=LIMIT, given=('--cpus', '2')) as lab:
    def turns(m): return [int(ms) for ms in re.findall(r'a turn of (\d+) ms', vx('machine', 'logs', m, check=False))]
    def lives(m): return 'ends itself' not in vx('machine', 'logs', m, check=False)
    callers = lab.callers(40, 0, 300); lab.adopt(); time.sleep(3); lab.is_('before it no turn is slow', not turns(lab.mother), turns(lab.mother))
    with slow_disk(SLOW if what == 'slow' else None):
        began = time.monotonic(); d = amoeba('divide', lab.mother, check=False); say(f'{time.monotonic() - began:.1f} s: {d}'); time.sleep(5)
        members = [m for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']]
        until = time.monotonic() + LIMIT + 10
        while time.monotonic() < until and lives(lab.mother) and time.monotonic() - began < 200: time.sleep(2)
    say(f'slow turns of the mother, ms: {turns(lab.mother)}'); lab.is_('her program has not ended itself', lives(lab.mother))
    if what == 'fast':
        lab.is_('it divided', isinstance(d, dict) and d['moved'] == 20, d if isinstance(d, str) else d['moved']); say(f"slow turns of the daughter, ms: {turns(d['daughter'])}"); lab.is_("nor the daughter's", lives(d['daughter']))
    sh('true'); inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pidof callers)'); lab.nothing_lost('nobody lost their connection', callers)
    code = lab.end()
sys.exit(code)
