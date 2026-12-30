#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Divides a machine on real virtax without the daemon, step by step with the C tools and vx, and reports what happened
to every caller.

. ~/virtax.env; bash rig/images.sh; python3 e2e/by-hand.py
--twice           divides the daughter afterwards
--public          the callers connect to the server's public address, through the ingress node
--skip STEP       leaves one step out: gate, address, arp or reap
--abort           stops the daughter before the gate opens
--capture         no division: captures the mother twice in a row while the callers talk without a pause
--restart-worker  restarts virtax's worker after the division, while all callers are connected
--bulk MB         also moves one connection that then carries MB megabytes each way, checked by hash
"""

import argparse, json, os, re, socket, subprocess, sys, time

os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
a = argparse.ArgumentParser()
a.add_argument('--talking', type=int, default=60)
a.add_argument('--quiet', type=int, default=20)
a.add_argument('--seconds', type=int, default=20)
a.add_argument('--twice', action='store_true')
a.add_argument('--public', action='store_true')
a.add_argument('--abort', action='store_true')
a.add_argument('--skip', choices=['gate', 'address', 'arp', 'reap'], default='')
a.add_argument('--bulk', type=int, default=0)
a.add_argument('--keep', action='store_true')
a.add_argument('--capture', action='store_true')
a.add_argument('--restart-worker', action='store_true')
a.add_argument('--family', default='by-hand', help='the label of all it makes: runs side by side need one each')
a = a.parse_args()
FAMILY = a.family
LOG = f'/tmp/{FAMILY}.hostd'
LABEL = ['--label', f'amoeba.family={FAMILY}']
t0 = time.monotonic()
PUBLIC = os.environ['VIRTAX_API'].partition(':')[0]


def say(*w):
    print(f'{time.monotonic() - t0:7.3f}s ', *w, flush=True)


def sh(*w, check=True, **k):
    r = subprocess.run(w, capture_output=True, text=True, **k)
    if check and r.returncode:
        sys.exit(f'{" ".join(w)[:200]}: {r.stdout[-400:]}{r.stderr[-400:]}')
    return r.stdout


def vx(*w, **k):
    return sh('vx', *w, **k)


def made(kind, verb, *w):
    return json.loads(vx(kind, verb, *LABEL, '--json', *w))['id']


def inside(m, *w, **k):
    return vx('machine', 'exec', m, '--', *w, **k).strip()


def address(m):
    return next(
        d['address'] for d in json.loads(vx('machine', 'get', m, '--json'))['shape']['devices'] if d['kind'] == 'net'
    )


def tap(ip):
    """The tap of an address, from virtax's own map. Its value is: network u64, at u64, place u32, kind u8."""
    out = json.loads(
        sh(
            'sudo',
            'bpftool',
            '-j',
            'map',
            'lookup',
            'pinned',
            '/sys/fs/bpf/virtax-net/VIRTAX_NETS',
            'key',
            *ip.split('.'),
        )
    )
    v = bytes(int(x, 16) for x in out['value'])
    assert v[20] == 1, f'{ip} is not on this worker'
    return socket.if_indextoname(int.from_bytes(v[16:20], 'little'))


def tap_by_name(machine, net='eth0'):
    h = 0x811C9DC5
    for b in f'{machine}/{net}'.encode():
        h = (h ^ b) * 0x01000193 & 0xFFFFFFFF
    return f'virtax-x{h:08x}'[:15]


class Hostd:
    def __init__(self):
        self.log = open(LOG, 'w+')
        self.p = subprocess.Popen(
            ['sudo', 'rig/hostd', '-', 'bpf/amoeba.bpf.o'],
            stdin=subprocess.PIPE,
            stdout=self.log,
            stderr=self.log,
            text=True,
        )
        self.n = 0
        while 'loaded' not in self.said():
            time.sleep(0.02)
            assert self.p.poll() is None, self.said()

    def said(self):
        return open(LOG).read()

    def order(self, lines):
        """Sends commands to rig/hostd and waits until the last one has been carried out."""
        self.n += 1
        self.p.stdin.write('\n'.join(lines) + f'\nmark m{self.n}\n')
        self.p.stdin.flush()
        while f'm{self.n}\n' not in self.said():
            time.sleep(0.001)

    def stat(self):
        self.order(['stat'])
        return [l for l in self.said().splitlines() if l.startswith('STAT')][-1]


def sockets(m):
    return {
        (x[1], int(x[2]), x[3], int(x[4]))
        for x in re.finditer(r'([\d.]+):(\d+) ([\d.]+):(\d+)', inside(m, '/newborn', 'sockets'))
    }


def flow(s):
    return f'{s[2]}:{s[3]}:{s[1]}'


