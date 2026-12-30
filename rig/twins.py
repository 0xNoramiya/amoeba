#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Copies a running machine that has a warm Node in it, and compares the random numbers that the two draw afterwards."""

import os, re, shutil, socket, subprocess, sys, time

here = os.path.dirname(os.path.abspath(__file__))
work = os.path.join(here, 'out', 'twins')
running = []
kernel = next(p for p in sorted(('/boot/' + f for f in os.listdir('/boot') if f.startswith('vmlinuz-')), reverse=True))
shutil.rmtree(work, ignore_errors=True)
os.makedirs(work)
os.chdir(work)


def boot(name, image, links, memory, point=None):
    cmd = [
        'qemu-system-x86_64',
        '-M',
        'pc',
        '-accel',
        'tcg,thread=single',
        '-cpu',
        'max',
        '-m',
        str(memory),
        '-smp',
        '1',
        '-display',
        'none',
        '-nodefaults',
        '-no-reboot',
        '-kernel',
        kernel,
        '-initrd',
        f'../{image}.cpio.gz',
        '-append',
        'console=ttyS0 quiet mitigations=off',
        '-serial',
        f'unix:{name}.ser,server,nowait',
        '-monitor',
        f'unix:{name}.mon,server,nowait',
    ]
    for i, (mine, other, mac) in enumerate(links):
        cmd += [
            '-netdev',
            f'dgram,id=n{i},local.type=unix,local.path={mine},remote.type=unix,remote.path={other}',
            '-device',
            f'virtio-net-pci,netdev=n{i},mac={mac},mrg_rxbuf=off,csum=off,gso=off,'
            'guest_csum=off,guest_tso4=off,guest_tso6=off,guest_ecn=off,guest_ufo=off,guest_announce=off',
        ]
    if point:
        cmd += ['-incoming', f'exec:cat {point}']
    running.append(
        subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=open(name + '.log', 'w'), stderr=subprocess.STDOUT)
    )


def dial(path):
    for _ in range(400):
        s = socket.socket(socket.AF_UNIX)
        try:
            s.connect(path)
            s.settimeout(0.3)
            return s
        except OSError:
            s.close()
            time.sleep(0.05)
    sys.exit('nothing at ' + path)


def monitor(name, cmd):
    s = dial(name + '.mon')

    def read():
        b, t = b'', time.time()
        while not b.endswith(b'(qemu) ') and time.time() - t < 60:
            try:
                b += s.recv(65536)
            except socket.timeout:
                pass
        return b

    read()
    s.sendall(cmd.encode() + b'\n')
    b = read()
    s.close()
    return b.decode(errors='replace')


turn = 0


def run(name, cmd, wait=90):
    """Runs a command in a machine's shell, over its serial line."""
    global turn
    turn += 1
    s = dial(name + '.ser')
    s.sendall(f'\n{cmd}\necho END-$((1000+{turn}))\n'.encode())
    b, t, mark = b'', time.time(), f'END-{1000 + turn}'.encode()
    nudged = time.time()
    while mark not in b:
        if time.time() - t > wait:
            sys.exit(f'{name}: no answer to {cmd[:80]!r}: {b[-400:]!r}')
        try:
            b += s.recv(65536)
        except socket.timeout:
            pass
        # In a restored machine the last few characters can sit in the emulated serial port until more arrive.
        if time.time() - nudged > 2:
            s.sendall(b'\n')
            nudged = time.time()
    s.close()
    return b.decode(errors='replace').replace('\r', '').split(mark.decode())[0].replace('~ # ', '').strip()


def ready(name):
    for _ in range(60):
        s = dial(name + '.ser')
        s.sendall(b'\necho UP-$((40+2))\n')
        t, b = time.time(), b''
        while time.time() - t < 2 and b'UP-42' not in b:
            try:
                b += s.recv(65536)
            except socket.timeout:
                pass
        s.close()
        if b'UP-42' in b:
            return
    sys.exit(name + ' did not boot: ' + open(name + '.log').read())


def draws(name, n=130):
    out = run(name, f'i=0; while [ $i -lt {n} ]; do nc 127.0.0.1 7001 < /dev/null; i=$((i+1)); done', 200)
    return re.findall(r'^([0-9a-f]{32}) ([0-9a-f-]{36})$', out, re.M)


def wiped(name):
    return run(name, 'echo > /tmp/w; sleep 1; tail -1 /tmp/wipes.log')


def compare(title):
    a, b = draws('one'), draws('two')
    w = wiped('one') == wiped('two')
    print(
        (
            f'{title}: of {min(len(a), len(b))} draws, the same randomBytes '
            f'{sum(x[0] == y[0] for x, y in zip(a, b))}, the same UUID {sum(x[1] == y[1] for x, y in zip(a, b))}; '
            f'the BoringSSL-like one the same: {w}'
        ),
        flush=True,
    )


def twin():
    monitor('one', 'stop')
    monitor('one', 'migrate "exec:cat > point"')
    while 'completed' not in monitor('one', 'info migrate'):
        time.sleep(0.2)
    monitor('one', 'cont')
    boot('two', 'n', [], 1024, 'point')
    while 'inmigrate' in monitor('two', 'info status'):
        time.sleep(0.2)
    monitor('two', 'cont')
    ready('two')
    for name in ('one', 'two'):
        run(name, '/reseed ' + os.urandom(64).hex() + ' || echo not reseeded')


try:
    boot('one', 'n', [], 1024)
    ready('one')
    while 'openssl' not in run('one', 'cat /tmp/node.log'):
        time.sleep(1)
    print(run('one', 'cat /tmp/node.log'))
    draws('one', 3)
    wiped('one')
    twin()
    compare('kernel reseeded in both, as virtax does')
    running.pop().kill()
    running[-1:] and time.sleep(1)
    for f in ('two.ser', 'two.mon', 'point'):
        os.path.exists(f) and os.remove(f)
    twin()
    print('two:', run('two', '/newborn fresh'))
    compare('and newborn fresh in the second')
    print('two:', run('two', "/node /drain.js $(pidof node | tr ' ' '\\n' | tail -1)", 120))
    compare('and its cached UUIDs drained')
finally:
    for r in running:
        r.kill()
