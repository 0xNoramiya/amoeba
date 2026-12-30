#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests the guest service on real virtax, without amoebad. The mother gets the family address, the daughter knows it
from birth, and the program's own command `on_born` runs where the program runs.
  . ~/virtax-one/env; python3 e2e/service.py
"""

import json, os, subprocess, sys, time
import pb

LABEL = ['--label', 'amoeba.family=service']
bad = 0


def vx(*w, check=True):
    r = subprocess.run(['vx', *w], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if check and r.returncode:
        sys.exit(f'vx {" ".join(w)[:200]}: {r.stdout[-400:]}{r.stderr[-400:]}')
    return r.stdout


def made(kind, verb, *w):
    return json.loads(vx(kind, verb, *LABEL, '--json', *w))['id']


def inside(m, *w):
    return vx('machine', 'exec', m, '--', *w).strip()


def is_(what, ok, seen=''):
    global bad
    bad += not ok
    print(f'{"pass" if ok else "FAIL"}: {what}' + (f': {seen}' if seen != '' else ''), flush=True)


def clean():
    ours = lambda kind: [x['id'] for x in json.loads(vx(kind, 'list', *LABEL, '--json'))[kind + 's']]
    for m in ours('machine'):
        vx('machine', 'stop', '--force', '--wait', m, check=False)
        vx('machine', 'remove', m, check=False)
    for kind in ('point', 'disk', 'network'):
        for x in ours(kind):
            vx(kind, 'remove', x, check=False)


SLOW = 1.5
clean()
try:
    network = made('network', 'create')
    disk = made('disk', 'from-image', 'public.ecr.aws/docker/library/busybox:1.37')
    vx('disk', 'wait', disk)
    config = json.dumps(
        {
            'on_born': [
                '/bin/sh',
                '-c',
                (
                    f'sleep {SLOW}; echo $AMOEBA_FAMILY $AMOEBA_GENERATION pid1=$(cat /proc/1/cmdline | tr "\\0" " ") '
                    f'> /tmp/on-born'
                ),
            ]
        }
    )
    mother = made(
        'machine',
        'create',
        disk,
        '--net',
        f'eth0={network}',
        '--service',
        'amoeba',
        '--config',
        f'amoeba={config}',
        '--',
        'sleep',
        '86400',
    )
    vx('machine', 'wait', mother, 'running')
    family = next(
        d['address']
        for d in json.loads(vx('machine', 'get', mother, '--json'))['shape']['devices']
        if d['kind'] == 'net'
    )
    is_('a machine nobody copied is not born', not pb.report(mother)['born'])
    OWN = '10.77.0.1'
    inside(mother, 'ip', 'addr', 'add', f'{OWN}/32', 'dev', 'lo')
    on_lo = lambda m: inside(m, 'ip', '-4', 'addr', 'show', 'dev', 'lo')
    said = pb.call(mother, 'Prepare', {1: family, 2: 1, 3: 60})
    is_('the mother takes the note', said.get(1, [0])[0] > 0, said)
    point = made('machine', 'capture', mother)
    vx('point', 'wait', point)
    frozen = json.loads(vx('point', 'get', point, '--json'))['disks'][0]['disk']
    is_('the mother has no report while she holds the note', not pb.report(mother)['born'])
    pb.call(mother, 'Release')
    is_('the mother keeps an address of her own on lo', OWN in on_lo(mother))

    def daughter():
        d = made('disk', 'copy', frozen)
        vx('disk', 'wait', d)
        t = time.monotonic()
        m = made('machine', 'create', d, '--point', point, '--net', f'eth0={network}')
        vx('machine', 'wait', m, 'running')
        took = time.monotonic() - t
        first = pb.report(m)
        return m, took, first

    m, took, first = daughter()
    print(
        f'  create until running {took:.2f} s with a birth that takes {SLOW} s; the first report says '
        f'born={first["born"]}'
    )
    is_(
        'running means the hook has run' if first['born'] else 'running does not wait for the hook',
        first['born'] == (took > SLOW),
        f'{took:.2f} s',
    )
    for _ in range(50):
        r = pb.report(m)
        if r['born']:
            break
        time.sleep(0.1)
    is_(
        'the daughter is born into the family',
        r['born'] and r['family'] == family and r['generation'] == 1 and not r['failed'],
        r,
    )
    is_(
        '/run/amoeba/born is there for the program',
        json.loads(inside(m, 'cat', '/run/amoeba/born')) == {'family': family, 'generation': 1},
    )
    said = inside(m, 'cat', '/tmp/on-born')
    is_('on_born ran where the program runs', said == f'{family} 1 pid1=sleep 86400', said)
    pb.call(m, 'Release')
    is_(
        'she holds the family address on lo, and keeps what her mother had there',
        family + '/32' in on_lo(m) and OWN in on_lo(m),
    )
    is_('and an address of her own', family not in inside(m, 'ip', '-4', 'addr', 'show', 'dev', 'eth0'))
    is_(
        'the mother is not born, and has no word of it',
        not pb.report(mother)['born'] and vx('machine', 'exec', mother, '--', 'ls', '/run/amoeba', check=False) == '',
    )
finally:
    clean()
print('pass' if not bad else f'{bad} failed')
sys.exit(bad > 0)
