#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""The demo, from nothing to eight machines and back to nothing: an arena with one thread, a swarm of players, and a
daemon that divides the arena whenever it is too busy.
  python3 demo/demo.py [PLAYERS [ROOMS [SECONDS]]]     SECONDS: how long to go on once there are eight
With several rooms each is at a port of its own and a group of its own. With one all players are in it, and it is halved.
With ?player=PORT behind its address the page joins as one more player, the red grain, when the arena answers at that
port of the host the page came from. From outside the arena is at port 30000 of this server."""

import json, os, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'e2e'))
from lab import Arena, Swarm, amoeba, say

players = int(sys.argv[1]) if len(sys.argv) > 1 else 2000
ROOMS = int(sys.argv[2]) if len(sys.argv) > 2 else 16
seconds = int(sys.argv[3]) if len(sys.argv) > 3 else 30
MOST, OUTSIDE = 8, 30000


def rate(swarm, seconds):
    """Ticks a second over so long: from one second to the next it goes up and down."""
    seen = []
    for _ in range(seconds):
        time.sleep(1)
        seen.append(swarm.last['rate'])
    return round(sum(seen) / len(seen), 1)


with Arena('demo', ROOMS) as demo:
    demo.public(OUTSIDE)
    say(f'a player from outside dials port {OUTSIDE} of this server')
    swarm = Swarm(demo, players, heard=True)
    say(f'{players} players are there: {json.dumps(swarm.all_there())}')
    alone = rate(swarm, 10)
    swarm.more = {'alone': alone}
    say(f"one machine makes {alone} ticks a second, and should make {swarm.last['wants']}")
    # Above half a processor: 2,000 players are then too many for four machines, and eight have a third of one to do
    # each.
    say(amoeba('adopt', demo.mother, *(['--port', '7000'] if ROOMS == 1 else ['--group', f'7000-{6999 + ROOMS}'])))
    time.sleep(int(os.environ.get('FILM', 0)))  # whoever films the page wants to see the first machine for longer
    say(amoeba('watch', demo.mother, '--above', '50', '--below', '10', '--for', '5', '--at-most', str(MOST)))
    known, since, full = 1, time.monotonic(), None
    swarm.longest = 0
    while full is None or time.monotonic() - full < seconds:
        time.sleep(1)
        spread, seen = demo.spread(), swarm.last
        if len(spread) != known:
            known = len(spread)
            say(f'{known} machines with {sorted(spread.values(), reverse=True)} players; {json.dumps(seen)}')
        if known >= MOST and full is None:
            full = time.monotonic()
        if time.monotonic() - since > 600:
            say('it is not going to be eight')
            demo.bad += 1
            break
    say(f'{known} machines make {rate(swarm, 10)} ticks a second; one made {alone}')
    say(f'the longest silence of any player since the first division: {swarm.longest} ms')
    demo.is_(
        f'{MOST} machines, and nobody was cut off' + (', nor a room split' if ROOMS > 1 else ''),
        known == MOST and swarm.well(),
        json.dumps(swarm.last),
    )
    if ROOMS > 1:
        at = demo.where()
        demo.is_(
            'each room is in one machine',
            len(at) == ROOMS and all(len(it) == 1 for it in at.values()),
            sorted(len(it) for it in at.values()),
        )
    amoeba('watch', demo.mother, '--off')
    swarm.leave()
    failed = demo.end()
sys.exit(failed)
