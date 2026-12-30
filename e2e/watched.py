#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests one room that thousands watch. Its players stay with the first machine, and each division moves half of a
machine's watchers to a daughter. The daughter's arena watches the first machine's game as a single caller, and passes
on what it gets.
  . ~/virtax-one/env; bash deploy/install.sh; python3 e2e/watched.py [PLAYERS [WATCHERS [DAUGHTERS]]]     (50, 2000, 3)
The swarm compares what each watcher receives with what the players themselves receive in the same tick."""

import statistics, sys, time
from lab import *

PLAYERS, WATCHERS, DAUGHTERS = (int(it) for it in (sys.argv[1:] + ['50', '2000', '3'][len(sys.argv) - 1 :]))
LONGEST = 5000  # ms that a watcher may receive nothing while its machine connects to the first one


def ends(m, port, column=1):
    """The number of this machine's connections at its own port `port` (column 1) or to another machine's (column 2)."""
    return sum(
        w[3] == '01' and w[column].endswith(f':{port:04X}') and not w[1].startswith('0100007F')
        for w in map(str.split, inside(m, 'cat', '/proc/net/tcp').splitlines())
    )


with Arena('watched', watched=True) as lab:
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--pin', '7000', '--port', '7100'))
    swarm = Swarm(lab, PLAYERS, '--watchers', WATCHERS, '--watch-at', 7100, '--ramp', 400)
    seen = []

    def look(seconds, since=None):
        """Waits for `seconds` more reports of the swarm, one a second. Returns those, or all from index `since` on."""
        now = len(swarm.said)
        while len(swarm.said) < now + seconds:
            time.sleep(0.05)
        return swarm.said[now if since is None else since :]

    def rates(said):
        return ' and '.join(
            f"{statistics.median(it['rate'] for it in who):.1f} a second for {name}"
            for name, who in (('players', said), ('watchers', [it['watchers'] for it in said]))
        )

    swarm.all_there()
    t = time.monotonic()
    while swarm.last['watchers']['here'] < WATCHERS and time.monotonic() - t < 90:
        time.sleep(0.2)
    lab.is_(
        f'{PLAYERS} players and {WATCHERS} watchers are there',
        swarm.last['watchers']['here'] == WATCHERS,
        {k: swarm.last['watchers'][k] for k in ('here', 'lost', 'why')},
    )
    look(3)
    before = look(10)
    say(
        f'one machine: ticks {rates(before)}, a watcher '
        f'{statistics.median(it["watchers"]["behind_p50"] for it in before)} ms behind (p50)'
    )
    for nth in range(DAUGHTERS):
        most = max(lab.members(), key=lambda m: ends(m, 7100))
        wrong = swarm.last['watchers']['wrong_ticks']
        first = len(swarm.said)
        # A silence may have ended before this call returns, so the reports are read from `first` on.
        d = amoeba('divide', most)
        said = look(8, first)
        w = said[-1]['watchers']
        silence = max(it['watchers']['silence'] for it in said)
        wrong = w['wrong_ticks'] - wrong
        say(
            f"division {nth + 1}: {d['moved']} went from "
            f"{'the first machine' if most == lab.mother else 'a daughter'}, gate {d['gate_shut_ms']:.0f} ms, the "
            f"longest a watcher heard nothing {silence} ms and a player {max(it['silence'] for it in said)}, "
            f"ticks in which some watcher was told of another game: {wrong}"
        )
        lab.is_(
            'nobody is lost, or announced as gone',
            swarm.well() and w['lost'] == w['back'] == swarm.last['gone'] == 0,
            {**{k: swarm.last[k] for k in ('lost', 'wrong', 'gone')}, **{k: w[k] for k in ('lost', 'back', 'why')}},
        )
        lab.is_(f'every watcher hears again within {LONGEST} ms', silence < LONGEST, silence)
        lab.is_('a daughter plays on by herself for two ticks at most', wrong <= 2, wrong)
    after = look(10)
    say(
        f'{DAUGHTERS + 1} machines: ticks {rates(after)}, a watcher '
        f'{statistics.median(it["watchers"]["behind_p50"] for it in after)} ms behind (p50)'
    )
    daughters = lab.members()[1:]
    calls = [ends(d, 7100, 2) for d in daughters]
    lab.is_(
        'all players are in the first machine',
        [ends(m, 7000) for m in lab.members()] == [PLAYERS] + [0] * DAUGHTERS,
        [ends(m, 7000) for m in lab.members()],
    )
    lab.is_('and each daughter calls her once', calls == [1] * DAUGHTERS, calls)
    say(f'watchers in each: {[ends(m, 7100) - (DAUGHTERS if m == lab.mother else 0) for m in lab.members()]}')
    lab.is_(
        'all are told of every tick now',
        all(
            statistics.median(rate) > 0.97 * after[-1]['wants']
            for rate in ([it['rate'] for it in after], [it['watchers']['rate'] for it in after])
        ),
        [round(min(it['rate'], it['watchers']['rate']), 1) for it in after],
    )
    swarm.leave()
sys.exit(lab.end())
