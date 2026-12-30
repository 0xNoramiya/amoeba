#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Measures how long callers receive nothing while their machine divides, and how long they wait for an answer,
separately for connections that moved and connections that stayed.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/pause.py [RUNS [CALLERS [HOLDS]]]
In each run new callers connect, the mother divides once, and every connection reports its longest silence and its
longest wait. Runs of the same length without a division come first, to show what the server and the callers do by
themselves. The callers send requests without a pause, and the server sends something unasked four times a second on
each connection. HOLDS is the amount of memory, in MiB, that the server fills and keeps."""

import collections, statistics, sys
from lab import *

RUNS, CALLERS, HOLDS = map(int, (sys.argv[1:] + ['10', '200', '0'][len(sys.argv) - 1 :])[:3])


def row(what, ms):
    ms = sorted(ms)
    at = lambda q: ms[min(len(ms) - 1, int(q * len(ms)))]
    print(f'  {what:<24}{at(0.5):8.0f}{at(0.99):8.0f}{ms[-1]:8.0f}   ({len(ms)})')


with Lab('pause', memory=f'{HOLDS + 1024}MiB', holds=HOLDS) as lab:
    lab.adopt()
    moved, stayed, alone, steps, shut, worst = (
        [],
        [],
        [],
        collections.defaultdict(list),
        [],
        [],
    )  # the first three hold pairs of silence and wait

    def told(callers):
        inside(lab.outside, 'killall', '-USR2', 'callers')
        return [w.split(':') for w in callers.until(' told').split()[1:-1]]

    # The first division only shows how long a run takes. Its result does not count.
    callers = lab.callers(CALLERS, 0, 600)
    t = time.monotonic()
    time.sleep(1)
    it = amoeba('divide', lab.mother)
    time.sleep(2.5)
    long = time.monotonic() - t
    inside(lab.outside, 'killall', '-KILL', 'callers')
    amoeba('retire', it['daughter'], '--drain')
    for run in range(max(3, RUNS // 2)):
        callers = lab.callers(CALLERS, 0, 600)
        time.sleep(long)
        alone += [(int(s), int(w)) for _, s, w in told(callers)]
        inside(lab.outside, 'killall', '-KILL', 'callers')
        time.sleep(1)
    lab.is_(
        f'nothing divides, {max(3, RUNS // 2)} times for {long:.1f} s: everybody tells',
        len(alone) == CALLERS * max(3, RUNS // 2),
        len(alone),
    )
    for run in range(RUNS):
        callers = lab.callers(CALLERS, 0, 600)
        time.sleep(1)
        it = amoeba('divide', lab.mother)
        time.sleep(2.5)
        hers = lab.hers(it['daughter'])
        said = told(callers)
        gone = [(int(s), int(w)) for port, s, w in said if int(port) in hers]
        rest = [(int(s), int(w)) for port, s, w in said if int(port) not in hers]
        lab.is_(
            f'run {run}: nobody is lost',
            (len(gone), len(rest)) == (it['moved'], it['stayed']) and len(said) == CALLERS and not it['remarks'],
            [len(gone), len(rest), it['remarks']],
        )
        moved += gone
        stayed += rest
        shut.append(it['gate_shut_ms'])
        worst.append(max(gone)[0])
        for step, ms in it['steps']:
            steps[step].append(ms)
        inside(lab.outside, 'killall', '-KILL', 'callers')
        amoeba('retire', it['daughter'], '--drain')
    print(f'  milliseconds                 p50     p99   worst   (of)')
    [
        row(f'{what}, {who}', [x[i] for x in all])
        for i, what in enumerate(('silence', 'wait'))
        for who, all in (('moved', moved), ('stayed', stayed), ('undivided', alone))
    ]
    row('gate shut', shut)
    print('  worst silence of each run:', ' '.join(map(str, sorted(worst))))
    print(
        '  steps, p50 and worst:', ', '.join(f'{k} {statistics.median(v):.1f} {max(v):.1f}' for k, v in steps.items())
    )
sys.exit(lab.end())
