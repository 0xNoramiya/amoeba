#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""An arena of eight rooms, one at each port, divides, and no room is ever split. In every tick each player is told how
many are in the room, and the swarm counts the players from whose room somebody was missing: `apart`.
  . ~/virtax-one/env; bash deploy/install.sh; cargo build --release --target x86_64-unknown-linux-musl -p swarm; python3 e2e/rooms.py WHAT
  split      the owner does not name the rooms: they are split, and the players notice. Without this the rest proves nothing
  grow       the rooms are named as groups: 1 to 8 machines while players keep coming, then a daughter leaves
  trouble    while players wait at the gate the division is called off, then the daemon is killed; then a daughter is removed
"""

import sys, time
from lab import *

what = sys.argv[1]
ROOMS, SEATS = 8, 25
if f"what == '{what}'" not in open(__file__).read():
    sys.exit(f'no such test: {what}')


def until(wait, sees):
    t = time.monotonic()
    while not (it := sees()) and time.monotonic() - t < wait:
        time.sleep(0.3)
    return it


with Arena('rooms-' + what, ROOMS) as lab:
    say(
        amoeba(
            'adopt',
            lab.mother,
            *(
                [w for r in range(ROOMS) for w in ('--port', str(7000 + r))]
                if what == 'split'
                else ['--group', f'7000-{6999 + ROOMS}']
            ),
        )
    )
    first = Swarm(lab, ROOMS * SEATS)
    first.all_there()
    time.sleep(2)
    lab.is_('every room is whole', first.well(), first.last)

    def whole(swarm, more=''):
        time.sleep(2.5)
        lab.is_('every room is whole' + more, swarm.well(), swarm.last)

    def places():
        """Who has the players of each room. Each room has to be with one member."""
        at = lab.where()
        lab.is_(
            'every room is in one machine',
            len(at) == ROOMS and all(len(it) == 1 for it in at.values()),
            sorted(len(it) for it in at.values()),
        )
        return {r: next(iter(it)) for r, it in at.items()}

    if what == 'split':
        lab.judged(amoeba('divide', lab.mother), ROOMS * SEATS // 2)
        time.sleep(2.5)
        s = first.last
        lab.is_(
            'the players notice that rooms are split',
            s['apart'] > ROOMS * SEATS // 2 and s['lost'] == s['wrong'] == 0,
            s,
        )
    if what == 'grow':
        # They come all the while: 40 a second, five to each room.
        second = Swarm(lab, 480, '--ramp', '40', '--seats', str(SEATS + 480 // ROOMS))
        shut = []
        while len(members := lab.members()) < 8:
            for m in members:
                d = amoeba('divide', m)
                shut.append(d['gate_shut_ms'])
                lab.is_(
                    'a division in whole rooms, and no stray is left',
                    d['strays_left'] == 0 and not d['remarks'],
                    {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks')},
                )
        say(
            'the gate was shut for',
            [round(ms) for ms in shut],
            'ms; meanwhile there were',
            second.last['players'],
            'newcomers',
        )
        second.all_there()
        whole(second, ', with all who came meanwhile')
        whole(first)
        lab.is_(
            'some of them waited at a gate, and not for long',
            200 < second.last['dial'] < 2000,
            f"{second.last['dial']} ms at most",
        )
        at = places()
        lab.is_('each machine has one', len(set(at.values())) == 8, list(lab.spread().values()))
        why = amoeba('divide', lab.mother, check=False)
        lab.is_('one room is not divided', 'a group is never split' in str(why), why)
        print(sh('sudo', 'amoeba', 'family', lab.mother), end='')
        room, she = next((r, m) for r, m in at.items() if m != lab.mother)
        leaving = subprocess.Popen(
            ['sudo', 'amoeba', 'retire', she, '--drain'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
        )
        time.sleep(1.5)
        third = Swarm(lab, 80, '--seats', str(SEATS + 480 // ROOMS + 10))
        third.all_there()
        whole(third, ' while a daughter is leaving: newcomers still find theirs with her')
        lab.is_('her room is with her', places()[room] == she)
        # All of them first: whoever is left sees the others go.
        for swarm in (first, second, third):
            lab.is_('nobody was lost', swarm.well(), swarm.last)
        for swarm in (first, second, third):
            swarm.leave()
        lab.is_(
            'she goes when her room is empty',
            until(10, lambda: she not in lab.members()),
            leaving.communicate(timeout=10)[0].strip(),
        )
        last = Swarm(lab, 160)
        last.all_there()
        whole(last, ' in the seven who are left')
        at = places()
        lab.is_('her room is another\'s', at[room] != she)
        last.leave()
    if what == 'trouble':
        made = lambda: [
            m['id']
            for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']
        ]
        coming = Swarm(lab, 160, '--ramp', '40', '--seats', str(SEATS + 20))
        time.sleep(0.5)
        it = at_the_gate(lab.mother)
        lab.gone(until_made(it, made)[0])
        why = it.communicate()[0].strip()
        lab.is_('without a daughter the division is called off', 'called off' in why, why)
        coming.all_there()
        whole(coming, ', with those who came meanwhile')
        lab.is_('the mother has them all', set(places().values()) == {lab.mother}, coming.last['dial'])
        more = Swarm(lab, 160, '--ramp', '40', '--seats', str(SEATS + 40))
        time.sleep(0.5)
        it = at_the_gate(lab.mother)
        killed(lab)
        say('whoever asked was told:', it.communicate()[0].strip())
        more.all_there()
        whole(more, ' after the daemon was killed at the gate')
        places()
        time.sleep(2)
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
        d = amoeba('divide', lab.mother)['daughter']
        whole(more, ' in two machines')
        at = places()
        hers = [r for r in at if at[r] == d]
        lab.gone(d)
        time.sleep(3)
        lab.is_(
            'with a daughter only her rooms are lost',
            first.last['lost'] == len(hers) * SEATS and first.last['players'] == (ROOMS - len(hers)) * SEATS,
            first.last,
        )
        last = Swarm(lab, 80)
        last.all_there()
        whole(last, ': who comes to them now meets the others')
        lab.is_('at the first machine', set(places().values()) == {lab.mother})
sys.exit(lab.end())
