# SPDX-License-Identifier: Apache-2.0
"""Just enough protobuf to talk to the guest service through `vx machine call`: varints, strings, repeated fields."""

import subprocess, sys


def varint(n):
    out = b''
    while n > 127:
        out += bytes([n & 127 | 128])
        n >>= 7
    return out + bytes([n])


def encode(fields):
    out = b''
    for number, value in fields.items():
        if isinstance(value, str):
            value = value.encode()
            out += varint(number << 3 | 2) + varint(len(value)) + value
        else:
            out += varint(number << 3) + varint(value)
    return out


def decode(b):
    """{field: [values]}: numbers for varints, bytes for the rest."""
    at, fields = 0, {}

    def number():
        nonlocal at
        n = shift = 0
        while True:
            x = b[at]
            at += 1
            n |= (x & 127) << shift
            shift += 7
            if x < 128:
                return n

    while at < len(b):
        key = number()
        kind = key & 7
        if kind == 0:
            value = number()
        else:
            n = {1: 8, 5: 4}.get(kind) or number()
            value = b[at : at + n]
            at += n
        fields.setdefault(key >> 3, []).append(value)
    return fields


def call(machine, method, fields={}):
    said = subprocess.run(
        ['vx', 'machine', 'call', machine, 'amoeba', '/amoeba.v1.Newborn/' + method],
        input=encode(fields),
        capture_output=True,
    )
    if said.returncode:
        sys.exit(f'{method}: {said.stderr.decode()}')
    return decode(said.stdout)


def report(machine):
    r = call(machine, 'Report')
    one = lambda n, none=0: r.get(n, [none])[0]
    return {
        'born': bool(one(1)),
        'family': one(2, b'').decode(),
        'generation': one(3),
        'borrowed': [x.decode() for x in r.get(4, [])],
        'processes': one(5),
        'wiped': one(6),
        'generators': one(7),
        'failed': [x.decode() for x in r.get(8, [])],
        'fresh': bool(one(11)),
        'stale': [x.decode() for x in r.get(12, [])],
    }
