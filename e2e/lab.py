# SPDX-License-Identifier: Apache-2.0
"""Shared code of the tests that run against the virtax installation on this server. Everything a test creates carries
the label amoeba.family=NAME. So tests with different names can run side by side, and each removes what it created."""

import contextlib, itertools, json, os, re, select, socket, subprocess, sys, threading, time, signal

os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
T0 = time.monotonic()
PUBLIC = os.environ['VIRTAX_API'].partition(':')[0]
# Docker's official images from their mirror in Amazon's public registry. Docker Hub allows 100 pulls an hour without an
# account, and a run of all tests needs more: virtax would then wait.
BUSYBOX, NODE = 'public.ecr.aws/docker/library/busybox:1.37', 'public.ecr.aws/docker/library/node:24-alpine'


def say(*w):
    print(f'{time.monotonic() - T0:7.3f}s ', *w, flush=True)


def sh(*w, check=True, **k):
    r = subprocess.run(w, capture_output=True, text=True, **k)
    if check and r.returncode:
        sys.exit(f'{" ".join(w)[:200]}: {r.stdout[-600:]}{r.stderr[-600:]}')
    return r.stdout


def vx(*w, **k):
    return sh('vx', *w, **k)


def amoeba(*w, check=True):
    """Sends a command to the daemon. Returns the answer, or the reason as text if it failed and `check` is off."""
    r = subprocess.run(['sudo', 'amoeba', '--json', *w], capture_output=True, text=True)
    if r.returncode and check:
        sys.exit(f'amoeba {" ".join(w)}: {r.stderr}')
    return r.stderr.strip() if r.returncode else next(iter(json.loads(r.stdout).values()))


def inside(m, *w, **k):
    return vx('machine', 'exec', m, '--', *w, **k).strip()


def machine(m):
    return json.loads(vx('machine', 'get', m, '--json'))


def address(m):
    return next(d['address'] for d in machine(m)['shape']['devices'] if d['kind'] == 'net')


def write(m, *files):
    for f in files:
        vx('machine', 'fs', 'write', m, '/' + os.path.basename(f), '--input', f, '--mode', '755')


def used_once(m, mib=256):
    """Allocates and frees `mib` MiB with node in a machine, before a program of the test measures time in it. On the
    test servers a guest kernel needs 50 to 90 µs for a page it uses for the first time. So a program whose memory grows
    is stalled, and what it waits for appears late."""
    inside(m, 'node', '-e', f'Buffer.alloc({mib} << 20, 1)')


# With SIGTERM turned into an exception, a test that is stopped still removes its machines.
signal.signal(signal.SIGTERM, lambda *_: sys.exit('told to stop'))


def disturbed(how, tap, much):
    name = next(l['ifname'] for l in json.loads(sh('ip', '-j', 'link')) if l['ifindex'] == tap)
    it = subprocess.Popen(['sudo', f'rig/{how}', name, str(much)], stdout=subprocess.PIPE, text=True)
    if it.stdout.readline() != how + '\n':
        sys.exit(f'rig/{how} did not start')
    return it


def tap_at(address):
    """The interface index of the tap of the machine at this address, from virtax's own map."""
    it = json.loads(
        sh(
            'sudo',
            'bpftool',
            '-j',
            'map',
            'lookup',
            'pinned',
            '/sys/fs/bpf/virtax-net/VIRTAX_NETS',
            'key',
            *address.split('.'),
        )
    )
    return int.from_bytes([int(x, 16) for x in it['value'][16:20]], 'little')


def vmms():
    """The machines' processes, by the names of their taps."""
    look = 'for p in $(pgrep -x virtax-vmm); do cat /proc/$p/fdinfo/* 2> /dev/null | sed -n "s/^iff:\\s*/$p /p"; done'
    return {tap: pid for pid, tap in (l.split() for l in sh('sudo', 'sh', '-c', look).splitlines())}


def slowed(tap, ms):
    """Delays every packet to the machine behind this tap by `ms`, until the machine is removed."""
    return disturbed('late', tap, ms)


def lossy(tap, percent):
    """Drops this share of all packets to and from the machine behind this tap, until the machine is removed."""
    return disturbed('lossy', tap, percent)


def daemon():
    return sh('systemctl', 'show', '-P', 'MainPID', 'amoeba').strip()


def killed(lab):
    """Kills the daemon, and waits until it is back."""
    before = daemon()
    sh('sudo', 'kill', '-9', before)
    for _ in range(100):
        if daemon() not in ('0', before) and 'no daemon' not in str(amoeba('family', lab.mother, check=False)):
            return say(f'the daemon was {before} and is {daemon()}')
        time.sleep(0.05)
    sys.exit('the daemon did not come back')


