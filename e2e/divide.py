#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Milestone 4: the daemon divides machines on real virtax, with 200 connections on them.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/divide.py WHAT
  plain      a division, then one of the daughter, then the rules of retiring
  no-room    the daughter does not fit on the worker, which gives out twice its 31 GiB
  killed     the daemon is killed under load, then while the gate is shut, and divides again after each
  gone       a daughter is removed behind the daemon's back, then the first machine; another takes her address
  stalled    virtax stops answering before the gate is shut, then while it is
"""
import re, subprocess, sys, time
from lab import *
what = sys.argv[1]; TALKING, QUIET = 150, 50

def judged(lab, d, moved=100): return lab.judged(d, moved)
spread, left_over = Lab.spread, Lab.left_over
def daemon(): return sh('systemctl', 'show', '-P', 'MainPID', 'amoeba').strip()
def killed(lab):
    before = daemon(); sh('sudo', 'kill', '-9', before)
    for _ in range(100):
        if daemon() not in ('0', before) and 'no daemon' not in str(amoeba('family', lab.mother, check=False)): return say(f'the daemon was {before} and is {daemon()}')
        time.sleep(0.05)
    sys.exit('the daemon did not come back')
def order(m): return subprocess.Popen(['sudo', 'amoeba', 'divide', m], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
def at_the_gate(m):
    """Orders a division, and returns as soon as its gate is shut."""
    log = subprocess.Popen(['sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '-n', '0', '-f'], stdout=subprocess.PIPE, text=True); time.sleep(0.5); it = order(m)
    for line in log.stdout:
        if re.match(r' *(gate:|divided|called off)', line): break
    log.stdout.close(); return it
class Stalled:
    def __enter__(self): self.worker = sh('systemctl', 'show', '-P', 'MainPID', 'virtax-worker').strip(); sh('sudo', 'kill', '-STOP', self.worker)
    def __exit__(self, *_): sh('sudo', 'kill', '-CONT', self.worker)

with Lab('divide-' + what, memory='22GiB' if what == 'no-room' else None) as lab:
    lab.adopt(); callers = lab.callers(TALKING, QUIET, {'plain': 14, 'no-room': 8, 'killed': 26, 'stalled': 45, 'gone': 8}[what]); time.sleep(1.5)
    if what == 'plain':
        d = judged(lab, amoeba('divide', lab.mother)); e = judged(lab, amoeba('divide', d), 50); say('callers:', spread(lab))
        lab.is_('everyone is somewhere', sorted(spread(lab).values()) == [50, 50, 100], spread(lab))
        lab.is_('the first machine cannot be retired while daughters live', 'has daughters' in str(amoeba('retire', lab.mother, check=False)))
        lab.is_('nor a daughter with callers', 'has 50 callers' in str(amoeba('retire', e, check=False)))
        lab.nothing_lost('nothing is lost over two generations', callers)
        say(amoeba('retire', e, '--drain')); say(amoeba('retire', d, '--drain')); lab.is_('nothing is left over', left_over(lab) == [], left_over(lab)); say(amoeba('retire', lab.mother))
    if what == 'no-room':
        ballast = lab.made('disk', 'from-image', BUSYBOX); vx('disk', 'wait', ballast); vx('machine', 'wait', lab.made('machine', 'create', ballast, '--memory', '20GiB', '--', 'sleep', '86400'), 'running')
        why = amoeba('divide', lab.mother, check=False); lab.is_('the division is called off', 'called off' in str(why), why)
        lab.is_('the mother has everyone', spread(lab) == {lab.mother: 200}, spread(lab)); lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        lab.nothing_lost('nothing is lost', callers)
    if what == 'killed':
        start = time.strftime('%F %T'); killed(lab); d = judged(lab, amoeba('divide', lab.mother)); killed(lab)
        lab.is_('everyone is where they were', spread(lab) == {lab.mother: 100, d: 100}, spread(lab))
        for m, after in ((lab.mother, 0), (d, 0.15)):  # both halves can be caught at the gate: the first machine, and one who owns by name
            it = at_the_gate(m); time.sleep(after); killed(lab); say('whoever asked was told:', it.communicate()[0].strip())
        log = [l for l in sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--no-pager', '--since', start).splitlines() if 'behind' in l or 'finishing' in l]; print('\n'.join('    ' + l for l in log))
        lab.is_('both times the gate was shut', sum('were behind a gate' in l for l in log) == 2)
        time.sleep(3); s = spread(lab); lab.is_('the family is whole and everyone is somewhere', sum(s.values()) == 200, s); lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        judged(lab, amoeba('divide', lab.mother), s[lab.mother] // 2); lab.nothing_lost('nothing is lost', callers)
    if what == 'gone':
        d = judged(lab, amoeba('divide', lab.mother)); lab.gone(d); time.sleep(2)
        lab.is_('the daemon knows she is gone', spread(lab) == {lab.mother: 100}, spread(lab))
        final = callers.until('FINAL'); lab.is_('her callers are told so, none waits for ever, and the others notice nothing', re.search(r'lost=100 hung=0 wrong=0', final), final)
        d = judged(lab, amoeba('divide', lab.mother), 0); was = lab.mother; lab.gone(was); time.sleep(2)
        lab.is_('a family without its first machine is none', was not in json.dumps(amoeba('family')), amoeba('family')); lab.gone(d)
        # A machine that gets her address would lose callers to what is left in OWNERS.
        lab.is_('nothing is left of her connections', lab.entries() == 0, lab.entries()); sys.exit(lab.end())
    if what == 'stalled':
        with Stalled(): it = order(lab.mother); time.sleep(5)
        said = it.communicate()[0]; shut = re.search(r'shut for (\d+) ms', said); lab.is_('before the gate a division waits, and nobody else does', shut and int(shut[1]) < 2000, shut and shut[0])
        it = at_the_gate(lab.mother)
        with Stalled(): time.sleep(13)
        why = it.communicate()[0].strip(); lab.is_('behind it, it is called off', 'called off' in why, why)
        time.sleep(2); amoeba('divide', lab.mother); s = spread(lab); lab.is_('the next one works, and nothing is left over', sorted(s.values()) == [50, 50, 100] and left_over(lab) == [], (s, left_over(lab)))
        lab.nothing_lost('nothing is lost', callers)
    print(sh('sudo', 'amoeba', 'family'), end='')
sys.exit(lab.end())
