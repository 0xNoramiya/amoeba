#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""How long callers hear nothing while their machine divides, and how long they wait for an answer, apart for those who
moved and those who stayed.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/pause.py [RUNS [CALLERS [HOLDS]]]
In each run new callers connect, the mother divides once, and every connection tells its longest silence and its longest wait.
The server ticks 30 times a second on each, so a connection nothing happens to is silent for 33 ms.
HOLDS is how many MiB of memory the server fills and keeps."""
import collections, statistics, sys
from lab import *
RUNS, CALLERS, HOLDS = map(int, (sys.argv[1:] + ['10', '200', '0'][len(sys.argv) - 1:])[:3])

def row(what, ms):
    ms = sorted(ms); at = lambda q: ms[min(len(ms) - 1, int(q * len(ms)))]
    print(f'  {what:<24}{at(0.5):8.0f}{at(0.99):8.0f}{ms[-1]:8.0f}   ({len(ms)})')
with Lab('pause', memory=f'{HOLDS + 1024}MiB', holds=HOLDS) as lab:
    lab.adopt(); moved, stayed, steps, shut, worst = [], [], collections.defaultdict(list), [], []  # moved, stayed: silence and wait
    for run in range(RUNS):
        callers = lab.callers(CALLERS, 0, 600); time.sleep(1); it = amoeba('divide', lab.mother); time.sleep(2.5); hers = lab.hers(it['daughter'])
        inside(lab.outside, 'killall', '-USR2', 'callers'); told = [w.split(':') for w in callers.until(' told').split()[1:-1]]
        gone = [(int(s), int(w)) for port, s, w in told if int(port) in hers]; rest = [(int(s), int(w)) for port, s, w in told if int(port) not in hers]
        lab.is_(f'run {run}: nobody is lost', (len(gone), len(rest)) == (it['moved'], it['stayed']) and len(told) == CALLERS and not it['remarks'], [len(gone), len(rest), it['remarks']])
        moved += gone; stayed += rest; shut.append(it['gate_shut_ms']); worst.append(max(gone)[0])
        for step, ms in it['steps']: steps[step].append(ms)
        inside(lab.outside, 'killall', '-KILL', 'callers'); amoeba('retire', it['daughter'], '--drain')
    print(f'  milliseconds                 p50     p99   worst   (of)'); [row(f'{what}, {who}', [x[i] for x in all]) for i, what in enumerate(('silence', 'wait')) for who, all in (('moved', moved), ('stayed', stayed))]; row('gate shut', shut)
    print('  worst silence of each run:', ' '.join(map(str, sorted(worst)))); print('  steps, p50 and worst:', ', '.join(f'{k} {statistics.median(v):.1f} {max(v):.1f}' for k, v in steps.items()))
sys.exit(lab.end())