def order(m):
    return subprocess.Popen(
        ['sudo', 'amoeba', 'divide', m], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    )


def follow_journal():
    """Follows the daemon's log from now on. The position in the journal is read first, so no line is missed however
    long journalctl takes to start."""
    said = ['sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat']
    place = re.search(r'^-- cursor: (\S+)', sh(*said, '-n', '1', '--show-cursor'), re.M)
    return subprocess.Popen(
        [*said, '-n', 'all', '-f', *([f'--after-cursor={place[1]}'] if place else [])], stdout=subprocess.PIPE
    )


def at_the_gate(m, step='gate'):
    """Orders a division and returns as soon as its gate is shut, or as soon as the given step is done. If the division
    ends before that step, the test exits with the reason. The daemon's log does not say to which division a step
    belongs, so no other test may divide anything meanwhile."""
    log = follow_journal()
    it = order(m)
    read, over = b'', None
    while not re.search(rf'^ *({step}:|divided|called off)'.encode(), read, re.M):
        # The daemon's log lines may reach the journal after its answer has reached this test.
        if over and time.monotonic() > over + 5:
            sys.exit(f'the division of {m} is over, and it never came to "{step}": {it.communicate()[0].strip()}')
        if over is None and it.poll() is not None:
            over = time.monotonic()
        if select.select([log.stdout], [], [], 0.5)[0]:
            if not (more := os.read(log.stdout.fileno(), 1 << 16)):
                sys.exit('the journal has ended')
            read += more
    log.stdout.close()
    return it


def until_made(it, made):
    """Waits until the ordered division has created a daughter. If it is called off before that, the test exits with the
    reason."""
    while True:
        over = it.poll() is not None
        if new := made():
            return new
        if over:
            sys.exit(f'the division is over, and there was no daughter: {it.communicate()[0].strip()}')


@contextlib.contextmanager
def slow_disk(much):
    """Within this context the disk of virtax's pool writes at most `much` MB a second for virtax's storage server and
    for Amoeba's daemon. None means no limit."""

    def limit(to):
        for unit in 'virtax-storage', 'amoeba':
            sh('sudo', 'systemctl', 'set-property', '--runtime', unit, f'IOWriteBandwidthMax={to}')

    if not much:
        yield
        return
    limit(f'/var/lib/virtax {much}M')
    try:
        say(f'from here on the disk writes {much} MB a second at most')
        yield
    finally:
        limit('')


def silence(m, silent):
    """Stops a machine's guest service, so that it answers no request, or lets it continue. This needs the guest service
    of e2e/unreachable.sh."""
    inside(m, *(['touch', '/silence'] if silent else ['rm', '/silence']))
    t = time.monotonic()
    while (inside(m, 'ls', '/silenced', check=False) == '/silenced') != silent:
        if time.monotonic() - t > 5:
            sys.exit('this is not the guest service of e2e/unreachable.sh: see e2e/unreachable.py')
        time.sleep(0.1)


class Said:
    """A command inside a machine, and its output so far. It runs detached, so it survives a restart of virtax's
    worker."""

    n = itertools.count(1)

    def __init__(self, m, *w):
        self.m, self.log, self.lines = m, f'/tmp/said{next(Said.n)}', []
        inside(m, 'sh', '-c', f'setsid {" ".join(w)} > {self.log} 2>&1 < /dev/null &')

    def read(self):
        self.lines = inside(self.m, 'cat', self.log, check=False).splitlines()
        return self.lines

    def process_runs(self):
        return not any('FINAL' in l for l in self.read())

    def until(self, what, wait=60):
        t = time.monotonic()
        while not any(what in l for l in self.read()):
            if time.monotonic() - t > wait or any(l.startswith('only') for l in self.lines):
                sys.exit(f'waited for {what!r}: {self.lines[-5:]}')
            time.sleep(0.1)
        return next(l for l in self.lines if what in l)


