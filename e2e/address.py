#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Which addresses a daughter has. virtax gives her net one of its own, and our guest service holds the family's on `lo`. virtax's init sets
a machine's nets anew after a start from a point and whenever a net comes or goes, and it must leave the family's alone.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/address.py"""

import sys, time
from lab import *


def has(m):
    return {
        (w[1], w[3].partition('/')[0]) for w in map(str.split, inside(m, 'ip', '-o', '-4', 'addr').splitlines())
    } - {('lo', '127.0.0.1')}


def announces(m):
    return inside(m, 'cat', '/proc/sys/net/ipv4/conf/all/arp_announce')


def steady(m, want, seconds):
    """What she has besides, or lacks, in the time after the first three seconds. Until then she may hold an address for copies that are yet to be reset."""
    time.sleep(3)
    end, wrong = time.monotonic() + seconds, []
    while time.monotonic() < end:
        if (now := has(m)) != want and now not in wrong:
            wrong.append(now)
        time.sleep(0.5)
    return wrong


with Lab('address') as lab:
    lab.adopt()
    family = lab.address
    callers = lab.callers(60, 20, 100)
    lab.is_(
        'the first machine has the family address from virtax, and nothing on lo',
        has(lab.mother) == {('eth0', family)},
        has(lab.mother),
    )
    one = lab.judged(amoeba('divide', lab.mother), 40)
    two = lab.judged(amoeba('divide', one), 20)
    want = {m: {('eth0', address(m)), ('lo', family)} for m in (one, two)}
    lab.is_(
        'each has an address of her own',
        len({address(m) for m in lab.members()}) == 3,
        [address(m) for m in lab.members()],
    )
    # virtax tells a copy of her nets again for ten seconds.
    for who, m in (('a daughter', one), ("a daughter's daughter", two)):
        wrong = steady(m, want[m], 12)
        lab.is_(f'{who} has her own and the family address, and no other', not wrong, wrong or want[m])
    net = lab.made('network', 'create')
    vx('machine', 'plug', two, 'net', 'eth1', net)
    for _ in range(50):
        if any(dev == 'eth1' for dev, _ in has(two)):
            break
        time.sleep(0.2)
    more = next(d['address'] for d in machine(two)['shape']['devices'] if d['kind'] == 'net' and d['name'] == 'eth1')
    wrong = steady(two, want[two] | {('eth1', more)}, 5)
    lab.is_('with one more net she keeps both', not wrong, wrong or has(two))
    lab.is_('and asks for her gateway in her own name', announces(two) == '2', announces(two))
    vx('machine', 'unplug', two, 'eth1')
    wrong = steady(two, want[two], 5)
    lab.is_('and without it again', not wrong, wrong or has(two))
    second = lab.callers(60, 0, 8)
    s = lab.spread()
    lab.is_('newcomers reach all three', sum(s.values()) == 140 and min(s.values()) >= 40, s)
    lab.nothing_lost('no newcomer is lost', second)
    lab.nothing_lost('nor anybody else', callers, 150)
sys.exit(lab.end())
