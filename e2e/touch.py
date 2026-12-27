#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""How slow a machine's memory is to touch after virtax has taken a point of it. Nothing of Amoeba has a part in this:
one machine, one program, one `vx machine capture`. The program holds two pieces of memory of MIB each. Over and over it
reads a byte of every page of the first and writes a byte to every page of the second, and says how long each took.
  . ~/virtax-one/env; python3 e2e/touch.py [MIB]
KVM's own counters say how many faults the server took meanwhile. They are for the whole server, so no other machine may
run."""
import json, subprocess, sys, time

MIB = int(sys.argv[1]) if len(sys.argv) > 1 else 1024
IMAGE = 'public.ecr.aws/docker/library/python:3.13-alpine'
PROGRAM = f'''
import time
size = {MIB} << 20; ones = b"1" * (size >> 12)
def took(what):
    t = time.monotonic(); what(); return time.monotonic() - t
def write(to): to[::4096] = ones
t = time.monotonic(); first = bytearray(size); u = time.monotonic(); second = bytearray(size)
print("filled", u - t, time.monotonic() - u, time.time(), flush=True); write(first)
while True:
    print("round", took(lambda: first[::4096]), took(lambda: write(second)), time.time(), flush=True); time.sleep(0.5)
'''
PAGES = MIB * 256

def vx(*words): return subprocess.run(['vx', *words], check=True, capture_output=True, text=True, timeout=300).stdout
def made(*words): return json.loads(vx(*words[:2], '--json', *words[2:]))['id']
def faults(): return [int(it) for it in subprocess.run(['sudo', 'cat', '/sys/kernel/debug/kvm/pf_taken', '/sys/kernel/debug/kvm/pf_fixed'], check=True, capture_output=True, text=True).stdout.split()]
def said(): return [(l.split()[0], *map(float, l.split()[1:])) for l in vx('machine', 'logs', machine).splitlines() if l.startswith(('filled ', 'round ')) and len(l.split()) == 4]
def show(what, read, wrote): print(f'{what:>34}: {read * 1000:7.0f} ms for the first piece, {read * 1e6 / PAGES:5.1f} µs a page; {wrote * 1000:7.0f} ms for the second, {wrote * 1e6 / PAGES:5.1f} µs a page', flush=True)
def rounds(more):
    """Waits for as many more rounds, and gives them."""
    had = len(said())
    while len(said()) < had + more: time.sleep(0.5)
    return said()[had:]

if json.loads(vx('machine', 'list', '--json'))['machines']: sys.exit('another machine is there, and its faults would be counted too')
disk = made('disk', 'from-image', IMAGE); vx('disk', 'wait', disk)
machine = made('machine', 'create', disk, '--cpus', '2', '--memory', f'{2 * MIB + 1024}MiB', '--', 'python3', '-c', PROGRAM); points = []
try:
    vx('machine', 'wait', machine, 'running')
    while not said(): time.sleep(0.5)
    show('touched for the first time', *said()[0][1:3])
    for name in ('before the first point', 'before the second point'):
        for it in rounds(4)[-2:]: show(name, *it[1:3])
        before = faults(); had = len(said()); t = time.time(); points.append(made('machine', 'capture', machine)); called = time.time() - t; vx('point', 'wait', points[-1])
        print(f'a point: the call took {1000 * called:.0f} ms, and it was ready after {1000 * (time.time() - t):.0f} ms', flush=True)
        # The round that was under way at the capture is slow for a part of its pages, and the next one for the rest.
        while len(said()) < had + 4: time.sleep(0.5)
        for n, it in enumerate(said()[had:had + 4], 1): show(f'round {n} from the capture on', *it[1:3])
        taken, fixed = (now - then for now, then in zip(faults(), before)); print(f'KVM took {taken} faults meanwhile, and {fixed} of them ended with the page in place. Each piece has {PAGES} pages', flush=True)
finally:
    vx('machine', 'stop', machine, '--force', '--wait'); vx('machine', 'remove', machine); vx('disk', 'remove', disk)
    for it in points: vx('point', 'remove', it)