class Lab:
    """A mother that runs rig/server, and a second machine for the callers and for rig/upstream, the server the mother
    itself connects to.
    `work`: processor time for each request, in µs. `holds`: MiB of memory the server fills. `limit`: seconds the server
    may take to go through that memory. `given`: further arguments for vx when it creates the mother. `two_nets`:
    whether the mother has a second network. `disk`: a ready disk to copy, instead of one made from BUSYBOX."""

    def __init__(self, name, memory=None, work=0, holds=0, limit=0, given=(), two_nets=False, disk=None):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0
        self.clean()
        self.network = self.made('network', 'create')
        first = self.made('disk', *(['copy', disk] if disk else ['from-image', BUSYBOX]))
        vx('disk', 'wait', first)
        second = self.made('disk', 'copy', first)
        vx('disk', 'wait', second)
        net = ['--net', f'eth0={self.network}']
        if two_nets:
            given = ['--net', f'eth1={self.made("network", "create")}', *given]
        self.mother = self.made(
            'machine',
            'create',
            first,
            '--name',
            'mother',
            *net,
            '--service',
            'amoeba',
            *(['--memory', memory] if memory else []),
            *given,
            '--',
            'sh',
            '-c',
            'while [ ! -e /go ]; do sleep 0.1; done; [ ! -x /bulk ] || /bulk serve 7003 & exec /server $(cat /go)',
        )
        self.outside = self.made('machine', 'create', second, '--name', 'callers', *net, '--', 'sleep', '86400')
        for m in (self.mother, self.outside):
            vx('machine', 'wait', m, 'running')
        write(self.mother, 'rig/server', 'rig/bulk')
        write(self.outside, 'rig/callers', 'rig/upstream', 'rig/bulk', 'rig/toobig')
        self.address = address(self.mother)
        self.up = Said(self.outside, '/upstream')
        inside(self.mother, 'sh', '-c', f'echo {address(self.outside)} {work} {holds} {limit or ""} > /go')
        while ':1B58 ' not in inside(self.mother, 'cat', '/proc/net/tcp'):
            time.sleep(0.05)
        say(f'mother {self.mother} at {self.address}, callers {self.outside}')

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.clean()

    def made(self, kind, verb, *w):
        return json.loads(vx(kind, verb, *self.label, '--json', *w))['id']

    def callers(self, talking, quiet, seconds, life=0, away=0):
        c = Said(
            self.outside, '/callers', str(talking), str(quiet), str(seconds), self.address, '7000', str(life), str(away)
        )
        c.until('connected ')
        return c

    def adopt(self, *how):
        say(amoeba('adopt', self.mother, '--net', 'eth0', '--port', '7000', '--port', '7002', '--port', '7003', *how))

    def family(self):
        return amoeba('family', self.mother)[0]

    def members(self):
        return [m['machine'] for m in self.family()['family']['members']]

    def spread(self):
        f = self.family()
        return dict(zip([m['machine'] for m in f['family']['members']], f['connections']))

    def entries(self):
        """The number of the family's connections that have an entry in the BPF map OWNERS."""
        here = [int(x) for x in self.address.split('.')]
        return sum(
            [int(x, 16) for x in e['key'][:4]] == here
            for e in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/OWNERS'))
        )

    def hers(self, member):
        """The callers' ports of all connections a member owns."""
        tap = next(m['tap'] for m in self.family()['family']['members'] if m['machine'] == member)
        owned = json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/OWNERS'))
        whole = lambda b: [int(x, 16) for x in b]
        return {
            int.from_bytes(whole(e['key'][8:10]), 'big')
            for e in owned
            if int.from_bytes(whole(e['value'][:4]), 'little') == tap
            and whole(e['key'][:4]) == [int(x) for x in self.address.split('.')]
        }

    def left_over(self):
        """The machines, points, disks and networks that carry the family's label and belong to no member."""
        label = ['--label', f'amoeba.family={self.mother}', '--json']
        members = set(self.members())
        machines = [m['id'] for m in json.loads(vx('machine', 'list', *label))['machines'] if m['id'] not in members]
        devices = [d for m in members for d in machine(m)['shape']['devices']]
        used = {d['disk'] for d in devices if d['kind'] == 'block'} | {
            d['network'] for d in devices if d['kind'] == 'net'
        }
        return (
            machines
            + [p['id'] for p in json.loads(vx('point', 'list', *label))['points']]
            + [
                x['id']
                for kind in ('disk', 'network')
                for x in json.loads(vx(kind, 'list', *label))[kind + 's']
                if x['id'] not in used
            ]
        )

    def judged(self, d, moved):
        self.is_(
            'half of them move, and no stray is left',
            d['moved'] == moved and d['strays_left'] == 0 and not d['remarks'],
            {k: d[k] for k in ('moved', 'stayed', 'rounds', 'strays_left', 'remarks')},
        )
        say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}')
        return d['daughter']

    def is_(self, what, ok, seen=''):
        self.bad += not ok
        say(f'{"pass" if ok else "FAIL"}: {what}' + (f': {seen}' if seen != '' else ''))

    def nothing_lost(self, what, callers, wait=90):
        """Waits until the callers end, and checks that none was lost, hung, got a wrong byte or went unanswered."""
        final = callers.until('FINAL', wait)
        self.is_(what, re.search(r'lost=0 hung=0 wrong=0 quiet_unanswered=0', final), final)

    def public(self, port, to=7000):
        """Makes a port of the mother reachable from outside, at this port of the server."""
        vx('port', 'allocate', 'ports', 'tcp', '--port', str(port), '--to', f'{self.mother}:eth0:{to}', *self.label)

    def clean(self):
        for port in json.loads(vx('port', 'list', *self.label, '--json'))['ports']:
            vx('port', 'release', port['id'], check=False)
        ours = lambda kind, label: [x['id'] for x in json.loads(vx(kind, 'list', *label, '--json'))[kind + 's']]
        # The first machine may have been removed before its daughters.
        mothers = {*ours('machine', self.label), *([self.mother] if hasattr(self, 'mother') else [])}
        for m in mothers:  # the label of its daughters contains its id
            label = ['--label', f'amoeba.family={m}']
            for d in ours('machine', label):
                self.gone(d)
            for kind in ('point', 'disk', 'network'):
                for x in ours(kind, label):
                    vx(kind, 'remove', x, check=False)
        for m in mothers:
            self.gone(m)
        for kind in ('point', 'disk', 'network'):
            for x in ours(kind, self.label):
                vx(kind, 'remove', x, check=False)

    def gone(self, m):
        vx('machine', 'stop', '--force', '--wait', m, check=False)
        vx('machine', 'remove', m, check=False)

    def end(self, tested=True):
        """The exit code. 77 is no pass: nothing failed, but what the test is for did not happen."""
        print(f'{self.bad} failed' if self.bad else 'pass' if tested else 'not tested')
        return 1 if self.bad else 0 if tested else 77