def clean():
    ours = lambda kind: [x['id'] for x in json.loads(vx(kind, 'list', *LABEL, '--json'))[kind + 's']]
    for p in ours('port'):
        vx('port', 'release', p, check=False)
    for m in ours('machine'):
        vx('machine', 'stop', '--force', '--wait', m, check=False)
        vx('machine', 'remove', m, check=False)
    for kind in ('point', 'disk', 'network'):
        for x in ours(kind):
            vx(kind, 'remove', x, check=False)


def divide(mother, daughters_name):
    m_tap = tap(address(mother))
    steps = {}

    def step(name):
        steps[name] = time.monotonic()

    before = {s for s in sockets(mother) if s[0] == FAMILY_IP and s[1] in (7000, 7002, 7003)}
    moved = set(sorted(before)[1::2]) | {s for s in before if s[1] == 7003}
    step('gate')
    if a.skip != 'gate':
        hostd.order([f'gate {m_tap} {flow(s)} {FAMILY_IP}' for s in moved])
    say(
        f'{mother} has {len(before)} callers, {len(moved)} will move;',
        'gate closed for them' if a.skip != 'gate' else 'NO GATE',
    )
    step('capture')
    point = made('machine', 'capture', mother)
    step('captured')
    vx('point', 'wait', point)
    step('point ready')
    disk = made('disk', 'copy', json.loads(vx('point', 'get', point, '--json'))['disks'][0]['disk'])
    vx('disk', 'wait', disk)
    step('disk')
    daughter = made('machine', 'create', disk, '--point', point, '--name', daughters_name, '--net', f'eth0={network}')
    vx('machine', 'wait', daughter, 'running')
    step('running')
    own = address(daughter)
    d_tap = tap(own)
    assert d_tap == tap_by_name(daughter), (d_tap, tap_by_name(daughter))
    say(f'{daughter} runs from {point}, at {own}, tap {d_tap}')
    if a.abort:
        vx('machine', 'stop', '--force', '--wait', daughter)
        hostd.order([f'free {m_tap} {flow(s)} {s[0]}' for s in moved])
        say(f'{daughter} died; the gate is lifted and {mother} has {len(sockets(mother))} connections')
        return daughter
    if a.skip == 'arp':
        inside(daughter, 'ip', 'addr', 'add', f'{FAMILY_IP}/32', 'dev', 'lo')
    elif a.skip != 'address':
        say('newborn:', inside(daughter, '/newborn', 'hold', FAMILY_IP))
    say('newborn:', inside(daughter, '/newborn', 'fresh'))
    step('born')
    inherited = sockets(daughter)
    hostd.order([f'member {d_tap} {own} {door} {FAMILY_IP}'] + [f'own {d_tap} {flow(s)} {FAMILY_IP}' for s in moved])
    step('open')
    say(f'gate open; {daughter} inherited {len(inherited)} connections, {len(moved)} are hers')
    names = list(steps)
    say(
        'ms:',
        ', '.join(f'{x} to {y} {1000 * (steps[y] - steps[x]):.0f}' for x, y in zip(names, names[1:])),
        f'| gate shut {1000 * (steps["open"] - steps["gate"]):.0f}',
    )
    left = lambda: {mother: sockets(mother) & moved, daughter: sockets(daughter) & (inherited - moved)}
    if a.skip == 'reap':
        time.sleep(6)
        say('nobody provoked them; copies left over:', {k: len(v) for k, v in left().items()})
    else:
        for rounds in range(8):
            stray = left()
            if not any(stray.values()):
                break
            hostd.order(
                [f'provoke {m_tap} {flow(s)} {s[0]}' for s in stray[mother]]
                + [f'provoke {d_tap} {flow(s)} {s[0]}' for s in stray[daughter]]
            )
            time.sleep(0.6)
        say(
            f'after {rounds} rounds, copies left over:',
            {k: len(v) for k, v in stray.items()},
            '|',
            inside(daughter, '/newborn', 'release', FAMILY_IP),
        )
    vx('point', 'remove', point)
    say('point removed while the daughter runs')
    return daughter


class Said:
    """A command inside a machine, and its output so far. It runs detached, so it survives a restart of virtax's
    worker."""

    n = 0

    def __init__(self, m, *w):
        Said.n += 1
        self.m, self.log, self.lines = m, f'/tmp/said{Said.n}', []
        inside(m, 'sh', '-c', f'setsid {" ".join(w)} > {self.log} 2>&1 < /dev/null &')

    def read(self):
        self.lines = inside(self.m, 'cat', self.log, check=False).splitlines()
        return self.lines

    def until(self, what, wait=60):
        t = time.monotonic()
        while not any(what in l for l in self.read()):
            if time.monotonic() - t > wait:
                sys.exit(f'waited for {what!r}: {self.lines[-5:]}')
            time.sleep(0.1)


