#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests families that grow and shrink.
. ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/family.py WHAT
grow       grows from 1 to 2 to 4 to 8 members with 2,000 connections, none lost, then gets 800 newcomers
newcomers  go to the member with the fewest callers; closed connections are forgotten; ICMP "too big" errors reach the
           owner
slow       a daughter whose packets take 700 ms gets newcomers: their connections must not be taken for closed ones
again      callers hang up, and dial again from the same port just when the entry of the old connection is removed
layers     one daughter stays while 80 others come and go: virtax accepts at most 64 layers of memory (4 minutes)
drain      a daughter is retired while its callers hang up and dial again
watch      a busy family divides by itself, and shrinks when its load is low
"""

import re, sys, time
from lab import *

what = sys.argv[1]
if f"what == '{what}'" not in open(__file__).read():
    sys.exit(f'no such test: {what}')


def until(wait, sees):
    t = time.monotonic()
    while not (it := sees()) and time.monotonic() - t < wait:
        time.sleep(0.3)
    return it


def too_big(m):
    """How many ICMP "too big" errors this machine has received. Linux lists an ICMP type only once it has occurred."""
    names, counts = (
        l.split()[1:] for l in inside(m, 'grep', 'IcmpMsg', '/proc/net/snmp', check=False).splitlines() or ['x', 'x']
    )
    return int(dict(zip(names, counts)).get('InType3', 0))


with Lab('family-' + what, work=6000 if what == 'watch' else 0) as lab:
    lab.adopt()
    if what == 'grow':
        callers = lab.callers(1800, 200, 30)
        had = 2000
        while len(members := lab.members()) < 8:
            for m in members:
                lab.judged(amoeba('divide', m), had // len(members) // 2)
            say(f'{len(lab.members())} members:', list(lab.spread().values()))
        s = lab.spread()
        lab.is_('eight members have 250 each', sorted(s.values()) == [250] * 8, list(s.values()))
        time.sleep(1)
        more = Said(lab.outside, '/callers', '800', '0', '3', lab.address, '7000')
        more.until('connected ')
        time.sleep(0.5)
        s = lab.spread()
        lab.is_(
            'a burst of 800 newcomers is spread over all eight',
            sum(s.values()) == 2800 and max(s.values()) <= 355,
            list(s.values()),
        )
        lab.nothing_lost('no newcomer is lost', more)
        lab.nothing_lost('nothing is lost from 1 to 8', callers)
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
        print(sh('sudo', 'amoeba', 'family', lab.mother), end='')
    if what == 'newcomers':
        first = lab.callers(200, 0, 14)
        d = lab.judged(amoeba('divide', lab.mother), 100)
        e = lab.judged(amoeba('divide', d), 50)
        time.sleep(1)
        big = {m: too_big(m) for m in lab.members()}
        sent = int(inside(lab.outside, '/toobig', lab.address, '7000'))
        time.sleep(0.3)
        big = {m: too_big(m) - n for m, n in big.items()}
        lab.is_(
            'each member hears that a packet was too big for her own connections, and for no other',
            big == {lab.mother: 100, d: 50, e: 50} and sent == 200,
            big,
        )
        second = Said(lab.outside, '/callers', '100', '0', '4', lab.address, '7000')
        second.until('connected ')
        time.sleep(0.5)
        s = lab.spread()
        lab.is_(
            'newcomers go to those who have the fewest',
            all(98 <= v <= 102 for v in s.values()) and sum(s.values()) == 300,
            s,
        )
        lab.nothing_lost('no newcomer is lost', second)
        lab.nothing_lost('nor anybody else', first)
        lab.is_('closed connections are forgotten', until(5, lambda: lab.entries() == 0), lab.entries())
    if what == 'slow':
        d = lab.judged(amoeba('divide', lab.mother), 0)
        tap = next(m['tap'] for m in lab.family()['family']['members'] if m['machine'] == d)
        late = slowed(tap, 700)
        callers = lab.callers(200, 0, 25, life=2)
        time.sleep(10)
        s = lab.spread()
        lab.is_('she has callers like her mother', s[d] > 30, s)
        lab.nothing_lost('no newcomer is lost', callers)
    if what == 'again':
        inside(
            lab.outside, 'sh', '-c', 'echo 0 > /proc/sys/net/ipv4/tcp_max_tw_buckets'
        )  # a port is free as soon as it is closed
        lab.judged(amoeba('divide', lab.mother), 0)
        time.sleep(1)
        callers = lab.callers(400, 0, 30, life=0.5, away=2)
        most = {}
        for _ in range(20):
            time.sleep(0.3)
            most = {m: max(n, most.get(m, 0)) for m, n in lab.spread().items()}
        lab.is_('both have callers', len(most) == 2 and min(most.values()) > 20, most)
        lab.nothing_lost('nobody is lost', callers)
    if what == 'layers':
        callers = lab.callers(60, 0, 900, life=2)
        old = amoeba('divide', lab.mother)
        say('she stays:', old['daughter'])
        refused = []
        for n in range(80):
            it = amoeba('divide', lab.mother, check=False)
            if isinstance(it, str):
                refused.append(it)
                say(it)
                break
            if 'is retired' not in str(why := amoeba('retire', it['daughter'], '--drain', check=False)):
                refused.append(why)
                break
            if n % 10 == 9:
                say(
                    (
                        f'{n + 1} divisions, gate shut {it["gate_shut_ms"]:.0f} ms, layers, regions and MiB of all '
                        f'machines:'
                    ),
                    sh('sudo', 'rig/layers').strip(),
                )
        lab.is_('virtax refuses none of them', not refused, refused)
        inside(lab.outside, 'killall', '-USR1', 'callers')
        lab.nothing_lost('nobody is lost', callers)
    if what == 'drain':
        callers = lab.callers(150, 50, 24, life=4)
        d = lab.judged(amoeba('divide', lab.mother), 100)
        time.sleep(3)
        lab.is_('newcomers go to both', all(v > 60 for v in lab.spread().values()), lab.spread())
        # Forty more callers do not hang up before they end. The new daughter has the fewest callers, so from half a
        # second after its birth newcomers go to it, and it cannot be retired before they have left.
        e = amoeba('divide', d)['daughter']
        say('callers:', lab.spread())
        t = time.monotonic()
        why = amoeba('retire', e, check=False)
        lab.is_('she is not retired while she has callers', 'callers: wait' in str(why), why)
        time.sleep(1)
        quiet = Said(lab.outside, '/callers', '0', '40', '16', lab.address, '7000')
        quiet.until('connected ')
        order = subprocess.Popen(
            ['sudo', 'amoeba', 'retire', e, '--drain'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
        )
        time.sleep(8)
        s = lab.spread()
        held = s.get(e)
        lab.is_('only who never hangs up is still with her', held is not None and 0 < held <= 40, s)
        lab.nothing_lost('nothing is lost', callers)
        lab.nothing_lost('nor of the others', quiet)
        lab.is_(
            'she goes when the last has hung up',
            until(10, lambda: e not in lab.members()),
            order.communicate(timeout=10)[0].strip(),
        )
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
    if what == 'watch':
        # The callers demand 300 requests a second of 6 ms each, which is the work of 1.8 processors.
        say(amoeba('watch', lab.mother, '--above', '80%', '--below', '40%', '--for', '3s', '--at-most', '4'))
        callers = lab.callers(150, 0, 36)
        most = 1
        while callers.process_runs():
            f = lab.family()
            most = max(most, len(f['connections']))
            say('callers', f['connections'], 'load', [l and round(l) for l in f['loads']])
            time.sleep(2)
        lab.nothing_lost('nothing is lost', callers)
        lab.is_('the family divided by itself', 2 <= most <= 4, most)
        lab.is_('and shrinks to its first machine', until(40, lambda: lab.members() == [lab.mother]), lab.members())
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
sys.exit(lab.end())