class Swarm:
    """Simulated players in the callers' machine. The swarm prints a report once a second: `said` holds all reports,
    `last` the newest one, and `longest` the longest silence so far."""

    n = itertools.count(1)

    def __init__(self, lab, players, *more, heard=False):
        self.m, self.pid, self.players, self.last, self.longest = (
            lab.outside,
            f'/swarm{next(Swarm.n)}.pid',
            players,
            None,
            0,
        )
        self.said, self.more = [], {}
        words = [
            '/swarm',
            f'{lab.address}:7000',
            '--players',
            players,
            '--seconds',
            86400,
            *(['--rooms', lab.rooms] if lab.rooms > 1 and '--rooms' not in more else []),
            *(['--by-name'] if lab.by_name else []),
            *more,
        ]
        self.it = subprocess.Popen(
            [
                'vx',
                'machine',
                'exec',
                self.m,
                '--',
                'sh',
                '-c',
                f'echo $$ > {self.pid}; exec {" ".join(map(str, words))}',
            ],
            stdout=subprocess.PIPE,
            text=True,
        )
        # The reports also go to the page demo/dish, by way of the daemon.
        self.dish = (
            subprocess.Popen(
                ['sudo', 'amoeba', 'heard', '-'], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, text=True
            )
            if heard
            else None
        )
        threading.Thread(target=self.listen, daemon=True).start()

    def listen(self):
        for line in self.it.stdout:
            self.last = json.loads(line)
            self.said.append(self.last)
            self.longest = max(self.longest, self.last['silence'])
            if self.dish:
                self.dish.stdin.write(json.dumps({**self.last, **self.more}) + '\n')
                self.dish.stdin.flush()

    def all_there(self):
        while not self.last or self.last['players'] < self.players:
            if self.it.poll() is not None:
                sys.exit(f'the swarm has ended: {self.last}')
            if self.last and self.last['players'] + self.last['lost'] >= self.players:
                sys.exit(
                    f"FAIL: {self.last['lost']} of {self.players} are lost, and nobody else will come: {self.last}"
                )
            time.sleep(0.2)
        return self.last

    def well(self):
        s = self.last
        return s['lost'] == s['wrong'] == s.get('apart', 0) == 0 and s['players'] == self.players

    def leave(self):
        inside(self.m, 'sh', '-c', f'kill $(cat {self.pid})')
        self.it.wait()


