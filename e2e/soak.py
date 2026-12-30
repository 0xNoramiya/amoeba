#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests divisions and retirements without a break, and counts everything that goes wrong.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/soak.py [DIVISIONS [FAMILIES [SEED]]]
Every family has 200 callers that hang up after 1 to 3 seconds and dial again. 40 of them are silent until they hang up.
In each family a random member is divided while up to two random daughters drain. Every byte the callers receive is
checked, as in the other tests. The test fails if a caller is lost, hangs or receives something wrong, if a division
fails, or if more than 1 in 100 divisions are called off. It always prints how many were called off.
Meanwhile e2e/freeze.py records in /run/amoeba-freezes, which is not on a disk, what the server does when it stalls."""

import itertools, random, statistics, sys, threading
from lab import *
from tally import Tally

DIVISIONS, FAMILIES, SEED = (int(x) for x in (sys.argv[1:] + ['1000', '4', '1'][len(sys.argv) - 1 :]))
tally, gates, captures, done, lock = Tally(), [], [], itertools.count(1), threading.Lock()
TALKING, QUIET = 160, 40


def note(kind):
    with lock:
        tally.went_wrong(kind)


def health():
    layers, regions, mib = sh('sudo', 'rig/layers').split()
    pid = sh('systemctl', 'show', '-P', 'MainPID', 'amoeba').strip()
    rss = int(re.search(r'VmRSS:\s+(\d+)', sh('sudo', 'cat', f'/proc/{pid}/status'))[1]) // 1024
    return (
        f'{layers} layers in {regions} regions, {mib} MiB; the daemon has {rss} MiB and '
        f'{len(sh("sudo", "ls", f"/proc/{pid}/fd").split())} files; pool free '
        f'{json.loads(vx("node", "get", "worker-0", "--json"))["poolFree"] >> 30} GiB'
    )


def one(i):
    dice = random.Random(SEED * 100 + i)
    with Lab(f'soak-{i}') as lab:
        lab.adopt()
        callers = lab.callers(TALKING, QUIET, 10**6, life=2)
        time.sleep(1)
        daughters, going = [], []

        def retire(d):
            why = amoeba('retire', d, '--drain', check=False)
            if 'is retired' not in str(why):
                note(f'retiring: {why}')

        while (n := next(done)) <= DIVISIONS:
            it = amoeba('divide', dice.choice([lab.mother, lab.mother, *daughters]), check=False)
            if isinstance(it, str):
                with lock:
                    tally.not_divided(it)
            else:
                daughters.append(it['daughter'])
                gates.append(it['gate_shut_ms'])
                captures.append(dict(it['steps'])['capture'])
                if it['strays_left']:
                    note(f'{it["strays_left"]} strays left')
                for r in it['remarks']:
                    note(f'remark: {r}')
            going = [t for t in going if t.is_alive()]
            if len(daughters) > 1 and len(going) < 2:
                d = daughters.pop(dice.randrange(len(daughters)))
                going.append(threading.Thread(target=retire, args=(d,)))
                going[-1].start()
            while len(daughters) > 3 and any(t.is_alive() for t in going):
                time.sleep(0.1)
            if n % 50 == 0:
                say(
                    (
                        f'{n} divisions, gate p50 {statistics.median(gates[-50:]):.0f} ms, capture p50 '
                        f'{statistics.median(captures[-50:]):.1f} ms;'
                    ),
                    health(),
                )
        for d in daughters:
            retire(d)
        for t in going:
            t.join()
        inside(lab.outside, 'killall', '-USR1', 'callers')
        final = callers.until('FINAL', 60)
        for l in callers.lines:
            if ' lost: ' in l or 'wrong' in l and 'FINAL' not in l:
                say(l)
                note('callers: ' + re.sub(r'port.*', '', re.sub(r'\d+', 'N', l)))
        say(f'family {i}:', final)
        if not re.search(r'lost=0 hung=0 wrong=0 quiet_unanswered=0', final):
            note('callers: ' + re.search(r'lost=\d+ hung=\d+ wrong=\d+ quiet_unanswered=\d+', final)[0])
        if left := lab.left_over():
            note(f'left over: {len(left)} things')
        if lab.members() != [lab.mother]:
            note('daughters who are still there')


def guarded(i):
    try:
        one(i)
    except BaseException as error:
        note(f'the test itself: {type(error).__name__}: {error}')


watcher = subprocess.Popen(['sudo', 'python3', 'e2e/freeze.py', '/run/amoeba-freezes'], stdin=subprocess.PIPE)
say(f'{DIVISIONS} divisions in {FAMILIES} families, seed {SEED};', health())
threads = [threading.Thread(target=guarded, args=(i,)) for i in range(FAMILIES)]
for t in threads:
    t.start()
    time.sleep(1)
for t in threads:
    t.join()
say('after all:', health())
gates.sort()
watcher.communicate()
if gates:
    say(
        f'{len(gates)} divisions went through; gate shut p50 {statistics.median(gates):.0f} ms, p99 '
        f'{gates[int(len(gates) * 0.99)]:.0f} ms, worst {gates[-1]:.0f} ms'
    )
said, failed = tally.verdict(DIVISIONS)
for line in said:
    print(line)
sys.exit(failed)
