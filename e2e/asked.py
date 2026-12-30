#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Rooms behind one port: a newcomer says which one they want, and gets to the machine that has it.
. ~/virtax-one/env; bash deploy/install.sh; bash rig/images.sh; cargo build --release --target x86_64-unknown-linux-musl -p swarm; python3 e2e/asked.py WHAT
words      every way to say it, and to say nothing or something else; then the machine is let go of
grow       1 to 8 machines while players keep coming, then a daughter leaves
trouble    while players wait at the gate the division is called off, then the daemon is killed; then a daughter is removed
flood      300,000 callers dial who are not there: no table fills, and players do not notice
lossy      a poor way: one packet in twenty is lost at each machine, and what they say takes 100 ms to the callers, while callers come and a machine divides
hard       callers come while a family is adopted; 2,300 never come to the point; and the program takes nobody for some seconds
silent     a member's guest service does not answer while another divides, and newcomers do not wait for it, not even from a port she had a caller at. It needs the guest service of e2e/unreachable.py
isolate    one caller is taken out of their group, and the others stay together
before     1,700 callers have come and gone when the family is adopted, and come again from the same ports: some during a division, some after it, and all when the kernel, which remembers a closed connection for a minute, is about to forget them. A daughter does so later than her mother
turn       newcomers are answered by one who is not the one furthest behind, as when two clocks are too close to tell. Then the
           minute turns for her, and not yet for those who have the groups: they refuse a cookie of a minute to come
late       newcomers wait for the gate, and after it only until the daughter's clock has passed the moment when they were answered
paused     a member is paused for 70 seconds and goes on, a daughter and then the first machine, while newcomers dial all the while
hibernated [SECONDS]
           a daughter is hibernated for 70 seconds or so many and woken, the same way, and nobody new gets to her then. Then the first
           machine for as long, so that their clocks are together again: nobody can reach any of them meanwhile
