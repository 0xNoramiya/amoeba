#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A division while the server's disk is slow. The mother's program works on all of its memory all the time, and ends itself when one
turn of that takes too long, as game servers do. After a point its memory is slow to touch, once. How long that is differs from
server to server, so it is measured first, with a point of virtax's alone. She may take 2.2 times as long, and the disk is as slow as makes
the next point come just before she is through. Beside a daughter who does the same work she takes up to 1.9 times as long, and the steps of
a division that do not depend on the disk take 2.6 s. What is left is how long the disk may take, and her owner says so: --written-within.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/disk.py WHAT
  fast    the disk as it is: whatever comes of the order, nobody is hurt
  slow    the disk is slow from before the order on: there is no division, and nothing of hers is worse than before
  sudden  the disk becomes slow when virtax has begun to write: the division is given up early, and her program gets over it
  changes the disk is slow, but not too slow for her, and what she changes while a point is written takes as long as the point: the division is given up
  watch   the disk is slow, and it is the watch that wants to divide her: it does not try again and again
"""

from lab import *

what = sys.argv[1]
HOLDS = 512
if what not in ('fast', 'slow', 'sudden', 'changes', 'watch'):
    sys.exit(f'no such test: {what}')
with Lab('disk-' + what, memory='1GiB', holds=HOLDS, limit=600, given=('--cpus', '2')) as lab:
    said = lambda m: vx('machine', 'logs', m, check=False)

    def turns(m):
        return [int(ms) for ms in re.findall(r'a turn of (\d+) ms', said(m))]

    # The machine stops soon after her program, and there is no log of a machine that has stopped.
    def lives(m):
        return 'ends itself' not in said(m) and machine(m)['phase'] == 'running'

    def rests(m, wait):
        """Until no turn is slow any more: then the program answers at once again."""
        t = time.monotonic()
        while time.monotonic() - t < wait and lives(m):
            it = time.monotonic()
            answer = inside(lab.outside, 'sh', '-c', f'nc -w 2 {lab.address} 7001 < /dev/null; true')
            if answer.startswith('talking=') and time.monotonic() - it < 0.6:
                return
            time.sleep(0.2)

    callers = lab.callers(40, 0, 600)
    time.sleep(2)
    lab.is_('before it no turn is slow', not turns(lab.mother), turns(lab.mother))
    point = lab.made('machine', 'capture', lab.mother)
    vx('point', 'wait', point)
    time.sleep(1)
    rests(lab.mother, 120)
    vx('point', 'remove', point)
    time.sleep(1)
    alone = sum(turns(lab.mother)) / 1000
    lab.is_('one point alone makes her slow, and she gets over it', lives(lab.mother) and alone > 1, f'{alone:.1f} s')
    limit, slow = round(2.2 * alone), round((HOLDS * 1.05 + 100) / (0.85 * alone))
    inside(lab.mother, 'sh', '-c', f'echo {limit} > /limit')
    within = max(1, round(0.3 * alone - 2.6))
    say(f'her program ends itself after {limit} s, so her memory has to be written within {within}')
    lab.adopt('--written-within', str(within))
    before = len(turns(lab.mother))

    def rested(members):
        for m in members:
            rests(m, 3 * limit)
        for m in members:
            lab.is_(f'the program in {m} has not ended itself', lives(m), turns(m)[before:])

    def unharmed():
        lab.is_(
            'no turn of hers was slow', lives(lab.mother) and not turns(lab.mother)[before:], turns(lab.mother)[before:]
        )

    def ordered(*how):
        t = time.monotonic()
        d = amoeba('divide', lab.mother, *how, check=False)
        say(
            f'the order took {time.monotonic() - t:.1f} s: '
            f'{d if isinstance(d, str) else (d["moved"], d["steps"], d["remarks"])}'
        )
        return d, [lab.mother] + ([d['daughter']] if isinstance(d, dict) else [])

    if what == 'fast':
        for _ in range(
            3
            # virtax can be slow at writing by itself too. Then there is no division, and she has to live through that
            # as well.
        ):
            d, members = ordered()
            rested(members)
            if isinstance(d, dict):
                break
        say(
            'she was divided'
            if isinstance(d, dict)
            else 'three times it was too slow for her: this says nothing of a division'
        )
    if what == 'slow':
        with slow_disk(slow):
            d, members = ordered()
            rested(members)
        lab.is_(
            'there is no division, and it says why',
            isinstance(d, str) and 'too slow for her' in d,
            d if isinstance(d, str) else d['moved'],
        )
        unharmed()
    if what == 'sudden':
        it, t = at_the_gate(lab.mother, 'estimated'), time.monotonic()
        with slow_disk(20):
            said_so = it.communicate(timeout=300)[0]
            took = time.monotonic() - t
            say(f'after {took:.1f} s: {said_so.strip()}')
        lab.is_('it is given up early, and it says why', 'has become slow' in said_so and took < 9, f'{took:.1f} s')
        lab.is_('no point of hers is left over', not lab.left_over(), lab.left_over())
        rested([lab.mother])
        # A division that was given up stands in the way of no other. Whether she lives through that one on time is what
        # `fast` asks.
        inside(lab.mother, 'sh', '-c', 'echo 600 > /limit')
        time.sleep(1)
        d, members = ordered('--written-within', '60')
        lab.is_('when the disk is fast again she divides', isinstance(d, dict))
        rested(members)
    if what == 'changes':
        # A page that a point holds takes her about 0.15 ms to write again, so she goes through all of her memory in 20
        # s. The disk is so slow that a point takes as long as that. Then the next one is all of her memory again.
        inside(lab.mother, 'sh', '-c', 'echo 600 > /limit')
        time.sleep(1)
        since = sh('date', '+%F %T').strip()
        with slow_disk(25):
            d, members = ordered('--written-within', '120')
        lab.is_(
            'it is given up, and it says why',
            isinstance(d, str) and 'changes so much' in d,
            d if isinstance(d, str) else d['moved'],
        )
        lab.is_('no point of hers is left over', not lab.left_over(), lab.left_over())
        steps = sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)
        lab.is_('the gate was never shut', not re.search(r'^ *gate:', steps, re.M))
        rested(members)
    if what == 'watch':
        since = sh('date', '+%F %T').strip()
        journal = lambda: re.findall(
            r'is left alone for (\w+): (.*)', sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)
        )
        with slow_disk(20):
            say(amoeba('watch', lab.mother, '--above', '2', '--below', '1', '--for', '1s'))
            time.sleep(80)
            tries = journal()
            amoeba('watch', lab.mother, '--off')
        lab.is_(
            'it tries again after 30 s, and then only after a minute',
            [pause for pause, _ in tries] == ['30s', '60s'],
            tries,
        )
        unharmed()
    lab.is_('nothing is left over', not lab.left_over(), lab.left_over())
    inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pidof callers)')
    lab.nothing_lost('nobody lost their connection', callers)
    code = lab.end()
sys.exit(code)
