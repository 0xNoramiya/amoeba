#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests divisions with callers on another computer, which connect to public ports of this server. On this server:
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/outside.py [CALLERS | rooms [FIRST LATER]]
It prints when ports 30000 and 30002 of this server are open, divides the machine three times while the callers talk,
and ends when they have hung up. Only the callers can tell what happened to them. On the other computer:
  bash e2e/call.sh ADDRESS 30000 30002
or with other public ports that lead to these two. The workflow `outside` does this on a GitHub runner. Both ends print
the initial sequence numbers of the connections: if they are the same, nothing in between has terminated TCP.
  rooms   sixteen rooms behind one port are divided three times in four minutes, while newcomers keep arriving. The
          callers are those of  bash e2e/call.sh ADDRESS 30000 30002 rooms 370 30004 [FIRST LATER] . FIRST players are
          there from the start (320), LATER arrive one after the other (740). Port 30004 leads to the same program as
          30002, but on this server itself and not in a machine: what its callers experience too is not caused by
          Amoeba. Each player gets its position 30 times a second, and the server's uplink has a limit, so its packets
          are counted too"""

import sys, time
from lab import *

rooms = sys.argv[1:2] == ['rooms']
many = int(sys.argv[1]) if len(sys.argv) > 1 and not rooms else 100
FIRST, LATER = map(int, sys.argv[2:4]) if rooms and len(sys.argv) > 2 else (320, 740)
ROOMS, BY = 16, 'GET /room/([^ /?]+)'
utc = lambda: time.strftime('%T', time.gmtime()) + ' UTC'


class Packets:
    """Counts the packets a second on the server's own uplink, in both directions, and the drops of its queue."""

    def __init__(self):
        self.card = re.search(r' dev (\S+)', sh('ip', '-4', 'route', 'get', '1.1.1.1'))[1]
        self.each, self.dropped = [], self.drops()
        threading.Thread(target=self.count, daemon=True).start()

    def drops(self):
        return sum(it.get('drops', 0) for it in json.loads(sh('tc', '-s', '-j', 'qdisc', 'show', 'dev', self.card)))

    def count(self):
        now = lambda: (
            time.monotonic(),
            *(int(open(f'/sys/class/net/{self.card}/statistics/{way}_packets').read()) for way in ('tx', 'rx')),
        )
        last = now()
        while True:
            time.sleep(1)
            it = now()
            self.each.append((it[0], *((b - a) / (it[0] - last[0]) for a, b in zip(last[1:], it[1:]))))
            last = it

    def said(self, since, until):
        out, back = (sorted(it[way] for it in self.each if since <= it[0] <= until) or [0] for way in (1, 2))
        at = lambda all, q: round(all[min(len(all) - 1, int(q * len(all)))])
        return f'packets a second out p50 {at(out, 0.5)}, most {at(out, 1)}; in p50 {at(back, 0.5)}, most {at(back, 1)}'


if rooms:
    with Arena('outside-rooms', ROOMS, by_name=True) as lab:
        first = subprocess.Popen(
            ['bash', 'e2e/first-seq.sh', '30000', '30002'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        )
        say(amoeba('adopt', lab.mother, '--port', '7000', '--port', '8080', '--group-by', BY))
        lab.public(30000, 7000)
        lab.public(30002, 8080)
        plain = subprocess.Popen(['rig/asks', '30004'])
        say('callers may dial ports 30000, 30002 and 30004 of this server')

        def players():
            at = {}
            for m in lab.members():
                for room, many in json.loads(inside(m, 'wget', '-qO-', 'http://127.0.0.1:7000/rooms')).items():
                    at.setdefault(int(room), {})[m] = many
            return at

        count = lambda at: sum(sum(it.values()) for it in at.values())

        def places(wanted):
            at = players()
            lab.is_(
                'every room is in one machine',
                len(at) == ROOMS and all(len(it) == 1 for it in at.values()) and count(at) >= wanted,
                (
                    f"{count(at)} players, {[sum(m in it for it in at.values()) for m in lab.members()]} rooms by "
                    f"each machine"
                ),
            )
            return at

        t = time.monotonic()
        while count(players()) < FIRST:
            if time.monotonic() - t > 900:
                sys.exit(f'only {count(players())} came')
            time.sleep(1)
        start = time.time()
        packets, began = Packets(), time.monotonic()
        say(f'the first are there, {utc()}')
        print(first.communicate()[0], end='', flush=True)
        for nth, due in ((0, 60), (0, 150), (1, 240)):
            time.sleep(max(0, start + due - time.time()))
            ordered, clock = time.monotonic(), utc()
            d = amoeba('divide', lab.members()[nth])
            over = time.monotonic()
            lab.is_(
                'a division in whole rooms, and no stray is left',
                d['moved'] > 0 and d['strays_left'] == 0 and not d['remarks'],
                {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'gate_shut_ms')},
            )
            places(FIRST)
            time.sleep(5)
            say(
                f"ordered at {clock}. {packets.said(ordered - 10, ordered)} in the ten seconds before; "
                f"{packets.said(over, over + 5)} in the five after"
            )
        while count(players()) < FIRST + LATER and time.time() - start < 395:
            time.sleep(1)
        at = places(FIRST + LATER)
        lab.is_('each of the four has some', len({m for it in at.values() for m in it}) == 4)
        say(
            f'since the first were there: {packets.said(began, time.monotonic())}; the queue before '
            f'{packets.card} dropped {packets.drops() - packets.dropped}'
        )
        say(f"{int(time.time() // 60) - int(start // 60)} changes of the minute by this server's clock")
        say('they play on')
        while count(players()):
            time.sleep(2)
        say('they have hung up')
        plain.kill()
        time.sleep(2)
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
    sys.exit(lab.end())

with Lab('outside') as lab:
    first = subprocess.Popen(
        ['bash', 'e2e/first-seq.sh', '30000', '30002'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
    )
    lab.adopt()
    lab.public(30000)
    lab.public(30002, 7002)
    say('callers may dial ports 30000 and 30002 of this server')
    t = time.monotonic()
    while sum(lab.spread().values()) < many:
        if time.monotonic() - t > 600:
            sys.exit(f'only {lab.spread()} came')
        time.sleep(0.5)
    time.sleep(3)
    say('they are there:', list(lab.spread().values()))
    callers = [
        words[2]
        for words in map(str.split, inside(lab.mother, 'cat', '/proc/net/tcp').splitlines())
        if words[1].endswith(':1B58') and words[3] == '01'
    ]
    say('the machine sees them come from', *{socket.inet_ntoa(bytes.fromhex(it.split(':')[0])[::-1]) for it in callers})
    print(first.communicate()[0], end='', flush=True)
    for nth in (0, 0, 1):  # twice the first machine, then a daughter
        d = amoeba('divide', lab.members()[nth])
        lab.is_(
            'half of them move, and no stray is left',
            abs(d['moved'] - d['stayed']) <= 1 and d['strays_left'] == 0 and not d['remarks'],
            {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'gate_shut_ms')},
        )
        time.sleep(4)
    say('spread over', list(lab.spread().values()), 'they talk on')
    while sum(lab.spread().values()):
        time.sleep(1)
    say('they have hung up')
    time.sleep(2)
    lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
sys.exit(lab.end())