clean()
hostd = None
try:
    network = made('network', 'create')
    first = made('disk', 'from-image', 'public.ecr.aws/docker/library/busybox:1.37')
    vx('disk', 'wait', first)
    second = made('disk', 'copy', first)
    vx('disk', 'wait', second)
    p = made(
        'machine',
        'create',
        first,
        '--name',
        'mother',
        '--net',
        f'eth0={network}',
        '--',
        'sh',
        '-c',
        'while [ ! -e /go ]; do sleep 0.1; done; [ ! -x /bulk ] || /bulk serve 7003 & exec /server $(cat /go)',
    )
    c = made('machine', 'create', second, '--name', 'callers', '--net', f'eth0={network}', '--', 'sleep', '86400')
    for m in (p, c):
        vx('machine', 'wait', m, 'running')
    FAMILY_IP, C = address(p), address(c)
    door = tap(FAMILY_IP)
    assert door == tap_by_name(p), (door, tap_by_name(p))
    say(f'mother {p} at {FAMILY_IP}, tap {door}; callers {c} at {C}')
    for m, files in (
        (p, ['rig/server', 'guest/newborn'] + ['rig/bulk'] * bool(a.bulk)),
        (c, ['rig/callers', 'rig/upstream'] + ['rig/bulk'] * bool(a.bulk)),
    ):
        for f in files:
            vx('machine', 'fs', 'write', m, '/' + os.path.basename(f), '--input', f, '--mode', '755')
    up = Said(c, '/upstream')
    inside(p, 'sh', '-c', f'echo {C} > /go')
    target, base = FAMILY_IP, 7000
    if a.public:
        for port in (7000, 7002, 7003):
            vx('port', 'allocate', 'ports', 'tcp', '--port', str(port + 23000), '--to', f'{p}:eth0:{port}', *LABEL)
        target, base = PUBLIC, 30000
        time.sleep(1)
    hostd = Hostd()
    hostd.order([f'member {door} {FAMILY_IP} {door} {FAMILY_IP}'])
    print(re.search(r'tc:\n(.*?)\n\n', sh('sudo', 'bpftool', 'net', 'show', 'dev', door), re.S)[1])
    callers = Said(c, '/callers', str(a.talking), str(a.quiet), str(a.seconds), target, str(base))
    callers.until('connected')
    bulk = a.bulk and Said(c, '/bulk', 'call', target, str(base + 3), str(a.bulk), '8')
    if bulk:
        bulk.until('connected')
    time.sleep(2)
    say(f'callers connected to {target}:{base}')
    if a.capture:
        for i in range(2):
            t = time.monotonic()
            point = made('machine', 'capture', p)
            t1 = time.monotonic()
            vx('point', 'wait', point)
            say(
                f'capture {i + 1}: vx came back after {1000 * (t1 - t):.0f} ms, ready after '
                f'{1000 * (time.monotonic() - t):.0f} ms'
            )
        callers.until('FINAL', a.seconds + 40)
        print(callers.lines[-1])
        sys.exit()
    d = divide(p, 'daughter')
    youngest = d
    if a.restart_worker:
        show = lambda: [
            re.search(r'tc:\n(.*?)\n\n', sh('sudo', 'bpftool', 'net', 'show', 'dev', t), re.S)[1]
            for t in (door, tap(address(d)))
        ]
        was = show()
        sh('sudo', 'systemctl', 'restart', 'virtax-worker')
        say('the worker is restarted')
        t = time.monotonic()
        time.sleep(4)
        # How long it takes until it answers for its machines again differs a lot: 2 to 9 seconds were seen.
        while subprocess.run(['vx', 'machine', 'exec', c, '--', 'true'], capture_output=True).returncode:
            if time.monotonic() - t > 60:
                sys.exit('the worker does not answer a minute after its restart')
            time.sleep(0.2)
        say(f'it answers for its machines, {time.monotonic() - t:.1f} s after the restart')
        now = show()
        for x, y in zip(was, now):
            print('before:\n' + x + '\nafter:\n' + y)
        say(
            'machines:',
            {m['name']: m['phase'] for m in json.loads(vx('machine', 'list', *LABEL, '--json'))['machines']},
        )
    if a.twice:
        youngest = divide(d, 'granddaughter')
    if not a.abort and not a.skip:
        hostd.order([f'newcomers {tap(address(youngest))} {door}'])
        new = Said(c, '/callers', '6', '0', '2', target, str(base))
        new.until('connected')
        say(
            '6 newcomers sent to the youngest, who says:', inside(youngest, 'sh', '-c', 'nc 127.0.0.1 7001 < /dev/null')
        )
        new.until('FINAL')
        print('newcomers:', new.lines[-1])
    if bulk:
        bulk.until('BULK', 90)
        print(bulk.lines[-1])
    callers.until('FINAL', a.seconds + 40)
    print('\n'.join(l for l in callers.lines if 'connected' not in l)[-1500:])
    print('\n'.join(up.read()))
    print(hostd.stat())
finally:
    if hostd:
        hostd.p.stdin.close()
        hostd.p.wait()
    if not a.keep:
        clean()
