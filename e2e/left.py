#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""How long virtax leaves a machine alone when a point of hers was removed while it was being taken. Nothing of Amoeba has a part in this.
Of each of eight machines a point is ordered, virtax's worker is stopped at once, and the points are removed before it goes on. Then each
machine's next point is ordered, and it is said how many seconds later that one was ready.
  . ~/virtax-one/env; python3 e2e/left.py [ROUNDS [SECONDS-STOPPED]]
"""

import threading
from lab import *

rounds, stopped = (int(a) for a in (sys.argv[1:] + ['3', '8'][len(sys.argv) - 1 :])[:2])
LABEL = ['--label', 'amoeba.family=left']
WORK = 'while :; do head -c 3000000 /dev/urandom > /dev/shm/x; sleep 0.05; done'


def each(do, them):
    out = [None] * len(them)
    threads = [threading.Thread(target=lambda i=i, it=it: out.__setitem__(i, do(it))) for i, it in enumerate(them)]
    [t.start() for t in threads]
    [t.join() for t in threads]
    return out


def made(kind, verb, *words):
    return json.loads(vx(kind, verb, *LABEL, '--json', *words))['id']


def machine(_):
    disk = made('disk', 'from-image', BUSYBOX)
    vx('disk', 'wait', disk)
    it = made('machine', 'create', disk, '--memory', '256M', '--', 'sh', '-c', WORK)
    vx('machine', 'wait', it, 'running')
    return it, disk


def ordered(it):
    return made('machine', 'capture', it[0])


def remove(point):
    vx('point', 'remove', point, check=False)


def ready(it):
    t = time.monotonic()
    point = ordered(it)
    vx('point', 'wait', point)
    took = time.monotonic() - t
    remove(point)
    return round(took, 1)


them = each(machine, range(8))
time.sleep(5)
worker = sh('systemctl', 'show', '-P', 'MainPID', 'virtax-worker').strip()
try:
    for n in range(rounds):
        say(f'round {n}, a point of each as it is:', each(ready, them))
        points = []
        orders = threading.Thread(target=lambda: points.extend(each(ordered, them)))
        orders.start()
        time.sleep(0.06)
        sh('sudo', 'kill', '-STOP', worker)
        t = time.monotonic()
        orders.join()
        each(remove, points)
        time.sleep(max(0, stopped - (time.monotonic() - t)))
        sh('sudo', 'kill', '-CONT', worker)
        time.sleep(2)
        say(
            (
                f'the worker stood still for {stopped} s, {len(points)} points were removed meanwhile, and 2 s later '
                f'the next of each took:'
            ),
            each(ready, them),
        )
finally:
    sh('sudo', 'kill', '-CONT', worker)
    each(lambda it: vx('machine', 'remove', it[0], check=False), them)
    time.sleep(2)
    each(lambda it: vx('disk', 'remove', it[1], check=False), them)
