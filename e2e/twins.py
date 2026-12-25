#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Milestone 2: what do two machines started from one point draw, on real virtax?

A warm Node from docker.io/library/node:22, unmodified, and a generator that marks its page the way BoringSSL does.
  . ~/virtax-one/env; python3 e2e/twins.py              copies as virtax makes them, then `newborn fresh` by hand in one
  . ~/virtax-one/env; python3 e2e/twins.py --service    the machine has the guest service, and nothing is done by hand
"""
import json, os, re, subprocess, sys, time
import pb
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
SERVICE = '--service' in sys.argv; LABEL = ['--label', 'amoeba.family=twins' + '-service' * SERVICE]; N = 130
def vx(*w, check=True, **k):
    r = subprocess.run(['vx', *w], capture_output=True, text=True, **k)
    if check and r.returncode: sys.exit(f'vx {" ".join(w)[:200]}: {r.stdout[-400:]}{r.stderr[-400:]}')
    return r.stdout
def made(kind, verb, *w): return json.loads(vx(kind, verb, *LABEL, '--json', *w))['id']
def inside(m, script): return vx('machine', 'exec', m, '--', 'sh', '-c', script).strip()
def clean():
    ours = lambda kind: [x['id'] for x in json.loads(vx(kind, 'list', *LABEL, '--json'))[kind + 's']]
    for m in ours('machine'): vx('machine', 'stop', '--force', '--wait', m, check=False); vx('machine', 'remove', m, check=False)
    for kind in ('point', 'disk', 'network'):
        for x in ours(kind): vx(kind, 'remove', x, check=False)

SERVER = r'''
const c = require('crypto'); c.randomUUID(); c.randomBytes(8); Math.random();
require('net').createServer(s => { s.on('error', () => {}); let o = ''; for (let i = 0; i < 130; i++) o += c.randomBytes(16).toString('hex') + ' ' + c.randomUUID() + ' ' + Math.random() + '\n'; s.end(o); }).listen(7001, '127.0.0.1', () => console.log('node', process.version, 'openssl', process.versions.openssl));
'''
ASK = "node -e \"require('net').connect(7001,'127.0.0.1').pipe(process.stdout)\"; echo > /tmp/w; sleep 0.3; echo wipes $(tail -1 /tmp/wipes.log); echo kernel $(od -An -N16 -tx1 /dev/urandom | tr -d ' \\n')"
def draws(m):
    out = inside(m, ASK); rows = re.findall(r'^([0-9a-f]{32}) ([0-9a-f-]{36}) (\S+)$', out, re.M); assert len(rows) == N, out[-300:]
    return rows, re.search(r'^wipes (\S+)', out, re.M)[1], re.search(r'^kernel (\S+)', out, re.M)[1]

clean()
try:
    network = made('network', 'create'); disk = made('disk', 'from-image', 'docker.io/library/node:22'); vx('disk', 'wait', disk)
    one = made('machine', 'create', disk, '--net', f'eth0={network}', *['--service', 'amoeba'] * SERVICE, '--', 'sleep', '86400'); vx('machine', 'wait', one, 'running')
    for f in ('guest/newborn', 'rig/wipes'): vx('machine', 'fs', 'write', one, '/' + os.path.basename(f), '--input', f, '--mode', '755')
    vx('machine', 'fs', 'write', one, '/s.js', input=SERVER)
    inside(one, 'setsid node /s.js > /tmp/node.log 2>&1 < /dev/null & mkfifo /tmp/w; (setsid sleep 86400 > /tmp/w &); setsid /wipes < /tmp/w > /tmp/wipes.log & sleep 1.5; echo > /tmp/w')
    print(inside(one, 'cat /tmp/node.log')); draws(one)
    point = made('machine', 'capture', one); vx('point', 'wait', point); frozen = json.loads(vx('point', 'get', point, '--json'))['disks'][0]['disk']
    def start():
        d = made('disk', 'copy', frozen); vx('disk', 'wait', d); m = made('machine', 'create', d, '--point', point, '--net', f'eth0={network}'); vx('machine', 'wait', m, 'running'); SERVICE and print(m, pb.report(m)); return m
    rows = []
    for title, before in [('the guest service in both, nothing by hand', '')] if SERVICE else [('nothing done', ''), ('`newborn fresh` in the second', '/newborn fresh')]:
        a, b = start(), start(); said = inside(b, before) if before else ''
        (x, xw, xk), (y, yw, yk) = draws(a), draws(b); same = lambda i: sum(p[i] == q[i] for p, q in zip(x, y))
        rows.append(f'| {title} | {same(0)} of {N} | {same(1)} of {N} | {same(2)} of {N} | {"yes" if xw == yw else "no"} | {"yes" if xk == yk else "no"} |')
        if said: print('newborn:', said)
        for m in (a, b): vx('machine', 'stop', '--force', '--wait', m); vx('machine', 'remove', m)
    print('\n| Two machines from one point | same `randomBytes` | same `randomUUID` | same `Math.random` | BoringSSL-like page the same | `/dev/urandom` the same |\n|---|---|---|---|---|---|\n' + '\n'.join(rows))
finally: clean()
