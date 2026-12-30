#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Divides a running machine twice while callers stay connected, and reports what became of every connection.

Three or four emulated machines: a host with Amoeba's eBPF on its taps, and guests that are real copies of one
another's memory (a QEMU snapshot restored beside its source). It needs no KVM. It is slow, and its times mean nothing.

  divide.py                      divide, then divide the daughter, then send newcomers to the youngest member
  divide.py --once --skip STEP   leave one step out, to see what it is for: gate, address, arp or reap
  divide.py --abort              the daughter dies before the gate opens: every caller stays with the mother
"""

import argparse, os, re, shutil, socket, subprocess, sys, time

here = os.path.dirname(os.path.abspath(__file__))
work = os.path.join(here, 'out', 'run')
a = argparse.ArgumentParser()
a.add_argument('--talking', type=int, default=60)
a.add_argument('--quiet', type=int, default=20)
a.add_argument('--skip', choices=['gate', 'address', 'arp', 'reap'], default='')
a.add_argument('--once', action='store_true')
a.add_argument('--abort', action='store_true')
a = a.parse_args()
kernel = next(p for p in sorted(('/boot/' + f for f in os.listdir('/boot') if f.startswith('vmlinuz-')), reverse=True))
FAMILY, HOST = '10.64.0.2', '10.64.0.1'
running = []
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
    # guest_announce=off: QEMU would otherwise ask a restored guest to announce itself, and Linux 7.0 can hang forever
    # if its network is taken down at that moment (docs/evidence/m10/rig-hang.txt). virtax does not offer it either.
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
        t, b = time.time(), b''
        try:
            s.sendall(b'\necho UP-$((40+2))\n')
            while time.time() - t < 2 and b'UP-42' not in b:
                try:
                    b += s.recv(65536)
                except socket.timeout:
                    pass
        except OSError:
            time.sleep(0.2)  # QEMU sometimes drops the serial line of a machine that is still starting: ask again
        s.close()
        if b'UP-42' in b:
            return
    sys.exit(name + ' did not boot: ' + open(name + '.log').read())


def orders(lines):
    for i in range(0, len(lines), 40):
        run('h', "cat > /tmp/o <<'E'\n" + '\n'.join(lines[i : i + 40]) + '\nE\ncat /tmp/o > /tmp/orders')


def sockets(name):
    return {
        (m[1], int(m[2]), m[3], int(m[4]))
        for m in re.finditer(r'([\d.]+):(\d+) ([\d.]+):(\d+)', run(name, '/newborn sockets'))
    }


def flow(s):
    return f'{s[2]}:{s[3]}:{s[1]}'


def say(*w):
    print(f'{time.time() - t0:7.1f}s ', *w, flush=True)


def divide(mother, mother_tap, daughter, tap, own, was, fake):
    before = {s for s in sockets(mother) if s[1] in (7000, 7002)}
    moved = set(sorted(before)[1::2])
    point = f'{daughter}.point'
    if a.skip != 'gate':
        orders([f'gate {tap} {flow(s)} {FAMILY}' for s in moved])
    say(
        f'{mother} has {len(before)} callers, {len(moved)} will move;',
        'gate closed for them' if a.skip != 'gate' else 'NO GATE',
    )
    monitor(mother, 'stop')
    monitor(mother, f'migrate "exec:cat > {point}"')
    while 'completed' not in monitor(mother, 'info migrate'):
        time.sleep(0.05)
    monitor(mother, 'cont')
    boot(daughter, 'g', [(f'{daughter}.net', f'h{tap[-1]}.net', fake)], 96, point)
    while 'inmigrate' in monitor(daughter, 'info status'):
        time.sleep(0.05)
    monitor(daughter, 'cont')
    ready(daughter)
    say(f'{daughter} runs from a point of {mother}')
    # What virtax's init does in a machine started from a point, before it calls the guest services.
    run(
        daughter,
        (
            f'ip link set eth0 down; ip link set eth0 address 02:00:0a:40:00:0{own[-1]}; ip addr del {was}/32 dev '
            f'eth0; ip addr add {own}/32 dev eth0; ip link set eth0 up; ip route add {HOST} dev eth0; ip route add '
            f'default via {HOST} dev eth0'
        ),
    )
    orders([f'tap {tap} {own}'])
    if a.abort:
        running.pop().kill()
        orders([f'free {tap} {flow(s)} {s[0]}' for s in moved])
        say(f'{daughter} died; the gate is lifted and {mother} has {len(sockets(mother))} connections')
        return moved
    # What Amoeba's guest service does on the hook.
    if a.skip == 'arp':
        run(daughter, f'ip addr add {FAMILY}/32 dev lo')
    elif a.skip != 'address':
        say(f'{daughter}:', run(daughter, f'/newborn hold {FAMILY}'))
    say(f'{daughter}:', run(daughter, '/newborn fresh'))
    inherited = sockets(daughter)
    orders([f'member {tap} {own} eth0 {FAMILY}'] + [f'own {tap} {flow(s)} {FAMILY}' for s in moved])
    say(f'gate open; {daughter} inherited {len(inherited)} connections, {len(moved)} are hers')
    if a.skip == 'reap':
        time.sleep(8)
        say(
            'nobody provoked them; copies left over:',
            {mother: len(sockets(mother) & moved), daughter: len(sockets(daughter) & (inherited - moved))},
        )
    else:
        for _ in range(4):
            stray = {mother: sockets(mother) & moved, daughter: sockets(daughter) & (inherited - moved)}
            if not any(stray.values()):
                break
            orders(
                [f'provoke {mother_tap} {flow(s)} {s[0]}' for s in stray[mother]]
                + [f'provoke {tap} {flow(s)} {s[0]}' for s in stray[daughter]]
            )
            time.sleep(1.5)
        say(
            'copies left over:', {k: len(v) for k, v in stray.items()}, '|', run(daughter, f'/newborn release {FAMILY}')
        )
    return moved


t0 = time.time()
try:
    boot('h', 'h', [(f'h{i}.net', f'{g}.net', f'02:00:0a:40:00:f{i}') for i, g in enumerate('pde')], 192)
    boot('p', 'g', [('p.net', 'h0.net', '02:00:0a:40:00:02')], 96)
    ready('h')
    ready('p')
    print(run('h', 'cat /tmp/hostd.log').strip())
    orders(['tap eth0 10.64.0.2', 'member eth0 10.64.0.2 eth0 10.64.0.2'])
    time.sleep(2)
    a.once |= a.abort
    long = 45 if a.once else 90
    run('h', f'/callers {a.talking} {a.quiet} {long} > /tmp/callers.log 2>&1 &')
    while 'connected' not in run('h', 'cat /tmp/callers.log'):
        time.sleep(0.5)
    time.sleep(4)
    say('callers connected')
    divide('p', 'eth0', 'd', 'eth1', '10.64.0.3', '10.64.0.2', '02:00:0a:40:00:02')
    if not a.once:
        divide('d', 'eth1', 'e', 'eth2', '10.64.0.4', '10.64.0.3', '02:00:0a:40:00:02')
        orders(['newcomers eth2 eth0'])
        run('h', '/callers 6 0 4 > /tmp/new.log 2>&1 &')
        time.sleep(3)
        for name, ip in (('p', '10.64.0.2'), ('d', '10.64.0.3'), ('e', '10.64.0.4')):
            say(name, 'with 6 newcomers sent to e:', run('h', f'nc {ip} 7001 < /dev/null'))
    while 'FINAL' not in run('h', 'tail -1 /tmp/callers.log'):
        time.sleep(1)
    print('\n' + run('h', 'grep -v connected /tmp/callers.log | tail -6').strip())
    if not a.once:
        print('newcomers:', run('h', 'tail -1 /tmp/new.log').strip())
    print(run('h', 'cat /tmp/upstream.log').strip())
    orders(['stat'])
    print(run('h', 'grep STAT /tmp/hostd.log | tail -1').strip())
finally:
    for r in running:
        r.kill()
