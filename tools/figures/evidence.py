# SPDX-License-Identifier: Apache-2.0
"""Reads the raw outputs that the charts are drawn from. Every number in a chart, its caption and its table comes from
here. What a file is expected to hold is checked, so that a changed file is noticed and not drawn wrongly."""

import re
from pathlib import Path

HERE = Path(__file__).resolve().parents[2]
RAW = HERE / 'docs/evidence'

# The steps while the gate is shut, in their order (crates/amoebad/src/divide.rs).
AHEAD = ['estimated', 'searched', 'forgotten', 'written ahead', 'listed']
SHUT = ['gate', 'capture', 'point ready', 'disks', 'placed', 'running', 'born', 'admit', 'open']
AFTER = ['told', 'reap', 'release']


def read(name):
    return (RAW / name).read_text()


def one(pattern, text):
    """The only place that looks like this."""
    found = re.findall(pattern, text)
    assert len(found) == 1, f'{pattern!r} is there {len(found)} times'
    return found[0]


def seconds(clock):
    hours, minutes, rest = clock.split(':')
    return int(hours) * 3600 + int(minutes) * 60 + float(rest)


def at(q, values):
    """As e2e/pause.py and e2e/soak.py do it."""
    values = sorted(values)
    return values[min(len(values) - 1, int(q * len(values)))]


def pause(name, run=0):
    """The table that e2e/pause.py prints: p50, p99 and worst in ms, and of how many. Some files hold several runs."""
    text, rows = re.split(r'(?m)^.*milliseconds +p50 +p99 +worst +\(of\)$', read(name))[1 + run], {}
    for what in ('silence', 'wait'):
        for who in ('moved', 'stayed', 'undivided'):
            row = one(rf'(?m)^ +{what}, {who} +(\d+) +(\d+) +(\d+) +\((\d+)\)$', text)
            rows[what, who] = tuple(map(int, row))
    rows['gate'] = tuple(map(int, one(r'(?m)^ +gate shut +(\d+) +(\d+) +(\d+) +\((\d+)\)$', text)))
    rows['worst of each'] = [int(it) for it in one(r'worst silence of each run: ([\d ]+)', text).split()]
    steps = one(r'steps, p50 and worst: (.*)', text)
    rows['steps'] = {
        name: (float(p50), float(worst))
        for name, p50, worst in re.findall(r'([a-z ]+?) ([\d.]+) ([\d.]+)(?:, |$)', steps)
    }
    return rows


def divisions():
    """Each step of the 20 divisions of the pause test, in ms, from the daemon's journal."""
    all_, steps = [], None
    for line in read('m44/steps.txt').splitlines():
        if ' dividing ' in line:
            steps = {}
        elif it := re.fullmatch(r'\S+   ([a-z ]+): ([\d.]+) ms', line):
            steps[it[1]] = float(it[2])
        elif it := re.search(r' divided: .* the gate was shut for (\d+) ms', line):
            assert set(steps) == {*AHEAD, *SHUT, *AFTER}, f'other steps than we know: {sorted(steps)}'
            all_.append((int(it[1]), steps))
    assert len(all_) == 20
    return all_


def gates():
    """When each division of the soak ended, in seconds since midnight, and how long its gate was shut, in ms."""
    lines = read('m44/gates.txt').splitlines()
    found = [re.match(r'(\S+) divided: .* the gate was shut for (\d+) ms', it) for it in lines if it[0] != '#']
    return [(seconds(it[1]), int(it[2])) for it in found]


def soak():
    text = read('m42/soak.txt')
    done, p50, p99, worst = map(
        int, one(r'(\d+) divisions went through; gate shut p50 (\d+) ms, p99 (\d+) ms, worst (\d+) ms', text)
    )
    finals = re.findall(
        r'FINAL connections=(\d+) lost=(\d+) hung=(\d+) .* longest_silence=([\d.]+)s dialed=(\d+)', text
    )
    return {
        'done': done,
        'gate': (p50, p99, worst),
        'called off': int(one(r'(\d+) of 1000 divisions were called off', text)),
        'connections': sum(int(it[0]) for it in finals),
        'lost': sum(int(it[1]) + int(it[2]) for it in finals),
        'silence': max(float(it[3]) for it in finals),
        'dialed': sum(int(it[4]) for it in finals),
        'freezes': [
            (seconds(begin), float(long))
            for begin, long in re.findall(r'(?m)^freeze \d+: (\S+) to \S+ UTC, ([\d.]+) s', text)
        ],
    }


def ticks(run):
    """Second by second: (second, machines, players, ticks a second, longest silence)."""
    rows = [it.split('\t') for it in read(f'm44/ticks-{run}.txt').splitlines() if it[0].isdigit()]
    assert all(row[5:] == ['0', '0', '0'] for row in rows), 'somebody was lost, told something wrong or parted'
    return [(int(s), int(machines), int(players), float(rate), int(ms)) for s, machines, players, rate, ms, *_ in rows]


def demo(name):
    """What demo/demo.py says at its end: ticks a second in one machine and in eight, and the longest silence in ms."""
    text = read(name)
    eight, alone = one(r'8 machines make ([\d.]+) ticks a second; one made ([\d.]+)', text)
    silence = one(r'the longest silence of any player since the first division: (\d+) ms(?=\n)', text)
    lost = one(r'(?m)pass: 8 machines, and nobody was cut off.*"players": (\d+), "lost": 0', text)
    return float(alone), float(eight), int(silence), int(lost)


def without(name):
    """A division by hand with a step left out: what became of 80 connections, and the copies that were left."""
    text = read(name)
    final = one(r'(?m)^FINAL connections=80 lost=(\d+) hung=(\d+) wrong=0 quiet_unanswered=(\d+)', text)
    copies = one(r"copies left over: \{'\w+': (\d+), '\w+': (\d+)\}", text)
    return tuple(map(int, final)), tuple(map(int, copies))


def without_gate():
    """The same without the gate, five times on virtax 0.1.23: (cut off, heard nothing more) of each."""
    on_virtax, _ = read('m25/without-gate.txt').split('## sudo python3 rig/divide.py')
    found = re.findall(r'(?m)^FINAL connections=80 lost=(\d+) hung=(\d+)', on_virtax)
    assert len(found) == 5
    return [tuple(map(int, it)) for it in found]


def move():
    row = one(r'all moves: silence p50 (\d+), p99 (\d+), worst (\d+) \(of (\d+)\)', read('m23/move.txt'))
    return tuple(map(int, row))


def shake():
    """The handshake that demo/scenes.py recorded at the taps."""
    text = read('m37/scenes.txt')
    first, last = re.findall(r'answers with sequence number (\d+)', text)
    assert first == last, 'both halves answer with one number'
    return {
        'number': int(first),
        'next': int(one(r'the caller says GET /room/1, and goes on from (\d+)', text)),
        'port': int(one(r'the caller dials from port (\d+)', text)),
        'mother': int(one(r'mother +said (\d+) packets', text)),
        'daughter': int(one(r'daughter +said (\d+) packets', text)),
        'rooms': one(r'mother has rooms ([\d, ]+?)  +daughter has rooms ([\d, ]+)', text),
    }
