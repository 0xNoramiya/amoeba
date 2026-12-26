#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Callers from another computer, by a public port of this server and whatever lies before it. Here:
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/outside.py [CALLERS | rooms]
It says when they can dial ports 30000 and 30002 of this server, divides the machine three times while they talk, and
ends when they have hung up. What became of them only they can say. On the other computer:
  bash e2e/call.sh ADDRESS 30000 30002
or with whatever public ports lead to these two. The workflow `outside` does it on a runner of GitHub's. Both ends print
the first sequence numbers of the connections: where they are the same, nothing in between has ended TCP.
  rooms   sixteen rooms behind one port, divided three times in four minutes, with newcomers all the while. The callers
          are those of  bash e2e/call.sh ADDRESS 30000 30002 rooms 370 30004 . Behind port 30004 is no machine, but the
          same server as behind 30002 on this computer: what its callers meet too is not Amoeba's doing"""
import sys, time
from lab import *
rooms = sys.argv[1:] == ['rooms']; many = int(sys.argv[1]) if len(sys.argv) > 1 and not rooms else 100
FIRST, LATER, ROOMS, BY = 320, 740, 16, 'GET /room/([^ /?]+)'

if rooms:
    with Arena('outside-rooms', ROOMS, by_name=True) as lab:
        first = subprocess.Popen(['bash', 'e2e/first-seq.sh', '30000', '30002'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        say(amoeba('adopt', lab.mother, '--port', '7000', '--port', '8080', '--group-by', BY)); lab.public(30000, 7000); lab.public(30002, 8080); plain = subprocess.Popen(['rig/asks', '30004']); say('callers may dial ports 30000, 30002 and 30004 of this server')
        def players():
            at = {}
            for m in lab.members():
                for room, many in json.loads(inside(m, 'wget', '-qO-', 'http://127.0.0.1:7000/rooms')).items(): at.setdefault(int(room), {})[m] = many
            return at
        count = lambda at: sum(sum(it.values()) for it in at.values())
        def places(wanted):
            at = players(); lab.is_('every room is in one machine', len(at) == ROOMS and all(len(it) == 1 for it in at.values()) and count(at) >= wanted, f"{count(at)} players, {[sum(m in it for it in at.values()) for m in lab.members()]} rooms by each machine"); return at
        t = time.monotonic()
        while count(players()) < FIRST:
            if time.monotonic() - t > 900: sys.exit(f'only {count(players())} came')
            time.sleep(1)
        start = time.time(); say('the first are there'); print(first.communicate()[0], end='', flush=True)
        for nth, due in ((0, 60), (0, 150), (1, 240)):
            time.sleep(max(0, start + due - time.time())); d = amoeba('divide', lab.members()[nth]); lab.is_('a division in whole rooms, and no stray is left', d['moved'] > 0 and d['strays_left'] == 0 and not d['remarks'], {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'gate_shut_ms')}); places(FIRST)
        while count(players()) < FIRST + LATER and time.time() - start < 395: time.sleep(1)
        at = places(FIRST + LATER); lab.is_('each of the four has some', len({m for it in at.values() for m in it}) == 4)
        say(f"{int(time.time() // 60) - int(start // 60)} changes of the minute by this server's clock"); say('they play on')
        while count(players()): time.sleep(2)
        say('they have hung up'); plain.kill(); time.sleep(2); lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
    sys.exit(lab.end())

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
