#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests what passes between two servers: the TCP and UDP ports that virtax's workers use among each other, in both
directions, and the largest packet that arrives unfragmented.
  python3 between.py hear ADDRESS                on one server: answers on every port that is free
  python3 between.py call ADDRESS-OF-THE-OTHER   on the other one
The ports, from virtax 0.1.21's source: TCP 7400 control API, 7401 nodes, 7402 replicas, 7403 workers and moves, 4420 an
NVMe target; UDP 6082 packets between machines (Geneve), 4789 only for EVPN fabrics. If another program already holds a
port, `hear` does not answer on it, and `call` still connects to it."""

import select, socket, struct, subprocess, sys, time

TCP, UDP = [7400, 7401, 7402, 7403, 4420], [6082, 4789, 40000]
what, address = sys.argv[1:3]

if what == 'hear':
    ears = []
    for kind, ports in ((socket.SOCK_STREAM, TCP), (socket.SOCK_DGRAM, UDP)):
        for port in ports:
            ear = socket.socket(socket.AF_INET, kind)
            ear.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                ear.bind((address, port))
            except OSError as why:
                print(f'port {port}: {why}')
                continue
            if kind == socket.SOCK_STREAM:
                ear.listen()
            ears.append(ear)
    print('listening', flush=True)
    while True:
        for ear in select.select(ears, [], [])[0]:
            if ear.type == socket.SOCK_STREAM:
                call, _ = ear.accept()
                call.sendall(b'here')
                call.close()
            else:
                said, caller = ear.recvfrom(65535)
                ear.sendto(struct.pack('!I', len(said)) + said[4:], caller)

if what == 'call':
    bad = 0

    def tell(ok, line):
        global bad
        bad += not ok
        print(f'{"pass" if ok else "FAIL"}: {line}')

    for port in TCP:
        t = time.monotonic()
        try:
            call = socket.create_connection((address, port), 3)
        except OSError as why:
            tell(False, f'tcp {port}: {why or "no answer"}')
            continue
        took = time.monotonic() - t
        call.settimeout(1)
        try:
            said = call.recv(9)
        except OSError:
            said = b''
        call.close()
        tell(
            True,
            f'tcp {port}: open after {took * 1e3:.1f} ms'
            + ('' if said == b'here' else ', by a program that was there'),
        )
    # Fragmentation is off, so the largest payload that arrives is the largest packet less 28 bytes of headers.
    DONT_FRAGMENT, PROBE = 10, 3

    def passes(port, size):
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as call:
            call.setsockopt(socket.IPPROTO_IP, DONT_FRAGMENT, PROBE)
            call.settimeout(0.5)
            call.connect((address, port))
            for _ in range(3):
                try:
                    call.send(bytes(size))
                    said = call.recv(65535)
                    return len(said) == size and struct.unpack('!I', said[:4])[0] == size
                except TimeoutError:
                    pass
                except OSError:
                    return False
        return False

    for port in UDP:
        if not passes(port, 100):
            tell(False, f'udp {port}: no answer')
            continue
        low, high = 100, 9000
        while high - low > 1:
            middle = (low + high) // 2
            low, high = (middle, high) if passes(port, middle) else (low, middle)
        tell(low + 28 >= 1500, f'udp {port}: answered, the largest packet that passes both ways has {low + 28} bytes')
    print(
        subprocess.run(['ping', '-c', '50', '-i', '0.05', '-q', address], capture_output=True, text=True)
        .stdout.strip()
        .split('\n')[-1]
    )
    print('pass' if not bad else f'{bad} failed')
    sys.exit(bad > 0)
