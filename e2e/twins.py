#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests on real virtax whether two machines started from one point draw the same random numbers.

The machine runs an unmodified Node from public.ecr.aws/docker/library/node:22 that has already drawn some numbers, and
a program with a real BoringSSL (`bash rig/boring.sh` builds it). On an Intel processor BoringSSL mixes the processor's
random numbers into each draw, so copies differ without any help. On any other processor it does not. So the BoringSSL
program runs twice here: once as it is, and once with a setting that tells it that this processor has no random numbers
(RDRAND).
  . ~/virtax-one/env; python3 e2e/twins.py              copies as virtax makes them, then with `newborn fresh` run by
                                                        hand in one of them
  . ~/virtax-one/env; python3 e2e/twins.py --service    the machine has the guest service, and nothing is done by hand
"""

import json, os, re, subprocess, sys, time
import pb

os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
SERVICE = '--service' in sys.argv
LABEL = ['--label', 'amoeba.family=twins' + '-service' * SERVICE]
N = 130


def vx(*w, check=True, **k):
    r = subprocess.run(['vx', *w], capture_output=True, text=True, **k)
    if check and r.returncode:
        sys.exit(f'vx {" ".join(w)[:200]}: {r.stdout[-400:]}{r.stderr[-400:]}')
    return r.stdout


def made(kind, verb, *w):
    return json.loads(vx(kind, verb, *LABEL, '--json', *w))['id']


def inside(m, script):
    return vx('machine', 'exec', m, '--', 'sh', '-c', script).strip()


def clean():
    ours = lambda kind: [x['id'] for x in json.loads(vx(kind, 'list', *LABEL, '--json'))[kind + 's']]
    for m in ours('machine'):
        vx('machine', 'stop', '--force', '--wait', m, check=False)
        vx('machine', 'remove', m, check=False)
    for kind in ('point', 'disk', 'network'):
        for x in ours(kind):
            vx(kind, 'remove', x, check=False)


SERVER = r'''
const c = require('crypto');
c.randomUUID(); c.randomBytes(8); Math.random();
require('net').createServer(s => {
  s.on('error', () => {});
  let o = '';
  for (let i = 0; i < 130; i++)
    o += c.randomBytes(16).toString('hex') + ' ' + c.randomUUID() + ' ' + Math.random() + '\n';
  s.end(o);
}).listen(7001, '127.0.0.1', () => console.log('node', process.version, 'openssl', process.versions.openssl));
'''
ASK = (
    "node -e \"require('net').connect(7001,'127.0.0.1').pipe(process.stdout)\"; for it in told plain; do yes '' "
    "| head -130 > /tmp/$it; done; sleep 0.5; for it in told plain; do tail -130 /tmp/$it.log | sed s/^/$it' "
    "'/; done; echo kernel $(od -An -N16 -tx1 /dev/urandom | tr -d ' \\n')"
)


def draws(m):
    out = inside(m, ASK)
    rows = re.findall(r'^([0-9a-f]{32}) ([0-9a-f-]{36}) (\S+)$', out, re.M)
    assert len(rows) == N, out[-300:]
    boring = [re.findall(rf'^{it} ([0-9a-f]{{32}})$', out, re.M) for it in ('told', 'plain')]
    assert [len(b) for b in boring] == [N, N], out[-300:]
    return rows, boring, re.search(r'^kernel (\S+)', out, re.M)[1]


clean()
try:
    network = made('network', 'create')
    disk = made('disk', 'from-image', 'public.ecr.aws/docker/library/node:22')
    vx('disk', 'wait', disk)
    one = made(
        'machine',
        'create',
        disk,
        '--net',
        f'eth0={network}',
        *['--service', 'amoeba'] * SERVICE,
        '--',
        'sleep',
        '86400',
    )
    vx('machine', 'wait', one, 'running')
    for f in ('guest/newborn', 'rig/boring'):
        vx('machine', 'fs', 'write', one, '/' + os.path.basename(f), '--input', f, '--mode', '755')
    vx('machine', 'fs', 'write', one, '/s.js', input=SERVER)
    inside(
        one,
        (
            'setsid node /s.js > /tmp/node.log 2>&1 < /dev/null & export OPENSSL_ia32cap=~0x4000000000000000; for it '
            'in told plain; do mkfifo /tmp/$it; (setsid sleep 86400 > /tmp/$it 2> /dev/null &); setsid /boring < '
            '/tmp/$it > /tmp/$it.log 2>&1 & unset OPENSSL_ia32cap; done; sleep 1.5'
        ),
    )
    print(inside(one, 'cat /tmp/node.log; grep -m1 vendor_id /proc/cpuinfo'))
    draws(one)
    point = made('machine', 'capture', one)
    vx('point', 'wait', point)
    frozen = json.loads(vx('point', 'get', point, '--json'))['disks'][0]['disk']

    def start():
        d = made('disk', 'copy', frozen)
        vx('disk', 'wait', d)
        m = made('machine', 'create', d, '--point', point, '--net', f'eth0={network}')
        vx('machine', 'wait', m, 'running')
        SERVICE and print(m, pb.report(m))
        return m

    rows = []
    for title, before in (
        [('the guest service in both, nothing by hand', '')]
        if SERVICE
        else [('nothing done', ''), ('`newborn fresh` in the second', '/newborn fresh')]
    ):
        a, b = start(), start()
        said = inside(b, before) if before else ''
        (x, xw, xk), (y, yw, yk) = draws(a), draws(b)
        same = lambda i: sum(p[i] == q[i] for p, q in zip(x, y))
        alike = lambda i: sum(p == q for p, q in zip(xw[i], yw[i]))
        rows.append(
            f'| {title} | {same(0)} of {N} | {same(1)} of {N} | {same(2)} of {N} | {alike(0)} of {N} | {alike(1)} '
            f'of {N} | {"yes" if xk == yk else "no"} |'
        )
        if said:
            print('newborn:', said)
        for m in (a, b):
            vx('machine', 'stop', '--force', '--wait', m)
            vx('machine', 'remove', m)
    print(
        (
            '\n| Two machines from one point | same `randomBytes` | same `randomUUID` | same `Math.random` | same '
            'from BoringSSL, told of no RDRAND | same from BoringSSL as it is | `/dev/urandom` the same '
            '|\n|---|---|---|---|---|---|---|\n'
        )
        + '\n'.join(rows)
    )
finally:
    clean()
