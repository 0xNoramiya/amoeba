#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests on real virtax that one member can answer a caller's SYN and another can serve the connection from the first
data on.

Machines copied from each other share the kernel's secret for SYN cookies. The daemon divides a machine, and then this
script takes the place of both the caller and Amoeba's BPF programs. It sends the caller's packets directly into the
taps it chooses, past the programs, and reads each member's answers at that member's tap. It changes no byte of an
answer.
  . ~/virtax-one/env; bash rig/images.sh; python3 e2e/one-port.py          two members, and then four
  . ~/virtax-one/env; bash rig/images.sh; python3 e2e/one-port.py cold     divided before the first cookie was made
  . ~/virtax-one/env; bash rig/images.sh; python3 e2e/one-port.py again    callers that close last dial again from the
                                                                           same port at once, first with the kernel's
                                                                           default settings, then without TIME_WAIT
"""

import json, random, re, select, socket, struct, subprocess, sys, time
from collections import Counter

PORT, QUIET, FOR = 8080, 8081, 150


# The code down to `play` runs as root and takes the place of the callers at the taps.
def total(b):
    b += b'\0' * (len(b) % 2)
    s = sum(struct.unpack(f'!{len(b) // 2}H', b))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return ~s & 0xFFFF


class Tap:
    def __init__(self, it):
        self.name, self.tap, self.hardware = it['name'], it['tap'], bytes([2, 0, *map(int, it['address'].split('.'))])
        name = socket.if_indextoname(self.tap)
        self.wire = socket.socket(socket.AF_PACKET, socket.SOCK_RAW, socket.htons(3))
        self.wire.bind((name, 3))
        self.wire.setsockopt(263, 20, 1)  # PACKET_QDISC_BYPASS: packets into the machine skip every program

    def say(self, segment):
        self.wire.send(self.hardware + bytes([2, 0, 10, 64, 0, 1, 8, 0]) + segment)


class Callers:
    """`family` is the address that all members hold, `me` an address that no machine has."""

    def __init__(self, family, me, first=20000):
        self.at, self.me, self.port = socket.inet_aton(family), socket.inet_aton(me), first

    def segment(self, to, seq, ack, flags, options=b'', data=b''):
        options += b'\1' * (-len(options) % 4)
        head = (
            struct.pack(
                '!HHIIBBHHH',
                self.port,
                to,
                seq & 0xFFFFFFFF,
                ack & 0xFFFFFFFF,
                5 + len(options) // 4 << 4,
                flags,
                64240,
                0,
                0,
            )
            + options
            + data
        )
        head = (
            head[:16]
            + struct.pack('!H', total(self.me + self.at + struct.pack('!BBH', 0, 6, len(head)) + head))
            + head[18:]
        )
        ip = struct.pack(
            '!BBHHHBBH4s4s', 0x45, 0, 20 + len(head), random.getrandbits(16), 0x4000, 64, 6, 0, self.me, self.at
        )
        return ip[:10] + struct.pack('!H', total(ip)) + ip[12:] + head

    def heard(self, taps, wait):
        """The next segment a machine sends to this caller: tap, sequence and acknowledgment number, flags, timestamp,
        data."""
        end = time.monotonic() + wait
        while (left := end - time.monotonic()) > 0:
            for tap in taps:
                if tap.wire not in select.select([t.wire for t in taps], [], [], left)[0]:
                    continue
                frame, came = tap.wire.recvfrom(1 << 17)
                if came[2] == 4 or frame[12:14] != b'\x08\0' or frame[23] != 6 or frame[30:34] != self.me:
                    continue
                ip = frame[14:]
                tcp = ip[20 : struct.unpack('!H', ip[2:4])[0]]
                if struct.unpack('!H', tcp[2:4])[0] != self.port:
                    continue
                seq, ack, off, flags = struct.unpack('!IIBB', tcp[4:14])
                off = (off >> 4) * 4
                options, clock = tcp[20:off], None
                while options and options[0]:
                    if options[0] == 1:
                        options = options[1:]
                        continue
                    if options[0] == 8:
                        clock = struct.unpack('!I', options[2:6])[0]
                    options = options[options[1] :]
                return tap, seq, ack, flags, clock, tcp[off:]

    def call(self, asked, answers, serves, room, to=PORT):
        """Sends a SYN to all of `asked`. The caller accepts the answer of `answers`, and `serves` gets the first
        data."""
        self.port, self.late = self.port + 1 if self.port < 60000 else 20000, []
        first = random.getrandbits(32)
        now = lambda: int(time.time() * 1000) & 0xFFFFFFFF
        said = {}
        for tap in asked:
            tap.say(self.segment(to, first, 0, 2, b'\2\4\5\xb4\4\2\x08\n' + struct.pack('!II', now(), 0) + b'\1\3\3\7'))
        while len(said) < len(asked) and (it := self.heard(asked, 1)):
            if it[3] & 0x12 == 0x12:
                said[it[0].name] = it
        if answers.name not in said:
            return 'no answer to the SYN', said
        _, theirs, _, _, clock, _ = said[answers.name]
        request = f'GET /room/{room} HTTP/1.1\r\n\r\n'.encode()
        body, tries, back = b'', 0, False
        owner = [
            *self.at,
            *self.me,
            *struct.pack('!HH', self.port, to),
        ]  # without this entry the daemon would take the connection for a stray
        subprocess.run(
            [
                'bpftool',
                'map',
                'update',
                'pinned',
                '/sys/fs/bpf/amoeba/OWNERS',
                'key',
                *map(str, owner),
                'value',
                *map(str, struct.pack('=IIQQ', serves.tap, 0, time.clock_gettime_ns(time.CLOCK_MONOTONIC), 0)),
            ],
            check=True,
        )
        mine, wanted = first + 1, theirs + 1
        ask = lambda: self.segment(
            to, first + 1, theirs + 1, 0x18, b'\1\1\x08\n' + struct.pack('!II', now(), clock or 0), request
        )
        serves.say(ask())
        mine += len(request)
        while True:
            it = self.heard([serves], 0.5)
            if not it:
                if (tries := tries + 1) > 4:
                    return 'silence', said
                serves.say(
                    ask()
                    if not body
                    else self.segment(to, mine, wanted, 0x10, b'\1\1\x08\n' + struct.pack('!II', now(), clock or 0))
                )
                continue
            _, seq, _, flags, stamp, data = it
            if flags & 4:
                return 'reset', said
            if stamp is not None:
                self.late.append(now() - stamp & 0xFFFFFFFF)
            # A real caller discards a segment whose timestamp goes backwards.
            if stamp is not None and clock is not None and (stamp - clock & 0xFFFFFFFF) >> 31:
                back = True
            elif stamp is not None:
                clock = stamp
            if data and seq == wanted & 0xFFFFFFFF:
                body += data
                wanted += len(data)
            ends = flags & 1 and seq + len(data) & 0xFFFFFFFF == wanted & 0xFFFFFFFF
            serves.say(
                self.segment(
                    to,
                    mine,
                    wanted + bool(ends),
                    0x11 if ends else 0x10,
                    b'\1\1\x08\n' + struct.pack('!II', now(), clock or 0),
                )
            )
            if ends:
                return (
                    'the clock ran back'
                    if back
                    else 'served'
                    if re.fullmatch(b'asked=' + re.escape(request.split(bytes([13]))[0]) + rb'\nagain=\d+ x+', body)
                    and len(body.split(b'\n')[1]) == 20000
                    else 'wrong'
                ), said


def signed(it):
    return (it & 0xFFFFFFFF ^ 0x80000000) - 0x80000000


def behind(said, one, other):
    return signed(said[one][4] - said[other][4])


def clocks(callers, taps):
    """How many ms each member's clock is behind the first one's, by the timestamps on an established connection: the
    answer to a SYN contains the time only in steps of 64 ms. All members are measured from the same port, because a
    kernel may start its timestamps at another value for each connection."""
    rows = []
    for n in range(9):
        port, row = callers.port, []
        for tap in taps:
            callers.port = port
            callers.call([tap], tap, tap, n)
            row.append(min(callers.late))
        rows.append([signed(it - row[0]) for it in row])
    return {tap.name: sorted(row[i] for row in rows)[4] for i, tap in enumerate(taps)}


def play(it):
    taps = [Tap(m) for m in it['members']]
    callers = Callers(it['family'], it['me'], it['first'])
    say = lambda *w: print(*w, flush=True)
    T0 = time.monotonic()
    bad = 0

    def is_(what, ok, seen):
        nonlocal bad
        bad += not ok
        say(f'{"pass" if ok else "FAIL"}: {what}: {seen}')

    all_ = lambda count, what: set(+count) == {what}
    if it['part'] == 'cold':
        for n in range(5):
            what, said = callers.call(taps, taps[1], taps[0], n)
            is_(
                'divided before the first cookie, each half has a secret of its own',
                what == 'reset' and len({v[1] for v in said.values()}) == 2,
                f'{what}, first numbers {[v[1] for v in said.values()]}',
            )
    if it['part'] == 'again':
        mother, daughter = taps
        first, went = (
            callers.port,
            {name: Counter() for name in ('daughter, then mother', 'mother, then daughter', 'daughter, then daughter')},
        )
        for turn in range(2):
            callers.port = first
            for n in range(150):
                name = list(went)[n % 3]
                what, _ = callers.call(
                    taps, daughter, {'mother': mother, 'daughter': daughter}[name.split(', then ')[turn]], n
                )
                went[name][what] += turn
        if it['tidy']:
            is_(
                'without TIME_WAIT the same port is served again, whoever has it',
                all(all_(count, 'served') for count in went.values()),
                {name: dict(+count) for name, count in went.items()},
            )
        else:
            is_(
                'as the kernel has it, some who dial again from the same port are reset',
                sum(count['reset'] for count in went.values()) > 0,
                {name: dict(+count) for name, count in went.items()},
            )
    if it['part'] == 'two':
        mother, daughter = taps
        went, same, late, cut = (
            {
                'the daughter answers, the mother serves': Counter(),
                'the mother answers, the daughter serves': Counter(),
            },
            Counter(),
            [],
            [],
        )
        while time.monotonic() - T0 < FOR:
            for (name, count), (answers, serves) in zip(went.items(), ((daughter, mother), (mother, daughter))):
                what, said = callers.call(taps, answers, serves, sum(count.values()))
                count[what] += 1
                if len(said) == 2:
                    same[said['mother'][1] == said['daughter'][1]] += 1
                    late.append(behind(said, 'mother', 'daughter'))
                if what == 'reset':
                    cut.append((round(time.monotonic() - T0, 1), answers.name))
            callers.call([mother], mother, mother, 1, QUIET)
            time.sleep(0.01)
        late.sort()
        say(f'{sum(map(lambda c: sum(c.values()), went.values()))} callers in {FOR} s, both members get every SYN')
        one, other = went
        is_(one, all_(went[one], 'served'), dict(went[one]))
        is_(
            f'{other}: that is no way',
            went[other]['the clock ran back'] > 0 and went[other]['reset'] > 0,
            dict(went[other]),
        )
        say('  the same first number from both:', dict(same))
        say(f"  the daughter's clock is behind the mother's by {late[len(late) // 2]} ms (median)")
        say('  reset at', cut)
        count = Counter(callers.call([mother], mother, daughter, n, QUIET)[0] for n in range(5))
        is_(f'at a port where she heard no SYN for {FOR} s the daughter refuses', all_(count, 'reset'), dict(count))
        count = Counter(callers.call(taps, daughter, daughter, n, QUIET)[0] for n in range(5))
        is_('and once both hear them again she does not', all_(count, 'served'), dict(count))
    if it['part'] == 'four':
        _, said = callers.call(taps, taps[0], taps[0], 0)
        late = clocks(callers, taps)
        say(
            'clocks behind the mother, in ms:',
            late,
            'and by their answers to one SYN:',
            {t.name: behind(said, 'mother', t.name) for t in taps},
        )
        last = max(taps, key=lambda t: late[t.name])
        say('the furthest behind is', last.name)
        went = {t.name: Counter() for t in taps}
        n = 0
        cut = []
        while time.monotonic() - T0 < 70:
            to = taps[n % 4]
            what, _ = callers.call(taps, last, to, n)
            went[to.name][what] += 1
            n += 1
            time.sleep(0.005)
            if what != 'served':
                cut.append((round(time.monotonic() - T0, 1), to.name, what))
        for name, count in went.items():
            is_(f'{last.name} answers, {name} serves', all_(count, 'served'), dict(count))
        if cut:
            say('  not served:', cut[:20], len(cut))
    return bad


if sys.argv[1:] == ['wire']:
    sys.exit(play(json.load(sys.stdin)))

from lab import *

what = (sys.argv[1:] or ['two'])[0]
cold = what == 'cold'


def wire(part, members, first=20000, tidy=False):
    here = lab.address.split('.')
    it = {
        'part': part,
        'members': members,
        'family': lab.address,
        'me': '.'.join(here[:3] + ['250']),
        'first': first,
        'tidy': tidy,
    }
    lab.bad += subprocess.run(['sudo', 'python3', __file__, 'wire'], input=json.dumps(it), text=True).returncode


with Lab('one-port-' + what) as lab:
    write(lab.mother, 'rig/asks')
    inside(
        lab.mother,
        'sh',
        '-c',
        (
            f'echo 2 > /proc/sys/net/ipv4/tcp_syncookies; cat /proc/sys/net/ipv4/tcp_syncookies; setsid /asks {PORT} '
            f'{QUIET} > /dev/null 2>&1 &'
        ),
    )
    time.sleep(0.5)
    if not cold:
        for port in (PORT, QUIET):
            lab.is_(
                'a caller is served, and a cookie made',
                'asked=GET /room/0'
                in inside(lab.outside, 'sh', '-c', f'echo "GET /room/0" | nc {lab.address} {port} | head -c 40'),
            )
    say(
        inside(
            lab.mother,
            'sh',
            '-c',
            'grep -h . /proc/sys/net/ipv4/tcp_syncookies /proc/sys/net/ipv4/tcp_timestamps; uname -r',
        )
    )
    say(amoeba('adopt', lab.mother, '--port', str(PORT), '--port', str(QUIET)))
    amoeba('divide', lab.mother)
    named = lambda names: [
        {'name': n, 'tap': m['tap'], 'address': m['address']} for n, m in zip(names, lab.family()['family']['members'])
    ]
    if what == 'again':
        wire('again', named(['mother', 'daughter']), 20000)
        for m in lab.members():
            inside(m, 'sh', '-c', 'echo 0 > /proc/sys/net/ipv4/tcp_max_tw_buckets')
        wire('again', named(['mother', 'daughter']), 21000, True)
    else:
        wire(what, named(['mother', 'daughter']))
    if what == 'two':
        daughter = lab.members()[1]
        amoeba('divide', daughter)
        amoeba('divide', lab.mother)
        wire('four', named(['mother', 'daughter', "the daughter's daughter", 'second daughter']), 47000)
    stat = lambda m: inside(
        m,
        'sh',
        '-c',
        (
            "awk '/^TcpExt:/ { if (!seen++) split($0, n); else for (i = 2; i <= NF; i++) if (n[i] ~ "
            "/^Syncookies|^TCPTimeWaitOverflow/) printf \"%s=%s \", n[i], $i }' /proc/net/netstat"
        ),
    )
    for m in lab.members():
        say(m, stat(m))
sys.exit(lab.end())