often      the first machine divides 50 times while an older daughter stays, and newcomers dial during each. When the disk is too slow just then, it is asked again
minutes    three divisions in six minutes, with newcomers all the while: a cookie holds the minute it was made in
"""

import sys, time
from collections import Counter
from lab import *

what = sys.argv[1]
ROOMS, SEATS, BY = 16, 20, 'GET /room/([^ /?]+)'
SLEEP = int(sys.argv[2]) if len(sys.argv) > 2 else 70
if f"what == '{what}'" not in open(__file__).read():
    sys.exit(f'no such test: {what}')
COOKIES = ('/proc/sys/net/ipv4/tcp_syncookies', '/proc/sys/net/ipv4/tcp_max_tw_buckets')


def until(wait, sees):
    t = time.monotonic()
    while not (it := sees()) and time.monotonic() - t < wait:
        time.sleep(0.3)
    return it


with Arena('asked-' + what, ROOMS, by_name=True) as lab:

    def words(*w):
        return [
            json.loads(l)
            for l in inside(lab.outside, 'node', '/words.mjs', lab.address, '8080', *map(str, w)).splitlines()
        ]

    def going(*w):
        return subprocess.Popen(
            ['vx', 'machine', 'exec', lab.outside, '--', 'node', '/words.mjs', lab.address, '8080', *map(str, w)],
            stdout=subprocess.PIPE,
            text=True,
        )

    def sums(it, slowest):
        it = json.loads(it.communicate()[0])
        lab.is_(
            'every call was served',
            it['served'] == it['calls'] > 0 and it['slowest'] < slowest,
            {k: it[k] for k in ('calls', 'served', 'p50', 'p99', 'slowest', 'failed')},
        )
        return it['calls']

    def adopt(*more):
        say(amoeba('adopt', lab.mother, '--port', '7000', '--port', '8080', '--group-by', BY, *more))

    def whole(swarm, more=''):
        time.sleep(2.5)
        lab.is_('every room is whole' + more, swarm.well(), swarm.last)

    def places(many=ROOMS, rooms=None):
        """Who has the players of each room. Each room has to be with one member."""
        at = {r: it for r, it in lab.where().items() if rooms is None or r in rooms}
        lab.is_(
            'every room is in one machine',
            len(at) == many and all(len(it) == 1 for it in at.values()),
            sorted(len(it) for it in at.values()),
        )
        return {r: next(iter(it)) for r, it in at.items()}

    def divided(m, moved=None, d=None):
        d = d or amoeba('divide', m)
        lab.is_(
            'a division in whole rooms, and no stray is left',
            d['strays_left'] == 0 and not d['remarks'] and (moved is None or d['moved'] == moved),
            {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'gate_shut_ms')},
        )
        return d

    def clock(m):
        """The clock her cookies go by, and when that was by ours. Her kernel counts it in jiffies, and there are 1,000 in a second."""
        looks = []
        for _ in range(5):
            t = time.monotonic()
            it = inside(m, 'grep', '-m1', '^jiffies', '/proc/timer_list')
            looks.append((time.monotonic() - t, t, int(it.split()[1])))
        took, t, it = min(looks)
        return it, t + took / 2

    def turns(m):
        """When the minute in her cookies turns next, by our clock."""
        it, t = clock(m)
        return t + (60000 - it % 60000) / 1000

    def apart(m, other):
        """How many seconds the clock of the one is behind that of the other."""
        (it, t), (its, at) = clock(m), clock(other)
        return (its / 1000 - at) - (it / 1000 - t)

    def through(swarm, she, other, stops, goes_on, seconds=70, all_wait=False):
        """Has a member stand still for so many seconds while newcomers dial, 20 a second. What her rooms' newcomers and those of the others came to."""
        at = places()
        hers = {r for r, m in at.items() if m == she or all_wait}
        looks = []
        # Nobody new gets to the other one, if she had been left behind before this.
        shut = {r for r, m in at.items() if m == other} if apart(other, she) > 55 else set()
        for _ in range(5):
            t = time.time()
            it = inside(lab.outside, 'node', '-p', 'Date.now()')
            looks.append((time.time() - t, int(it) - (t + time.time()) * 500))
        ours = min(looks)[1]
        now = lambda: time.time() * 1000 + ours  # by the callers' clock
        calls = going('through', 20, seconds + 50, ROOMS, max(150, 2 * seconds + 20))
        time.sleep(10)
        still = now()
        stops()
        away = now()
        time.sleep(seconds)
        goes_on()
        on = now()
        behind = apart(she, other)
        say(
            f'she stood still for {(on - still) / 1000:.1f} s, was away {away - still:.0f} ms after the beginning '
            f'of it, and her clock is {behind:.1f} s behind the other\'s'
        )
        said = [json.loads(l) for l in calls.communicate()[0].splitlines()]
        lab.is_('all have dialed', len(said) == 20 * (seconds + 50), len(said))

        def fared(what, some, by, may_end=()):
            """Each of them has to be served, or to end otherwise where that may be, and be done by then."""
            late = sorted(round(it['over'] - by(it)) for it in some)
            not_ = [it for it in some if not it['served']]
            lab.is_(
                what,
                some and all(it['end'] in may_end for it in not_) and late[-1] <= 0,
                (
                    f"{len(some)}, not served {len(not_)} {dict(Counter(it['end'] for it in not_))}, the last "
                    f"{late[-1] if late else None} ms after they should have been, {sum(it > 0 for it in late)} "
                    f"too late"
                ),
            )
            for it in [it for it in some if it['over'] > by(it)][:4] + not_[:2] + not_[-2:]:
                say(
                    f"  dialed {(it['at'] - still) / 1000:.2f} s after she stood still, answered "
                    f"{it['answered'] - it['at'] if it.get('answered') else None} ms and over "
                    f"{it['over'] - it['at']} ms later: {it['end']}"
                )

        # If it was she who answered newcomers, whose SYN she got last hears nothing and dials again after a second. She
        # is still there while virtax writes her memory down, and that takes as long as the disk needs.
        if not all_wait:
            fared(
                'whoever wants a room of the others is served within two seconds, all the while, or after she is away',
                [it for it in said if it['room'] not in hers],
                lambda it: (max(it['at'], away) if it['at'] >= still else it['at']) + 2000,
            )
        mine = [it for it in said if it['room'] in hers]
        fared(
            'whoever wanted one of hers before is served',
            [it for it in mine if it['at'] < still - 1000 and it['room'] not in shut],
            lambda it: it['at'] + 1000,
        )
        if shut:
            fared(
                'and refused at once if it was one of the other, who had been left behind',
                [it for it in mine if it['at'] < still - 1000 and it['room'] in shut],
                lambda it: it['at'] + 1000,
                ['ECONNRESET'],
            )
        # The others answer them, and she cannot. After 30 seconds they are refused, or their kernel says their first
        # words again at ever longer intervals, of a minute at most. With the first machine gone nobody answers, and it
        # is their SYN that is said again: for the last time after 67 seconds, and after 136 their kernel gives up. Who
        # had been answered says their words again at intervals that double: the next time after she goes on is at the
        # latest when it has been as long again as since they dialed.
        gives_up = lambda it: all_wait and it['at'] + 67000 < on + 1000
        fared(
            (
                'whoever dialed for one of hers while she stood still is served or refused, a minute after she goes '
                'on at the latest'
            ),
            [it for it in mine if still - 1000 <= it['at'] < on and not gives_up(it)],
            lambda it: on + 65000,
            ['ECONNRESET'],
        )
        if any(map(gives_up, mine)):
            fared(
                'or their kernel had given up',
                [it for it in mine if it['at'] >= still - 1000 and gives_up(it)],
                lambda it: max(it['at'] + 140000, on + 65000, 2 * on - it['at'] + 1000),
                ['ETIMEDOUT', 'ECONNRESET'],
            )
        # Kernels count cookies by the minute. When hers is too far behind, no answer is good for her and for the
        # others.
        if behind > 55:
            fared(
                'her clock is too far behind, so whoever does after it is refused at once',
                after := [it for it in mine if it['at'] >= on],
                lambda it: it['at'] + (1000 if it['at'] > on + 1000 else 5000),
                ['ECONNRESET'],
            )
            lab.is_('and none of them got to her', not any(it['served'] for it in after))
        else:
            fared(
                'whoever does in the five seconds after it is served within five',
                [it for it in mine if on <= it['at'] < on + 5000],
                lambda it: it['at'] + 5000,
            )
            fared(
                'and from then on within one', [it for it in mine if it['at'] >= on + 5000], lambda it: it['at'] + 1000
            )
        if behind > 55:
            calls = {it['room']: it['served'] for it in words('many', 50)}
            lab.is_(
                'rooms that are new go to the other, and hers still have their players',
                {r for r, it in calls.items() if not it} - {None} == {int(r) for r in hers},
                calls,
            )
        whole(swarm, ', and nobody was cut off')
        # What a kernel says in vain it says again at ever longer intervals, of two minutes at most.
        until(max(1, 125 + (on - now()) / 1000), lambda: swarm.last['silence'] < 1000)
        lab.is_(
            'and all of them play again', swarm.last['silence'] < 1000, f'{(now() - on) / 1000:.0f} s after she went on'
        )

    def counters(m, what):
        return Counter(
            {
                name: int(it)
                for name, it in zip(
                    *(l.split() for l in inside(m, 'grep', '^TcpExt', '/proc/net/netstat').splitlines())
                )
                if what in name
            }
        )

    def counted(m, what):
        return counters(m, what).total()

    def refused(m):
        return counted(m, 'SyncookiesFailed')

    before = [inside(lab.mother, 'cat', f) for f in COOKIES]
    if what == 'words':
        why = amoeba('adopt', lab.mother, '--port', '9999', '--group-by', BY, check=False)
        lab.is_(
            'a port where nobody listens is refused',
            'nobody listens at port 9999' in str(why) and 'no family' in str(amoeba('family', lab.mother, check=False)),
            why,
        )
        why = amoeba('adopt', lab.mother, '--port', '8080', '--port', '9999', '--group-by', BY, check=False)
        lab.is_('nor one of two', 'nobody listens at port 9999' in str(why), why)
        lab.is_('and nothing is changed', [inside(lab.mother, 'cat', f) for f in COOKIES] == before)
        adopt()
        d = divided(lab.mother)['daughter']
        many = words('many', 60)
        lab.is_(
            '60 rooms of one caller each are served',
            all(it['served'] for it in many),
            f"{sum(it['served'] for it in many)}, the slowest after {max(it['ms'] for it in many)} ms",
        )
        hers = {m: len(lab.hers(m) & {it['port'] for it in many[1:]}) for m in lab.members()}
        lab.is_('who names no room gets to the first machine', 29999 in lab.hers(lab.mother))
        lab.is_('about half of them by each', min(hers.values()) >= 25, list(hers.values()))
        each = {it['way']: it for it in words('each')}
        one = 'asked=GET /room/one HTTP/1.1'
        for way in ('at once', 'in pieces', 'byte by byte'):
            lab.is_(
                f'said {way}',
                each[way]['first'] == one and each[way]['bytes'] == len(one) + 20001 and each[way]['end'] == 'closed',
                each[way],
            )
        it = each['silent at first']
        lab.is_('said after 4.5 s of silence', it['first'] == one and it['end'] == 'closed' and it['ms'] < 6000, it)
        it = each['much at once']
        lab.is_(
            'said with much behind it', it['first'].startswith('asked=GET /room/one yyy') and it['end'] == 'closed', it
        )
        it = each['ends with the name']
        lab.is_('the last word is the name', it['first'] == 'asked=GET /room/one' and it['end'] == 'closed', it)
        it = each['no room']
        lab.is_('who names no room is served', it['first'] == 'asked=POST /else HTTP/1.1' and it['end'] == 'closed', it)
        again = {it['way']: it['again'] for it in each.values() if it.get('again')} | {
            'a room each': max(it['again'] for it in many[1:])
        }
        lab.is_(
            'whoever has a caller knows how long the way is, by her own clock',
            max(again.values()) <= 400,
            f'what gets lost is said again after {again} ms',
        )
        it = each['no word']
        lab.is_('who hangs up without a word is refused', it['bytes'] == 0 and it['ms'] < 5000, it)
        it = each['never finished']
        lab.is_(
            'who never finishes is refused after half a minute',
            it['bytes'] == 0 and it['end'] == 'ECONNRESET' and 28000 < it['ms'] < 40000,
            it,
        )
        it = each['again']
        lab.is_('20 times from one port', it['served'] == it['of'] == 20, it)
        sh('sudo', 'amoeba', 'retire', d, '--drain')
        amoeba('retire', lab.mother)
        lab.is_('let go of, she is as before', [inside(lab.mother, 'cat', f) for f in COOKIES] == before, before)
        many = words('many', 5)
        lab.is_('and serves', all(it['served'] for it in many))
    if what == 'grow':
        # Who was there before anybody was asked. Their rooms are others, so that everybody can tell.
        old = Swarm(lab, 32, '--first', '100')
        old.all_there()
        adopt()
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        whole(first)
        # They come all the while: 40 a second.
        second = Swarm(lab, 480, '--ramp', '40', '--seats', str(SEATS + 480 // ROOMS))
        shut = []
        while len(members := lab.members()) < 8:
            for m in members:
                shut.append(divided(m)['gate_shut_ms'])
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
        whole(old, ' of those who were there before')
        lab.is_(
            'newcomers waited at a gate, and not for long',
            200 < second.last['dial'] < 2000,
            f"{second.last['dial']} ms at most",
        )
        at = places(rooms=range(ROOMS))
        lab.is_('each machine has some', len(set(at.values())) == 8, list(lab.spread().values()))
        lab.is_(
            'the first machine has whom nobody asked',
            set(places(rooms=range(100, 100 + ROOMS)).values()) == {lab.mother},
        )
        print(sh('sudo', 'amoeba', 'family', lab.mother), end='')
        she = next(m for m in at.values() if m != lab.mother)
        hers = [r for r in at if at[r] == she]
        leaving = subprocess.Popen(
            ['sudo', 'amoeba', 'retire', she, '--drain'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
        )
        time.sleep(1.5)
        third = Swarm(lab, 80, '--seats', str(SEATS + 480 // ROOMS + 5))
        third.all_there()
        whole(third, ' while a daughter is leaving: newcomers still find theirs with her')
        lab.is_('her rooms are with her', [places(rooms=range(ROOMS))[r] for r in hers] == [she] * len(hers))
        # All of them first: whoever is left sees the others go.
        for swarm in (first, second, third):
            lab.is_('nobody was lost', swarm.well(), swarm.last)
        for swarm in (first, second, third):
            swarm.leave()
        lab.is_(
            'she goes when her rooms are empty',
            until(10, lambda: she not in lab.members()),
            leaving.communicate(timeout=10)[0].strip(),
        )
        last = Swarm(lab, 160)
        last.all_there()
        whole(last, ' in the seven who are left')
        at = places(rooms=range(ROOMS))
        lab.is_('her rooms are others\'', she not in at.values())
        last.leave()
        lab.is_('who was there before still is', old.well(), old.last)
    if what == 'trouble':
        made = lambda: [
            m['id']
            for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']
        ]
        adopt()
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        coming = Swarm(lab, 160, '--ramp', '40', '--seats', str(SEATS + 10))
        time.sleep(0.5)
        it = at_the_gate(lab.mother)
        lab.gone(until_made(it, made)[0])
        why = it.communicate()[0].strip()
        lab.is_('without a daughter the division is called off', 'called off' in why, why)
        coming.all_there()
        whole(coming, ', with those who came meanwhile')
        lab.is_('the mother has them all', set(places().values()) == {lab.mother}, coming.last['dial'])
        more = Swarm(lab, 160, '--ramp', '40', '--seats', str(SEATS + 20))
        time.sleep(0.5)
        it = at_the_gate(lab.mother)
        killed(lab)
        say('whoever asked was told:', it.communicate()[0].strip())
        more.all_there()
        whole(more, ' after the daemon was killed at the gate')
        places()
        time.sleep(2)
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
        d = divided(lab.mother)['daughter'] if len(lab.members()) == 1 else lab.members()[1]
        whole(more, ' in two machines')
        at = places()
        hers = [r for r in at if at[r] == d]
        killed(lab)
        again = Swarm(lab, 80)
        again.all_there()
        whole(again, ': newcomers after another death of the daemon')
        lab.is_('every room is where it was', places() == at)
        again.leave()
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
    if what == 'flood':
        adopt()
        divided(lab.mother)
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        whole(first)
        name = next(
            l['ifname']
            for l in json.loads(sh('ip', '-j', 'link'))
            if l['ifindex'] == lab.family()['family']['members'][0]['tap']
        )
        counts = lambda: lab.family()['counts']
        was, entries, t = counts(), lab.entries(), time.monotonic()
        said = sh('sudo', 'rig/flood', name, lab.address, '8080', '300000').strip()
        coming = Swarm(lab, 160, '--seats', str(SEATS + 10))
        coming.all_there()
        now = counts()
        lab.is_(
            'every one of them was heard',
            now['dialed'] - was['dialed'] >= 300000,
            f"{said}; {now['dialed'] - was['dialed']} dialed",
        )
        lab.is_(
            'none is written down',
            lab.entries() == entries + 160 and now['no_room'] == was['no_room'],
            f'{entries} entries before, {lab.entries()} now, 160 of them players who came since',
        )
        whole(first)
        whole(coming, ', with those who came since')
        mothers = lambda m: next(
            l.split()[at]
            for l in [inside(m, 'grep', '^TcpExt', '/proc/net/netstat').splitlines()]
            for at in [l[0].split().index('SyncookiesSent')]
            for l in [l[1]]
        )
        say('cookies made by each member:', [mothers(m) for m in lab.members()])
    if what == 'lossy':
        adopt()
        divided(lab.mother)
        poor = [lossy(m['tap'], 5) for m in lab.family()['family']['members']] + [
            slowed(tap_at(address(lab.outside)), 100)
        ]
        first = Swarm(lab, ROOMS * SEATS)
        coming = Swarm(lab, 160, '--ramp', '4', '--seats', str(SEATS + 10))
        steady = subprocess.Popen(
            [
                'vx',
                'machine',
                'exec',
                lab.outside,
                '--',
                'node',
                '/words.mjs',
                lab.address,
                '8080',
                'steady',
                '50',
                '40',
                '7000',
            ],
            stdout=subprocess.PIPE,
            text=True,
        )
        time.sleep(15)
        divided(lab.mother)
        sum_ = json.loads(steady.communicate()[0])
        lab.is_('every call was served', sum_['served'] == sum_['calls'] > 1900, sum_)
        first.all_there()
        coming.all_there()
        whole(first)
        whole(coming, ', with those who came meanwhile')
        places()
    if what == 'hard':

        def signal(m, name, what):
            inside(
                m,
                'sh',
                '-c',
                f'for p in /proc/[0-9]*; do [ "$(cat $p/comm)" != {name} ] || kill -{what} ${{p#/proc/}}; done',
            )

        # Her kernel resets what the program has closed and callers have not all heard, beyond so many or so much. That
        # would be no fault of ours.
        inside(
            lab.mother,
            'sh',
            '-c',
            'echo 65536 > /proc/sys/net/ipv4/tcp_max_orphans; echo 40000 50000 60000 > /proc/sys/net/ipv4/tcp_mem',
        )

        # What the program can do alone, when it has stood still for a while and so many come at once.
        def busy(members):
            [signal(m, 'asks', 'STOP') for m in members]
            them = going('busy', 4600)
            time.sleep(8)
            [signal(m, 'asks', 'CONT') for m in members]
            return {it['way']: it for it in map(json.loads, them.communicate()[0].splitlines())}

        alone = busy([lab.mother])['at once']
        # Whoever is answered before newcomers are asked, and speaks after it, is neither here nor there. Nor is whoever
        # has said half of it when nobody asks any more.
        steady = going('steady', 400, 14)
        time.sleep(1)
        for _ in range(8):
            adopt()
            time.sleep(0.5)
            amoeba('retire', lab.mother)
            time.sleep(0.3)
        sums(steady, 15000)
        adopt()
        [divided(lab.mother) for _ in range(2)]
        count = lambda name: lab.family()['counts'].get(name)
        never = going('never', 2300, 15)
        time.sleep(5)
        steady = going('steady', 50, 6)
        sums(steady, 5000)
        lab.is_(
            'who never came to the point made way',
            (count('turned_away') or 0) > 0,
            [count('turned_away'), never.communicate()[0].strip()],
        )
        them = busy(lab.members())
        lab.is_(
            'a program that was busy serves who was told to wait', them['slowly']['end'] == 'closed', them['slowly']
        )
        lab.is_(
            'and of many at once hardly fewer than it does alone',
            them['at once']['served'] > 0.9 * alone['served'],
            {'alone': alone, 'now': them['at once']},
        )
        lab.is_('no packet was damaged', count('damaged') == 0)
    if what == 'before':
        gone = lambda: len(
            {
                tuple(l.split()[1:3])
                for l in inside(
                    lab.mother,
                    'sh',
                    '-c',
                    'for p in /proc/[0-9]*; do [ "$(cat $p/comm)" != asks ] || cat $p/net/tcp; done | sort -u',
                ).splitlines()
                if ':' in l and l.split()[3] == '06'
            }
        )
        come = lambda *w: sums(going('steady', *w), 1000)
        made = come(50, 2, 0, 12000)
        start = time.monotonic()
        made += come(400, 4, 0, 14000)
        lab.is_('she remembers every call that was made', (many := gone()) == made == 1700, f'{many} of {made}')
        # Some come while she is made to forget them. Whoever is not heard then dials again after a second.
        # Their calls are over in a few milliseconds. If just one was open when she is looked at, she would have one
        # group, and one is not divided. So somebody stays in each of two rooms.
        adopt()
        two = Swarm(lab, 2, '--rooms', '2')
        two.all_there()
        them = going('steady', 200, 5, 0, 14000)
        time.sleep(1)
        d = divided(lab.mother, 1)
        sums(them, 2500)
        say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']))
        lab.is_('she remembers them no more', (many := gone()) == 0, many)
        come(50, 2, 0, 12000)
        time.sleep(max(0, start + 58 - time.monotonic()))
        come(180, 8.5, 0, 14000)
        whole(two)
    if what == 'silent':
        adopt()
        d, _ = [divided(lab.mother)['daughter'] for _ in range(2)]
        silence(d, True)
        steady = going('steady', 50, 8, 0, 12000)
        time.sleep(2)
        divided(lab.mother)
        sums(steady, 3500)
        # From the same ports, and some of the connections they had before were hers. She cannot say that they are over.
        sums(going('steady', 50, 8, 0, 12000), 3500)
        silence(d, False)
        time.sleep(6)
        sums(going('steady', 50, 8, 0, 12000), 3500)
    if what == 'isolate':
        adopt()
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        whole(first)
        there = set(lab.hers(lab.mother))
        # A room of one seat, as this swarm sees it. It is room 5, where 20 others are.
        one = Swarm(lab, 1, '--first', '5', '--rooms', '1')
        one.all_there()
        (port,) = set(lab.hers(lab.mother)) - there
        it = amoeba('isolate', lab.mother, '--caller', f'{address(lab.outside)}:{port}')
        lab.is_(
            'one caller is moved',
            it['moved'] == 1 and it['strays_left'] == 0 and lab.hers(it['daughter']) == {port},
            {k: it[k] for k in ('moved', 'stayed', 'strays_left', 'remarks')},
        )
        time.sleep(2.5)
        lab.is_('they play on', one.well(), one.last)
        whole(first)
        more = Swarm(lab, 160, '--seats', str(SEATS + 10))
        more.all_there()
        whole(more, ', newcomers included')
        lab.is_('nobody comes to the one who is isolated', lab.hers(it['daughter']) == {port})
        d = divided(lab.mother)
        whole(first)
        whole(more, ' after a division')
        lab.is_('and still not', lab.hers(it['daughter']) == {port} and d['moved'] == 240)
    if what == 'late':

        def late(at=None):
            """Divides while they come, so that the minute turns for her so long after the beginning, or else not meanwhile. When it turned for the daughter, counted from the opening, how far her clock is behind, and how long after the beginning the gate was opened."""
            looks, old = [], counters(lab.outside, 'PAWS')
            for _ in range(5):
                t = time.time()
                it = inside(lab.outside, 'node', '-p', 'Date.now()')
                looks.append((time.time() - t, int(it) / 1000 - (t + time.time()) / 2))
            left = turns(lab.mother) - time.monotonic()
            time.sleep((left - at) % 60 if at else left + 1 if left < 10 else 0)
            begun = time.time()
            steady = going('steady', 200, 8)
            time.sleep(1)
            d = divided(lab.mother)
            opened = time.time() - sum(ms for step, ms in d['steps'] if step in ('told', 'reap', 'release')) / 1000
            turned = (turns(d['daughter']) - time.monotonic() + time.time() - opened) % 60
            it = json.loads(steady.communicate()[0])
            lab.is_(
                'every call was served',
                it['served'] == it['calls'] == 1600,
                {k: it[k] for k in ('calls', 'served', 'p50', 'p99', 'slowest', 'failed')},
            )
            gate = d['gate_shut_ms']
            # What a daughter says before her clock has passed what a caller was told is older than that, and thrown
            # away: they hear nothing until she says it again.
            old, lasted = counters(lab.outside, 'PAWS') - old, opened - begun
            behind = ((turns(d['daughter']) - turns(lab.mother) + 30) % 60 - 30) * 1000
            opened = (opened + min(looks)[1]) * 1000
            # A SYN whose answer comes when the mother is no longer the one who answers has to be said again, after a
            # second.
            again = [answered - dialed for dialed, answered, _ in it['late'] if answered - dialed > 900]
            once = [it for it in it['late'] if it[1] - it[0] <= 900]
            after, over = (
                sorted(round(served - opened) for *_, served in once),
                sorted(round(served - max(opened, answered + behind)) for _, answered, served in once),
            )
            say(
                f"{len(once)} calls took over 150 ms, the gate was shut for {gate:.0f}, and her clock is "
                f"{behind:.0f} behind. They were served so long after the opening: "
                f"{after[:: max(1, len(after) // 10)]} ms, and so long after they could be: "
                f"{over[:: max(1, len(over) // 10)]}. {len(again)} more had to dial again. Their program was "
                f"{it['behind']} ms behind itself at most"
            )
            lab.is_('there were some who had to wait', len(once) > 20)
            lab.is_(
                'nobody was told anything older than what they had heard',
                not old,
                f'{old.total()} packets {dict(old) or ""}'.strip(),
            )
            lab.is_(
                (
                    'whoever waited is served as soon as the gate is open and her clock has passed the moment when '
                    'they were answered'
                ),
                over[-1] < gate / 2,
                f'the last {over[-1]} ms after it',
            )
            return d, turned * 1000, behind, lasted

        used_once(lab.outside)
        adopt()
        two = Swarm(lab, 4, '--rooms', '4')
        two.all_there()
        d, _, behind, lasted = late()
        whole(two)
        took = [lasted]
        # Who dialed behind the gate has the mother's word. When the minute turned for her in that time, the daughter
        # does not believe it before it has turned for her too. That is so for as long as her clock is behind, 150 to
        # 450 ms, and when a gate opens is not known better than that. So a division that misses it is made again. The
        # middle of that time is aimed at, by how long the divisions before it took until their gate was open.
        for _ in range(5):
            # Without her the first machine answers again.
            two.leave()
            say(amoeba('retire', d['daughter'], '--drain'))
            two = Swarm(lab, 4, '--rooms', '4')
            two.all_there()
            d, turned, behind, lasted = late(sorted(took)[len(took) // 2] - behind / 2000)
            whole(two)
            took.append(lasted)
            say(
                f'the minute turned for the daughter {turned:.0f} ms after the opening, and for the mother '
                f'{behind:.0f} before that'
            )
            if hit := turned < min(behind, d['gate_shut_ms']):
                break
        lab.is_(
            'the minute turned for the mother while the gate was shut, and for the daughter after it',
            hit,
            f'{turned:.0f} ms after it',
        )
    if what == 'turn':
        adopt()
        hers = [divided(lab.mother)['daughter'] for _ in range(2)]
        tap = {it['machine']: it['tap'] for it in lab.family()['family']['members']}
        due = turns(lab.mother)
        due += 60 * (due - time.monotonic() < 5)
        time.sleep(due - time.monotonic() - 3)
        due = turns(lab.mother)
        behind = {m: turns(m) - due for m in hers}
        lab.is_(
            'the minute turns for her first',
            min(behind.values()) > 0.03,
            {m: f'{it * 1000:.0f} ms later' for m, it in behind.items()},
        )
        was = {m: refused(m) for m in hers}
        # The daemon puts it right in its next round, so this is said again until the minute has turned for her.
        octets = lambda taps: [str(b) for it in taps for b in it.to_bytes(4, 'little')]
        order = octets(([tap[m] for m in [lab.mother, *hers]] + [0] * 32)[:32])
        steady = going('steady', 400, 5)
        time.sleep(max(0, due - time.monotonic() - 0.15))
        while time.monotonic() < due + min(behind.values()):
            sh(
                'sudo',
                'bpftool',
                'map',
                'update',
                'pinned',
                '/sys/fs/bpf/amoeba/HEARING',
                'key',
                *octets([tap[lab.mother]]),
                'value',
                *order,
            )
        sums(steady, 3500)
        it = {m: refused(m) - was[m] for m in hers}
        lab.is_('and they did refuse some at first', max(it.values()) > 0, it)
    if what == 'paused':
        # An owner may do that. virtax 0.1.25 leaves the pause out of a machine's own clock, and before that it was left
        # in.
        adopt()
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        whole(first)
        d = divided(lab.mother)['daughter']
        whole(first)
        for who, she in ('a daughter', d), ('the first machine', lab.mother):
            # Both commands return before it is done.
            def stops():
                vx('machine', 'pause', she)
                vx('machine', 'wait', she, 'paused')

            def goes_on():
                vx('machine', 'resume', she)
                vx('machine', 'wait', she, 'running')

            say(f'{who} stands still')
            through(first, she, lab.mother if she == d else d, stops, goes_on)
    if what == 'hibernated':
        adopt()
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        whole(first)
        d = divided(lab.mother)['daughter']
        whole(first)
        for who, she in ('a daughter', d), ('the first machine', lab.mother):

            def stops():
                vx('machine', 'hibernate', she)
                vx('machine', 'wait', she, 'hibernated')

            def goes_on():
                vx('machine', 'wake', she)
                vx('machine', 'wait', she, 'running')

            say(f'{who} hibernates')
            through(first, she, lab.mother if she == d else d, stops, goes_on, SLEEP, all_wait=she == lab.mother)
            lab.is_('she is still a member', set(lab.members()) == {lab.mother, d}, lab.members())
    if what == 'often':
        # The first machine keeps four rooms for good, and the older daughter gets the one that is left. It is a large
        # one, because new rooms go to whoever has the fewest players, and these have to come to the first machine.
        adopt(*(w for room in range(4) for w in ('--pin-name', str(room))))
        stay = Swarm(lab, 4 * SEATS, '--rooms', '4')
        stay.all_there()
        elder = Swarm(lab, 100, '--rooms', '1', '--first', '50')
        elder.all_there()
        gates, refused_ = [], 0
        behind = lambda: say(
            f"the first machine's clock is {apart(lab.mother, old) * 1000:.0f} ms behind the older daughter's"
        )

        def disk_is_slow(d):
            """This is about clocks. A division that is refused because the disk is slow just now is asked for again."""
            global refused_
            if not isinstance(d, str):
                return False
            refused_ += 1
            say(d.strip()[-300:])
            time.sleep(10)
            return refused_ <= 30 and 'the disk is too slow' in d or sys.exit(d)

        while disk_is_slow(d := amoeba('divide', lab.mother, check=False)):
            pass
        old = divided(lab.mother, 100, d)['daughter']
        whole(stay)
        whole(elder)
        behind()
        for n in range(50):
            # They are in rooms of their own. Some go with her daughter, and she is gone when they have left.
            some = Swarm(lab, 16, '--rooms', '16', '--first', str(100 + 16 * n))
            some.all_there()
            while (
                (calls := going('steady', 100, 4))
                and time.sleep(1)
                or disk_is_slow(d := amoeba('divide', lab.mother, check=False))
            ):
                sums(calls, 3000)
            divided(lab.mother, d=d)
            gates.append(d['gate_shut_ms'])
            sums(calls, 3000)
            whole(some)
            some.leave()
            sh('sudo', 'amoeba', 'retire', d['daughter'], '--drain')
        whole(stay)
        whole(elder)
        lab.is_('the older daughter has stayed', set(lab.members()) == {lab.mother, old}, lab.members())
        behind()
        say(
            f'50 divisions, and {refused_} refused because of the disk, gate p50 {sorted(gates)[25]:.0f} ms, '
            f'worst {max(gates):.0f}'
        )
    if what == 'minutes':
        adopt()
        first = Swarm(lab, ROOMS * SEATS)
        first.all_there()
        whole(first)
        start, FOR = time.time(), 370
        # 740 players who come one after the other and stay, and 100 calls a second to a server at the other port.
        coming = Swarm(lab, FOR * 2, '--ramp', '2')
        steady = subprocess.Popen(
            [
                'vx',
                'machine',
                'exec',
                lab.outside,
                '--',
                'node',
                '/words.mjs',
                lab.address,
                '8080',
                'steady',
                '100',
                str(FOR),
            ],
            stdout=subprocess.PIPE,
            text=True,
        )
        for nth, due in ((0, 60), (0, 150), (1, 240)):
            time.sleep(max(0, start + due - time.time()))
            divided(lab.members()[nth])
            lab.is_(
                'nobody was lost so far', first.well() and coming.last['lost'] == coming.last['wrong'] == 0, coming.last
            )
        sum_ = json.loads(steady.communicate()[0])
        say(f'{int(time.time() // 60) - int(start // 60)} changes of the minute by this server\'s clock')
        lab.is_('every call was served', sum_['served'] == sum_['calls'] > 35000, sum_)
        coming.all_there()
        time.sleep(2.5)
        lab.is_(
            'nobody was lost',
            first.well() and coming.last['lost'] == coming.last['wrong'] == 0 and coming.last['players'] == FOR * 2,
            [first.last, coming.last],
        )
        at = places()
        lab.is_('each of the four has some', len(set(at.values())) == 4, list(lab.spread().values()))
sys.exit(lab.end())
