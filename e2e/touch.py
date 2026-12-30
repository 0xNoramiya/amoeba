#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Measures how slow the first access to a machine's memory is after virtax has taken a point of the machine, in the
machine itself and in a copy started from the point. Amoeba is not involved: only one program, `vx machine capture` and
`vx machine create`. The program holds three pieces of memory of MIB MiB each. On request it accesses one byte in every
page of a piece and prints how long that took. The first piece is only read, the second only written, the third read and
then written.
  . ~/virtax-one/env; python3 e2e/touch.py [MIB]
KVM's own counters show how many page faults the server took for each of these steps, and how often it made all
processors of a machine flush their TLBs. They cover the whole server. So no other machine may run, and one of the two
machines here is idle while the other is measured."""

import json, subprocess, sys, time

MIB = int(sys.argv[1]) if len(sys.argv) > 1 else 512
IMAGE = 'public.ecr.aws/docker/library/python:3.13-alpine'
STEPS = {
    'read': 'read, the first piece',
    'write': 'written and not read before, the second',
    'then-read': 'read, the third',
    'then-write': 'written after it was read, the third',
}
PROGRAM = f'''
import os, time
size = {MIB} << 20; ones = b"1" * (size >> 12); pieces = []
def read(piece): piece[::4096]
def write(piece): piece[::4096] = ones
def took(what, *of):
    t = time.monotonic(); what(*of); return time.monotonic() - t
for n in range(3): print("filled", took(lambda: pieces.append(bytearray(size))), flush=True)
write(pieces[0])
steps = {{"read": (read, 0), "write": (write, 1), "then-read": (read, 2), "then-write": (write, 2)}}
while True:
    if not os.path.exists("/go"): time.sleep(0.02); continue
    word = open("/go").read(); os.remove("/go"); what, n = steps[word]
    print(word, took(what, pieces[n]), flush=True)
'''
PAGES = MIB * 256


def vx(*words):
    return subprocess.run(['vx', *words], check=True, capture_output=True, text=True, timeout=300).stdout


def made(*words):
    return json.loads(vx(*words[:2], '--json', *words[2:]))['id']


def faults():
    return [
        int(it)
        for it in subprocess.run(
            [
                'sudo',
                'cat',
                *(f'/sys/kernel/debug/kvm/{it}' for it in ('pf_taken', 'pf_fixed', 'remote_tlb_flush_requests')),
            ],
            check=True,
            capture_output=True,
            text=True,
        ).stdout.split()
    ]


def said(m):
    return [
        l.split() for l in vx('machine', 'logs', m).splitlines() if l.split() and l.split()[0] in (*STEPS, 'filled')
    ]


def touch(m, title, times=2):
    """Makes the program in `m` go through all steps `times` times, and prints the results."""
    print(
        f'\n{title}\n{"":>42}{"ms":>9}{"µs a page":>11}{"faults a page: taken":>22}{("that put a page in place"):>26}{
            "flushes a page":>16}',
        flush=True,
    )
    for n in range(times):
        for step, words in STEPS.items():
            had = len(said(m))
            before = faults()
            vx('machine', 'exec', m, '--', 'sh', '-c', f'printf {step} > /go.new; mv /go.new /go')
            while len(told := said(m)) <= had:
                time.sleep(0.2)
            taken, fixed, flushed = ((now - then) / PAGES for now, then in zip(faults(), before))
            s = float(told[-1][1])
            print(
                f'{words if not n else "again":>42}{s * 1000:>9.0f}{s * 1e6 / PAGES:>11.1f}{taken:>22.2f}'
                f'{fixed:>26.2f}{flushed:>16.2f}',
                flush=True,
            )


def point(m):
    t = time.monotonic()
    it = made('machine', 'capture', m)
    called = time.monotonic() - t
    vx('point', 'wait', it)
    print(
        (
            f'\na point: the call took {1000 * called:.0f} ms, and it was ready after '
            f'{1000 * (time.monotonic() - t):.0f} ms'
        ),
        flush=True,
    )
    return it


if json.loads(vx('machine', 'list', '--json'))['machines']:
    sys.exit('another machine is there, and its faults would be counted too')
print(f'{vx("version").strip()} Each piece has {PAGES} pages', flush=True)
machines, disks, points = [], [], []
try:
    disks.append(made('disk', 'from-image', IMAGE))
    vx('disk', 'wait', disks[0])
    machines.append(
        first := made(
            'machine',
            'create',
            disks[0],
            '--cpus',
            '2',
            '--memory',
            f'{3 * MIB + 1024}MiB',
            '--',
            'python3',
            '-c',
            PROGRAM,
        )
    )
    vx('machine', 'wait', first, 'running')
    while len(said(first)) < 3:
        time.sleep(0.2)
    print(
        'touched for the first time ever:',
        ', '.join(f'{float(it[1]) * 1e6 / PAGES:.1f}' for it in said(first)),
        'µs a page',
    )
    touch(first, 'THE MACHINE, before any point', 1)
    points.append(point(first))
    touch(first, 'THE MACHINE, after a point')
    points.append(point(first))
    disks.append(made('disk', 'copy', json.loads(vx('point', 'get', points[-1], '--json'))['disks'][0]['disk']))
    vx('disk', 'wait', disks[1])
    machines.append(copy := made('machine', 'create', disks[1], '--point', points[-1]))
    vx('machine', 'wait', copy, 'running')
    vx('machine', 'exec', copy, '--', 'true')
    time.sleep(3)
    touch(copy, 'THE COPY, started from a second point. The machine sits still, with every page still in place')
    touch(first, 'THE MACHINE, after that second point, with the copy there')
finally:
    for m in machines:
        vx('machine', 'stop', m, '--force', '--wait')
        vx('machine', 'remove', m)
    for kind, them in (('disk', disks), ('point', points)):
        for it in them:
            vx(kind, 'remove', it)
