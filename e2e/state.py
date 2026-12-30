#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests what happens to the state of rooms when a daughter is retired or dies. Each room keeps a number in memory and
on the disk.
  . ~/virtax.env; bash deploy/install.sh; python3 e2e/state.py WHAT
  lost    the daughter's rooms are at the first machine again, as they were at the division, both when the watch retires
          the daughter and when the operator does. This is a limit, and the test shows it
  kept    in a family adopted with --stateful the watch retires no daughter, and the operator only with --lose-state
  died    a daughter of such a family dies. Her disk stays through all that Amoeba does afterwards, and what her rooms
          wrote is on it. Without --stateful it is removed"""

import sys, time
from lab import *

what = sys.argv[1]
ROOMS, BY = 8, 'GET /room/([^ /?]+)'


class Rooms(Lab):
    def __init__(self, name):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0
        self.clean()
        self.network = self.made('network', 'create')
        ids = []
        for who, run in (
            ('rooms', 'while [ ! -e /go ]; do sleep 0.1; done; exec node /keeps.mjs serve 8080'),
            ('callers', 'exec sleep 86400'),
        ):
            disk = self.made('disk', 'from-image', NODE)
            vx('disk', 'wait', disk)
            ids.append(self.machine(disk, who, run))
        self.mother, self.outside = ids
        for m in ids:
            vx('machine', 'wait', m, 'running')
            write(m, 'e2e/keeps.mjs')
        self.address = address(self.mother)
        inside(self.mother, 'touch', '/go')
        while ':1F90 ' not in inside(self.mother, 'cat', '/proc/net/tcp', '/proc/net/tcp6'):
            time.sleep(0.05)
        say(f'the rooms are {self.mother}, at {self.address}')

    def machine(self, disk, name, run):
        net = f'eth0={self.network}'
        words = ('--name', name, '--net', net, '--service', 'amoeba', '--', 'sh', '-c', run)
        return self.made('machine', 'create', disk, *words)

    def dies(self, d):
        """Kills the process of a daughter, and waits until the family is without her. Returns her disk."""
        disk = next(it['disk'] for it in machine(d)['shape']['devices'] if it['kind'] == 'block')
        tap = next(it['tap'] for it in self.family()['family']['members'] if it['machine'] == d)
        name = next(l['ifname'] for l in json.loads(sh('ip', '-j', 'link')) if l['ifindex'] == tap)
        sh('sudo', 'kill', '-9', vmms()[name])
        while d in self.members():
            time.sleep(0.05)
        return disk

    def there(self, d, disk):
        """Whether a machine and a disk that carry the family's label still exist."""
        label = ['--label', f'amoeba.family={self.mother}', '--json']
        ids = lambda kind: [it['id'] for it in json.loads(vx(kind, 'list', *label))[kind + 's']]
        return d in ids('machine'), disk in ids('disk')

    def written(self, disk):
        """What the rooms have written on a disk, read from a copy of it in another machine."""
        copy = self.made('disk', 'copy', disk)
        vx('disk', 'wait', copy)
        reader = self.machine(copy, 'reader', 'exec sleep 86400')
        vx('machine', 'wait', reader, 'running')
        return {r: int(inside(reader, 'cat', f'/kept/{r}')) for r in inside(reader, 'ls', '/kept').split()}

    def ask(self):
        return json.loads(inside(self.outside, 'node', '/keeps.mjs', 'ask', self.address, '8080', str(ROOMS)))

    def divided(self):
        """Divides while there is a caller in every room. The callers go on counting for 3 s, then all leave. Returns
        the daughter, the last number that each room's caller received, and the rooms that the daughter has."""
        inside(self.outside, 'rm', '-f', '/stop')
        stay = subprocess.Popen(
            [
                'vx',
                'machine',
                'exec',
                self.outside,
                '--',
                'node',
                '/keeps.mjs',
                'stay',
                self.address,
                '8080',
                str(ROOMS),
            ],
            stdout=subprocess.PIPE,
            text=True,
        )
        time.sleep(1.5)
        d = amoeba('divide', self.mother)
        time.sleep(3)
        inside(self.outside, 'touch', '/stop')
        last = json.loads(stay.communicate(timeout=30)[0])
        self.is_(
            'half of the rooms move, and every caller counts on without a step missing',
            d['moved'] == d['stayed'] == ROOMS // 2 and len(last) == ROOMS,
            last,
        )
        hers = {r for r in last if inside(d['daughter'], 'cat', f'/kept/{r}') == str(last[r])}
        self.is_('each number is on the disk of one of them', len(hers) == ROOMS // 2, sorted(hers))
        self.is_('newcomers find every room as it was left', self.ask() == {r: [n, n] for r, n in last.items()})
        return d['daughter'], last, hers

    def missing(self, last):
        now = self.ask()
        return {r: last[r] - now[r][0] for r in last if now[r] != [last[r]] * 2}

    def watched(self, seconds):
        """Runs the watch over the idle family for up to `seconds`. Returns whether the daughter was retired."""
        amoeba('watch', self.mother, '--above', '99%', '--below', '90%', '--for', '1s')
        t = time.monotonic()
        while (one := len(self.members()) == 1) is False and time.monotonic() - t < seconds:
            time.sleep(0.3)
        amoeba('watch', self.mother, '--off')
        return one


with Rooms('state-' + what) as lab:
    if what == 'lost':
        say(amoeba('adopt', lab.mother, '--port', '8080', '--group-by', BY))
        for how in ('the watch', 'the owner'):
            d, last, hers = lab.divided()
            if how == 'the watch':
                lab.is_('the watch retires a daughter nobody calls', lab.watched(30))
            else:
                say(amoeba('retire', d))
            gone = lab.missing(last)
            lab.is_(
                f'{how} has retired her: what her rooms counted since the division is lost, and only that',
                set(gone) == hers and all(it >= 20 for it in gone.values()),
                gone,
            )
    if what == 'kept':
        say(amoeba('adopt', lab.mother, '--port', '8080', '--group-by', BY, '--stateful'))
        d, last, hers = lab.divided()
        lab.is_('the watch retires nobody', not lab.watched(8), lab.spread())
        killed(lab)
        for more in ([], ['--drain']):
            why = amoeba('retire', d, *more, check=False)
            lab.is_(
                f'the owner is told what would be lost{" with --drain" if more else ""}',
                'lose-state' in str(why) and '4 groups' in str(why),
                why,
            )
        lab.is_(
            'and nothing is changed: newcomers find every room as it was left',
            not lab.missing(last) and not any(m['leaving'] for m in lab.family()['family']['members']),
        )
        print(sh('sudo', 'amoeba', 'family', lab.mother), end='')
        say(amoeba('retire', d, '--lose-state'))
        gone = lab.missing(last)
        lab.is_(
            'retired all the same, her rooms are as they were at the division',
            set(gone) == hers and all(it >= 20 for it in gone.values()),
            gone,
        )
    if what == 'died':
        say(amoeba('adopt', lab.mother, '--port', '8080', '--group-by', BY))
        d, last, hers = lab.divided()
        disk, t = lab.dies(d), time.monotonic()
        while any(lab.there(d, disk)) and time.monotonic() - t < 20:
            time.sleep(0.1)
        lab.is_('without --stateful nothing of her stays', lab.there(d, disk) == (False, False), lab.left_over())
        say(amoeba('retire', lab.mother))
        stateful = ('adopt', lab.mother, '--port', '8080', '--group-by', BY, '--stateful')
        say(amoeba(*stateful))
        d, last, hers = lab.divided()
        disk = lab.dies(d)
        gone = lab.missing(last)
        lab.is_('newcomers find her rooms as they were at the division', set(gone) == hers, gone)
        both = lambda: lab.there(d, disk) == (True, True)
        time.sleep(3)
        lab.is_('with --stateful her machine and her disk stay', both())
        killed(lab)
        time.sleep(3)
        lab.is_('they stay when the daemon starts again', both())
        lab.dies(lab.divided()[0])
        lab.is_('they stay when the family divides again', both())
        say(amoeba('retire', lab.mother))
        say(amoeba(*stateful))
        lab.divided()
        lab.is_('they stay when the family is adopted anew and divides', both())
        found = lab.written(disk)
        lab.is_('what her rooms wrote is on her disk', all(found[r] == last[r] for r in hers), (found, last))
    code = lab.end()
sys.exit(code)
