#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests a single room whose players all stay in the same world when its machine divides. The program does that, not
Amoeba: demo/arena/one-world.js. The swarm detects when two players get different worlds in the same tick (`disagree`).
  . ~/virtax-one/env; bash deploy/install.sh; python3 e2e/one_world.py WHAT
  grow [PLAYERS [MACHINES [APART]]]     (2000, 8, 0) divides until there are MACHINES machines, with APART seconds
                                        between two divisions. virtax needs longer for a point soon after another, so
                                        times are compared with APART 20
  late [PLAYERS [MACHINES [APART]]]     the same, but the dividing machine's world resumes only when the division is
                                        over, not right after the capture
  trouble                               the connection between two halves breaks for some seconds, then a daughter dies,
                                        and another one is retired
"""

import statistics, sys, time
from lab import *

what = sys.argv[1]
PLAYERS, MACHINES, APART = (
    (int(it) for it in (sys.argv[2:] + ['2000', '8', '0'][len(sys.argv) - 2 :]))
    if what in ('grow', 'late')
    else (400, 3, 0)
)
if what not in ('grow', 'late', 'trouble'):
    sys.exit(f'no such test: {what}')


def world(m):
    return json.loads(inside(m, 'wget', '-qO-', 'http://127.0.0.1:7000/world'))


def until(what, sees, wait=15):
    t = time.monotonic()
    while not (it := sees()):
        if time.monotonic() - t > wait:
            return False
        time.sleep(0.1)
    return it


with Arena('one-world-' + what, one_world=True, late=what == 'late') as lab:
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--port', '7000'))
    swarm = Swarm(lab, PLAYERS, '--world', '--ramp', 400)
    swarm.all_there()
    time.sleep(3)
    inside_all = lambda: {m: world(m) for m in lab.members()}

    def look(seconds):
        now = len(swarm.said)
        while len(swarm.said) < now + seconds:
            time.sleep(0.05)
        return swarm.said[now:]

    def one(what, lost=0, gone=0):
        """Checks that all players are in one world, and that exactly as many as expected are lost and reported gone."""
        s = swarm.last
        lab.is_(
            what,
            s['disagree'] == s['wrong'] == 0 and (s['lost'], s['gone']) == (lost, gone),
            {k: s[k] for k in ('players', 'lost', 'wrong', 'disagree', 'gone')},
        )

    def rate(seconds=10):
        before, t = inside_all(), time.monotonic()
        said = look(seconds)
        after, t = inside_all(), time.monotonic() - t
        sent = sum(after[m]['said'] - before[m]['said'] for m in before) / t
        out = [it['half'] for it in after.values() if not it['linked']]
        ticks = statistics.median(it['rate'] for it in said)
        say(
            f"machines: {len(after)}, ticks a second: {ticks:.1f}, the longest silence: "
            f"{max(it['silence'] for it in said)} ms, between the halves: {sent / 1e6:.2f} MB a second, players "
            f"in each: {[it['mine'] for it in after.values()]}"
        )
        lab.is_(
            'every half is in, and every tile has an owner who is there',
            not out and all(sorted(it['owners']) == sorted(x['half'] for x in after.values()) for it in after.values()),
            {it['half']: it['owners'] for it in after.values()},
        )
        return ticks

    alone = rate()
    one('one machine, one world')
    while len(members := lab.members()) < MACHINES:
        for m in members[: MACHINES - len(members)]:
            time.sleep(APART)
            first = len(swarm.said)
            d = amoeba('divide', m)
            joined = until('she is in', lambda: (it := world(d['daughter']))['linked'] and it)
            said = swarm.said[first:] + look(3)
            # Each player's longest wait for a new tick, grouped by the machine that has the player now.
            waits, hers = {}, lab.hers(d['daughter'])
            [waits.update({port: max(ms, waits.get(port, 0))}) for it in said for port, ms in it.get('waited', [])]
            longest = lambda ports: (lambda v: f'p50 {v[len(v) // 2]} ms, worst {v[-1]}' if v else 'nobody')(
                sorted(waits.get(port, 0) for port in ports)
            )
            there = lab.hers(m)
            others = set().union(*(lab.hers(it) for it in lab.members() if it not in (m, d['daughter'])))
            say(
                (
                    f"{d['stayed']} stay ({longest(there)}) and {d['moved']} go ({longest(hers)}), the others "
                    f"({longest(others)}), gate {d['gate_shut_ms']:.0f} ms, "
                )
                + ('the whole world was sent' if world(lab.mother)['wholes'] else 'the changes were enough')
            )
            say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']))
            lab.is_(
                'she plays in the same world',
                bool(joined),
                joined and {k: joined[k] for k in ('half', 'mine', 'many', 'owners')},
            )
        look(2)
        one(f'{len(lab.members())} machines, one world')
        last = rate()
        one('still')
    if what != 'trouble':
        lab.is_(
            *(
                ('the world is faster than in one machine', last > 1.2 * alone)
                if alone < 25
                else ('one machine was fast enough for so few, and they still are', last > 28)
            ),
            f'{alone:.1f} and {last:.1f} ticks a second',
        )
        say(f'the longest any player heard nothing: {swarm.longest} ms')
        swarm.leave()
    if what == 'trouble':
        her, other = lab.members()[1:]
        there = inside(her, 'cat', '/run/amoeba/born')
        there = json.loads(there)['first']
        before = world(lab.mother)
        # With this address on `lo`, the daughter's packets to the first machine go to the daughter itself.
        inside(her, 'ip', 'addr', 'add', f'{there}/32', 'dev', 'lo')
        time.sleep(4)
        apart = world(her)
        first = world(lab.mother)
        inside(her, 'ip', 'addr', 'del', f'{there}/32', 'dev', 'lo')
        lab.is_(
            'the call between them broke, and both played on',
            not apart['linked'] and first['tick'] > apart['tick'] + 30,
            [apart['tick'], first['tick']],
        )
        lab.is_('her players only stood still for the others', first['many'] == PLAYERS, first['many'])
        lab.is_('she comes back', bool(until('she is in', lambda: world(her)['linked'])))
        time.sleep(3)
        one('one world again, and nobody was called gone')
        lab.is_(
            'the changes since were enough',
            world(lab.mother)['wholes'] == before['wholes'],
            [before['wholes'], world(lab.mother)['wholes']],
        )
        hers, half = world(her)['mine'], world(her)['half']
        lab.gone(her)
        lab.is_(
            'a daughter dies: her tiles go to the others',
            bool(until('she is out', lambda: half not in world(lab.mother)['owners'], 20)),
            world(lab.mother)['owners'],
        )
        time.sleep(3)
        one('her players are lost, and nobody else', hers, hers)
        rate(5)
        swarm.leave()
        lab.is_(
            'all have left',
            bool(until('nobody is there', lambda: world(lab.mother)['many'] == 0)),
            world(lab.mother)['many'],
        )
        before = world(lab.mother)
        say(amoeba('retire', other))
        after = until('she is out', lambda: (it := world(lab.mother))['owners'] == [0] and it, 20)
        lab.is_(
            'one retires: nothing of the world is lost',
            bool(after) and (after['tiles'], after['score'], after['open']) == (before['tiles'], before['score'], 0),
            [before['score'], after and after['score']],
        )
        last = Swarm(lab, 50, '--world')
        last.all_there()
        time.sleep(2)
        lab.is_(
            'it goes on in the first machine',
            last.last['disagree'] == last.last['lost'] == last.last['gone'] == 0 and world(lab.mother)['many'] == 50,
            last.last,
        )
        last.leave()
sys.exit(lab.end())
