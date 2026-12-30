#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests that a division is called off if the guest service cannot access the memory of a program that draws random
numbers.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh
  bash e2e/install-service.sh ~/virtax-one $(UNREACHABLE=1 bash e2e/image.sh); python3 e2e/unreachable.py
The guest service of this test is newborn with a loop beside it that makes that memory inaccessible
(e2e/unreachable.sh). The loop can also stop newborn, for `python3 e2e/helped.py silent` and `python3 e2e/asked.py
silent`. Install the usual guest service again afterwards."""

import sys
from lab import *

with Lab('unreachable') as lab:
    write(lab.mother, 'rig/wipes')
    inside(
        lab.mother,
        'sh',
        '-c',
        (
            'mkfifo /w; (setsid sleep 86400 > /w 2> /dev/null < /dev/null &); setsid /wipes < /w > /wipes.log 2>&1 & '
            'sleep 0.5; echo > /w'
        ),
    )

    def draw(m):
        inside(m, 'sh', '-c', 'echo > /w; sleep 0.2')
        return inside(m, 'tail', '-1', '/wipes.log')

    def reach(what):
        inside(lab.mother, 'sh', '-c', f'echo {what} > /reach')
        for _ in range(100):
            if inside(lab.mother, 'cat', '/reached', check=False) == what:
                return
            time.sleep(0.1)
        sys.exit('this is not the guest service of e2e/unreachable.sh')

    reach('all')
    draw(lab.mother)
    lab.adopt()
    callers = lab.callers(80, 20, 40)
    time.sleep(1)
    for what, when in (
        ('unwritable', 'she is found out in the daughter, and the division is called off'),
        ('unreadable', 'she is found out before anybody has to wait'),
    ):
        reach(what)
        why = amoeba('divide', lab.mother, check=False)
        if isinstance(why, dict):
            a, b = draw(lab.mother), draw(why['daughter'])
            lab.is_(when, False, f'divided, and the two draw {a} and {b}')
            amoeba('retire', why['daughter'], '--drain', check=False) if why['moved'] == 0 else None
            continue
        lab.is_(when, 'wipes (' in why and ('called off' in why) == (what == 'unwritable'), why)
        time.sleep(1)
        lab.is_(
            'the mother has everyone, and nothing is left over',
            lab.spread() == {lab.mother: 100} and lab.left_over() == [],
            (lab.spread(), lab.left_over()),
        )
    reach('all')
    d = amoeba('divide', lab.mother)['daughter']
    a, b = draw(lab.mother), draw(d)
    lab.is_('with her memory in reach she divides, and the two draw differently', a != b, (a, b))
    lab.nothing_lost('nobody lost anything', callers)
sys.exit(lab.end())
