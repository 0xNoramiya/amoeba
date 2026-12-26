#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Callers from another computer, by a public port of this server and whatever lies before it. Here:
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/outside.py [CALLERS]
It says when they can dial ports 30000 and 30002 of this server, divides the machine three times while they talk, and
ends when they have hung up. What became of them only they can say. On the other computer:
  bash e2e/call.sh ADDRESS 30000 30002
or with whatever public ports lead to these two. The workflow `outside` does it on a runner of GitHub's. Both ends print
the first sequence numbers of the connections: where they are the same, nothing in between has ended TCP."""
import sys, time
from lab import *
many = int(sys.argv[1]) if len(sys.argv) > 1 else 100

with Lab('outside') as lab:
    first = subprocess.Popen(['bash', 'e2e/first-seq.sh', '30000', '30002'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    lab.adopt(); lab.public(30000); lab.public(30002, 7002); say('callers may dial ports 30000 and 30002 of this server')
    t = time.monotonic()
    while sum(lab.spread().values()) < many:
        if time.monotonic() - t > 600: sys.exit(f'only {lab.spread()} came')
        time.sleep(0.5)
    time.sleep(3); say('they are there:', list(lab.spread().values()))
    callers = [words[2] for words in map(str.split, inside(lab.mother, 'cat', '/proc/net/tcp').splitlines()) if words[1].endswith(':1B58') and words[3] == '01']
    say('the machine sees them come from', *{socket.inet_ntoa(bytes.fromhex(it.split(':')[0])[::-1]) for it in callers})
    print(first.communicate()[0], end='', flush=True)
    for nth in (0, 0, 1):  # twice the first machine, then a daughter
        d = amoeba('divide', lab.members()[nth]); lab.is_('half of them move, and no stray is left', abs(d['moved'] - d['stayed']) <= 1 and d['strays_left'] == 0 and not d['remarks'], {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'gate_shut_ms')}); time.sleep(4)
    say('spread over', list(lab.spread().values()), 'they talk on')
    while sum(lab.spread().values()): time.sleep(1)
    say('they have hung up'); time.sleep(2); lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
sys.exit(lab.end())