class Arena(Lab):
    """The arena (demo/arena) in a mother with one processor, and a second machine for swarms. With several rooms, each
    has a port of its own, from 7000 on.
    `by_name`: all rooms are at port 7000, where players ask for one by name, and rig/asks listens at port 8080 of the
    mother.
    `watched`: callers at port 7100 watch the first room, and the mother has a second network on which its daughters
    connect to it. The swarm's machine then gets half of the server's processors: with 4 of 16 the watchers could not
    keep up, while the arena could.
    `one_world`: runs demo/arena/one-world.js, whose halves connect to the first machine at port 7300 of the second
    network. The swarm's machine gets half of the processors here too.
    `late`: the mother's world resumes when the division is over, not as soon as the mother is captured."""

    def __init__(self, name, rooms=1, by_name=False, watched=False, one_world=False, late=False):
        self.name, self.rooms, self.by_name, self.label, self.bad = (
            name,
            rooms,
            by_name,
            ['--label', f'amoeba.family={name}'],
            0,
        )
        self.clean()
        self.network = self.made('network', 'create')
        net = ['--net', f'eth0={self.network}']
        second = ['--net', f"eth1={self.made('network', 'create')}"] if watched or one_world else []
        disks = [self.made('disk', 'from-image', image) for image in (NODE, NODE if by_name else BUSYBOX)]
        for disk in disks:
            vx('disk', 'wait', disk)
        # The world is paused from before the gate shuts until the mother is captured, and the program confirms the
        # pause with /run/stands. So the daughter starts with a paused world.
        go_on = {'command': ['/bin/rm', '-f', '/run/still']}
        still = {
            **({} if late else {'after_capture': go_on}),
            'before_division': {
                'command': [
                    '/bin/sh',
                    '-c',
                    'rm -f /run/stands; touch /run/still; until [ -e /run/stands ]; do sleep 0.01; done',
                ],
                'seconds': 2,
            },
            'after_division': go_on,
        }
        # COMMANDS is for measuring what the operator's commands cost with a program that needs none.
        asks = still if one_world else json.loads(os.environ.get('COMMANDS', '{}'))
        program = f'/arena.js 7000 {1 if by_name else rooms} {7100 if watched else ""}'
        if one_world:
            program = '/one-world.js 7000 7300'
        self.mother = self.made(
            'machine',
            'create',
            disks[0],
            '--name',
            'arena',
            '--cpus',
            '1',
            '--memory',
            '512MiB',
            *net,
            *second,
            '--service',
            'amoeba',
            *(['--config', f'amoeba={json.dumps(asks)}'] if asks else []),
            '--',
            'sh',
            '-c',
            (f'while [ ! -e /go ]; do sleep 0.1; done; {"/asks 8080 & " if by_name else ""}exec node {program}'),
        )
        self.outside = self.made(
            'machine',
            'create',
            disks[1],
            '--name',
            'swarm',
            *(['--cpus', str(os.cpu_count() // 2), '--memory', '1GiB'] if watched or one_world else []),
            *net,
            '--',
            'sleep',
            '86400',
        )
        for m in (self.mother, self.outside):
            vx('machine', 'wait', m, 'running')
        write(
            self.mother,
            *(['demo/arena/one-world.js', 'demo/arena/world.js'] if one_world else ['demo/arena/arena.js']),
            *(['rig/asks'] if by_name else []),
        )
        write(self.outside, 'target/x86_64-unknown-linux-musl/release/swarm', *(['e2e/words.mjs'] if by_name else []))
        self.address = address(self.mother)
        inside(self.mother, 'touch', '/go')
        while f':{6999 + (1 if by_name else rooms):04X} ' not in inside(
            self.mother, 'cat', '/proc/net/tcp', '/proc/net/tcp6'
        ):
            time.sleep(0.05)
        say(
            f'the arena is {self.mother}, at {self.address}, '
            + ('rooms by their names at port 7000' if by_name else f'rooms at ports 7000 to {6999 + rooms}')
        )

    def where(self):
        """The members that have players of each room, as the machines themselves report it, not Amoeba."""
        rooms = {}
        for member in self.members():
            if self.by_name:
                for room in json.loads(inside(member, 'wget', '-qO-', 'http://127.0.0.1:7000/rooms')):
                    rooms.setdefault(int(room), set()).add(member)
                continue
            for words in map(str.split, inside(member, 'cat', '/proc/net/tcp', '/proc/net/tcp6').splitlines()):
                room = int(words[1].rsplit(':', 1)[1], 16) - 7000 if words[3] == '01' else -1
                if 0 <= room < self.rooms:
                    rooms.setdefault(room, set()).add(member)
        return rooms
