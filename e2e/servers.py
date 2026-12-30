#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Measures what virtax itself does between the two workers of one cluster. Amoeba is not involved. The criteria were
fixed before the first run: docs/two-servers.md.
  . ~/virtax-one/env; bash rig/images.sh; python3 e2e/servers.py WHAT ...
  reach                        a machine on each worker: whether they reach each other, and how large a packet may be
  move [TIMES [CALLERS]]       virtax's Move to the other worker and back while callers send requests without a pause,
                               and how long the callers receive nothing
  start [TIMES [MIB]]          starts a point of one worker on the other worker and, for comparison, on its own
  arena PLAYERS HERE [THERE]   16 rooms, spread over HERE arena machines on the first server and THERE on the second,
                               with all players in one machine on the first: the ticks a second they get in 30 seconds,
                               after a wait of 15
The environment variables FIRST (worker-1) and SECOND (worker-0) name the workers of the first and the second server."""

import statistics
from concurrent.futures import ThreadPoolExecutor
from lab import *

what, *more = sys.argv[1:]
numbers = [int(x) for x in more]
ROOMS = 16
# Processors for the players' machine, by default all of the first server's: with 4 they could not keep up above 8,000.
PLAYERS_ON = int(os.environ.get('PLAYERS_ON', '8'))
FIRST, SECOND = os.environ.get('FIRST', 'worker-1'), os.environ.get('SECOND', 'worker-0')


def took(ms):
    ms = sorted(ms)
    at = lambda q: ms[min(len(ms) - 1, int(q * len(ms)))]
    return f'p50 {at(0.5):.0f}, p99 {at(0.99):.0f}, worst {ms[-1]:.0f} (of {len(ms)})'


def many(do, over):
    with ThreadPoolExecutor(8) as them:
        return list(them.map(do, over))


class Two(Lab):
    def __init__(self, name):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0
        self.clean()
        self.network = self.made('network', 'create')
        self.images = {}

    def disk(self, image):
        """A new disk with this image. The image is downloaded once and then copied."""
        if image not in self.images:
            self.images[image] = self.made('disk', 'from-image', image)
            vx('disk', 'wait', self.images[image])
        it = self.made('disk', 'copy', self.images[image])
        vx('disk', 'wait', it)
        return it

    def machine(self, name, on, image, *w, cpus=1, memory='512MiB'):
        m = self.made(
            'machine',
            'create',
            self.disk(image),
            '--name',
            name,
            '--on',
            on,
            '--cpus',
            str(cpus),
            '--memory',
            memory,
            '--net',
            f'eth0={self.network}',
            '--',
            *w,
        )
        vx('machine', 'wait', m, 'running')
        return m

    def server(self, on, holds=0):
        """rig/server, as in the other tests."""
        self.mother = self.machine(
            'mother',
            on,
            BUSYBOX,
            'sh',
            '-c',
            'while [ ! -e /go ]; do sleep 0.1; done; exec /server $(cat /go)',
            memory=f'{holds + 1024}MiB',
        )
        write(self.mother, 'rig/server')
        self.address = address(self.mother)
        inside(self.mother, 'sh', '-c', f'echo {self.address} 0 {holds} > /go')
        while ':1B58 ' not in inside(self.mother, 'cat', '/proc/net/tcp'):
            time.sleep(0.05)

    def callers_on(self, on, cpus=1):
        self.outside = self.machine('callers', on, BUSYBOX, 'sleep', '86400', cpus=cpus)
        write(self.outside, 'rig/callers')

    def callers(self, talking, seconds):
        """These callers send requests without a pause, even when the server is on the other worker."""
        c = Said(
            self.outside, 'env', f'ASK={talking}', '/callers', str(talking), '0', str(seconds), self.address, '7000'
        )
        c.until('connected ')
        return c

    def told(self, callers):
        """Returns the longest silence and the longest wait of each connection, in ms, and ends the callers'
        requests."""
        pid = inside(self.outside, 'pgrep', '-n', 'callers')
        inside(self.outside, 'kill', '-USR2', pid)
        it = [tuple(map(int, w.split(':')[1:])) for w in callers.until(' told').split()[1:-1]]
        inside(self.outside, 'kill', '-USR1', pid)
        return it


if what == 'reach':
    with Two('reach') as lab:
        lab.server(FIRST)
        lab.callers_on(SECOND)
        here = lab.address
        lab.is_(
            'a machine on each worker, and one calls the other',
            'min/avg/max' in inside(lab.outside, 'ping', '-c', '20', '-i', '0.2', '-q', here),
            inside(lab.outside, 'ping', '-c', '20', '-i', '0.2', '-q', here).splitlines()[-1],
        )
        for size in (1200, 1320, 1321, 1400, 1450):
            say(
                f'ping with {size} bytes of packet:',
                inside(
                    lab.outside, 'ping', '-c', '3', '-W', '1', '-q', '-s', str(size - 28), here, check=False
                ).splitlines()[-2:][0],
            )
        callers = lab.callers(100, 5)
        lab.nothing_lost('100 connections between them for 5 seconds', callers)

if what == 'move':
    times, callers = numbers + [20, 100][len(numbers) :]
    with Two('move') as lab:
        lab.server(SECOND)
        lab.callers_on(SECOND)
        runs, still, alone = [], {FIRST: [], SECOND: []}, {}

        def undivided(where):
            for _ in range(5):
                c = lab.callers(callers, 60)
                time.sleep(3)
                alone.setdefault(where, []).extend(lab.told(c))
                runs.append(c)

        # The first round after a start is always slow, whatever it measures. It does not count.
        undivided(SECOND)
        del alone[SECOND][:callers]
        for run in range(times):
            to = FIRST if run % 2 == 0 else SECOND
            c = lab.callers(callers, 60)
            time.sleep(1)
            t = time.monotonic()
            said = vx('machine', 'move', lab.mother, '--to', to, '--wait', '--json', check=False)
            long = time.monotonic() - t
            time.sleep(1.5)
            it = lab.told(c)
            runs.append(c)
            still[to] += it
            lab.is_(
                f'move {run + 1}, to {to}',
                len(it) == callers and '"failure"' not in said,
                f'{long:.2f} s, {len(it)} of {callers} are there, silence {took([s for s, _ in it])}'
                + ('' if '"failure"' not in said else said[-300:]),
            )
            if run == 0:
                say(said[:1500])
                undivided(FIRST)
        for name, them in (
            ('nothing moves, together', alone[SECOND]),
            ('nothing moves, on two servers', alone[FIRST]),
            (f'moved away, to {FIRST}', still[FIRST]),
            (f'moved back, to {SECOND}', still[SECOND]),
            ('all moves', still[FIRST] + still[SECOND]),
        ):
            say(f'{name}: silence {took([s for s, _ in them])}, wait for an answer {took([w for _, w in them])}')
        ends = [c.until('FINAL', 90) for c in runs]
        lab.is_(
            'nobody was lost, hung or told something wrong',
            all(re.search(r'lost=0 hung=0 wrong=0', e) for e in ends),
            f'{len(ends)} times {callers} connections',
        )
        p99 = sorted(s for s, _ in still[FIRST] + still[SECOND])
        p99 = p99[min(len(p99) - 1, int(0.99 * len(p99)))]
        lab.is_('the longest silence is under 300 ms at p99', p99 < 300, f'{p99} ms')

if what == 'start':
    times, holds = numbers + [10, 100][len(numbers) :]
    with Two('start') as lab:
        spent = {}
        for on, other in ((SECOND, FIRST), (FIRST, SECOND)):
            lab.server(on, holds)
            for run in range(times):
                for to in (
                    (on, other) if run % 2 else (other, on)
                ):  # each point is started only once, so nothing of it is already on the worker
                    t = time.monotonic()
                    point = lab.made('machine', 'capture', lab.mother)
                    vx('point', 'wait', point)
                    ready = time.monotonic() - t
                    disk = json.loads(vx('point', 'get', point, '--json'))
                    disk = next(re.findall(r'dsk_[0-9a-f]+', json.dumps(disk)).__iter__())
                    copy = lab.made('disk', 'copy', disk)
                    vx('disk', 'wait', copy)
                    t = time.monotonic()
                    m = lab.made(
                        'machine', 'create', copy, '--point', point, '--on', to, '--net', f'eth0={lab.network}'
                    )
                    vx('machine', 'wait', m, 'running')
                    run_ = time.monotonic() - t
                    inside(m, 'true')
                    first = time.monotonic() - t
                    spent.setdefault((on, to), []).append((1000 * ready, 1000 * run_, 1000 * first))
                    lab.gone(m)
                    vx('disk', 'remove', copy, check=False)
                    vx('point', 'remove', point, check=False)
            lab.gone(lab.mother)
        for (on, to), them in spent.items():
            say(
                f"captured on {on}, started on {'the same' if on == to else to}: point ready "
                f"{took([x[0] for x in them])} | running {took([x[1] for x in them])} | first word "
                f"{took([x[2] for x in them])}"
            )
        lab.is_('all of them ran', all(len(x) == times for x in spent.values()) and len(spent) == 4)

if what == 'arena':
    players, here, there = numbers + [0][len(numbers) - 2 :]
    n = here + there
    each = ROOMS // n
    with Two('arena') as lab:
        vx('disk', 'wait', lab.disk(NODE))
        lab.outside = lab.machine('swarm', FIRST, BUSYBOX, 'sleep', '86400', cpus=PLAYERS_ON, memory='2GiB')
        write(lab.outside, 'target/x86_64-unknown-linux-musl/release/swarm')

        def one(nth):
            m = lab.machine(
                'arena',
                FIRST if nth < here else SECOND,
                NODE,
                'sh',
                '-c',
                f'while [ ! -e /go ]; do sleep 0.1; done; exec node /arena.js 7000 {each}',
            )
            write(m, 'demo/arena/arena.js')
            inside(m, 'touch', '/go')
            while f':{6999 + each:04X} ' not in inside(m, 'cat', '/proc/net/tcp', '/proc/net/tcp6'):
                time.sleep(0.05)
            return address(m)

        addresses = many(one, range(n))
        say(f'{here} arena machines on {FIRST}, {there} on {SECOND}, {each} rooms in each')

        def swarm(at):
            it = Said(
                lab.outside,
                '/swarm',
                f'{at}:7000',
                '--players',
                str(players // n),
                '--ramp',
                str(1000 / n),
                '--rooms',
                str(each),
                '--seconds',
                '600',
            )
            return it

        them = [swarm(at) for at in addresses]
        newest = lambda: [
            next((json.loads(l) for l in reversed(s.read()) if l.startswith('{')), {'players': 0, 'lost': 0, 'rate': 0})
            for s in them
        ]
        began = time.monotonic()
        while sum(s['players'] for s in newest()) < players // n * n:
            if time.monotonic() - began > 90:
                sys.exit(f'not all players came: {newest()}')
            time.sleep(0.5)
        say(f'{players // n * n} players are there')
        time.sleep(15)
        before = [len(s.lines) for s in them if s.read()]
        start = time.time()
        time.sleep(30)
        stop = time.time()
        rates = [[json.loads(l)['rate'] for l in s.read()[b:] if l.startswith('{')] for s, b in zip(them, before)]
        last = newest()
        groups = [statistics.mean(r) for r in rates]
        lab.is_(
            'nobody was lost',
            all(s['lost'] == s['wrong'] == s.get('apart', 0) == 0 for s in last)
            and sum(s['players'] for s in last) == players // n * n,
        )
        say('ticks a second in each machine:', ' '.join(f'{g:.1f}' for g in groups))
        say(
            f"RESULT {players} players, {here} machines here and {there} there: {statistics.mean(groups):.2f} "
            f"ticks a second, from {start:.0f} to {stop:.0f}, longest silence {max(s['silence'] for s in last)} ms"
        )
sys.exit(lab.end())
