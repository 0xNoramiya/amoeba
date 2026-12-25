#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""How long callers hear nothing while their machine divides, apart for those who moved and those who stayed.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/pause.py [RUNS [CALLERS [MEMORY]]]
In each run new callers connect, the mother divides once, and every connection tells its longest silence. The server ticks
30 times a second on each, so a connection nothing happens to is silent for 33 ms."""
import collections, statistics, sys
from lab import *
RUNS, CALLERS, MEMORY = int((sys.argv[1:2] or ['10'])[0]), int((sys.argv[2:3] or ['200'])[0]), (sys.argv[3:4] or [None])[0]

def row(what, ms):
    ms = sorted(ms); at = lambda q: ms[min(len(ms) - 1, int(q * len(ms)))]
    print(f'  {what:<24}{at(0.5):8.0f}{at(0.99):8.0f}{ms[-1]:8.0f}   ({len(ms)})')
with Lab('pause', memory=MEMORY) as lab:
    lab.adopt(); moved, stayed, steps, shut, worst = [], [], collections.defaultdict(list), [], []
    for run in range(RUNS):
        callers = lab.callers(CALLERS, 0, 600); time.sleep(1); it = amoeba('divide', lab.mother); time.sleep(2.5); hers = lab.hers(it['daughter'])
        inside(lab.outside, 'killall', '-USR2', 'callers'); told = [w.split(':') for w in callers.until(' told').split()[1:-1]]
        gone = [int(ms) for port, ms in told if int(port) in hers]; rest = [int(ms) for port, ms in told if int(port) not in hers]
        lab.is_(f'run {run}: nobody is lost', (len(gone), len(rest)) == (it['moved'], it['stayed']) and len(told) == CALLERS and not it['remarks'], [len(gone), len(rest), it['remarks']])
        moved += gone; stayed += rest; shut.append(it['gate_shut_ms']); worst.append(max(gone))
        for step, ms in it['steps']: steps[step].append(ms)
        inside(lab.outside, 'killall', '-KILL', 'callers'); amoeba('retire', it['daughter'], '--drain')
    print(f'  milliseconds                 p50     p99   worst   (of)'); row('silence, moved', moved); row('silence, stayed', stayed); row('gate shut', shut)
    print('  worst silence of each run:', ' '.join(map(str, sorted(worst)))); print('  steps, p50 and worst:', ', '.join(f'{k} {statistics.median(v):.1f} {max(v):.1f}' for k, v in steps.items()))
sys.exit(lab.end())
