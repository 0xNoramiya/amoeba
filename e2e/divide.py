#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Milestone 4: the daemon divides machines on real virtax, with 200 connections on them.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/divide.py WHAT
  plain      a division, then one of the daughter, then the rules of retiring
  no-room    the daughter does not fit on the worker, which gives out twice its 31 GiB
  killed     the daemon is killed under load, then while the gate is shut, and divides again after each
  gone       a daughter is removed behind the daemon's back, then the first machine; another takes her address
  stalled    virtax stops answering while the gate is shut
"""
import re, subprocess, sys, time
from lab import *
what = sys.argv[1]; TALKING, QUIET = 150, 50

def judged(lab, d, moved=100):
    lab.is_('half of them move, and no stray is left', d['moved'] == moved and d['strays_left'] == 0 and not d['remarks'], {k: d[k] for k in ('moved', 'stayed', 'rounds', 'strays_left', 'remarks')})
    say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}'); return d['daughter']
def spread(lab): f = lab.family(); return dict(zip([m['machine'] for m in f['family']['members']], f['connections']))
def left_over(lab):
    """What carries the family's label and belongs to no member."""
    label = ['--label', f'amoeba.family={lab.mother}', '--json']; members = {m['machine'] for m in lab.family()['family']['members']}
    machines = [m['id'] for m in json.loads(vx('machine', 'list', *label))['machines'] if m['id'] not in members]
    used = {d['disk'] for m in members for d in machine(m)['shape']['devices'] if d['kind'] == 'block'}
    return machines + [p['id'] for p in json.loads(vx('point', 'list', *label))['points']] + [d['id'] for d in json.loads(vx('disk', 'list', *label))['disks'] if d['id'] not in used]
def daemon(): return sh('systemctl', 'show', '-P', 'MainPID', 'amoeba').strip()
def killed(lab):
    before = daemon(); sh('sudo', 'kill', '-9', before)
    for _ in range(100):
        if daemon() not in ('0', before) and 'no daemon' not in str(amoeba('family', lab.mother, check=False)): return say(f'the daemon was {before} and is {daemon()}')
        time.sleep(0.05)
    sys.exit('the daemon did not come back')

with Lab('divide-' + what, memory='22GiB' if what == 'no-room' else None) as lab:
    lab.adopt(); callers = lab.callers(TALKING, QUIET, {'plain': 14, 'no-room': 8, 'killed': 24, 'stalled': 26, 'gone': 8}[what]); time.sleep(1.5)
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
        killed(lab); d = judged(lab, amoeba('divide', lab.mother)); killed(lab)
        lab.is_('everyone is where they were', spread(lab) == {lab.mother: 100, d: 100}, spread(lab))
        for m, after in ((lab.mother, 0.15), (d, 0.3)):  # both halves can be caught at the gate: the first machine, and one who owns by name
            order = subprocess.Popen(['sudo', 'amoeba', 'divide', m], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True); time.sleep(after); killed(lab); say('whoever asked was told:', order.communicate()[0].strip())
        log = sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--no-pager', '-n', '60'); print('\n'.join('    ' + l for l in log.splitlines() if 'behind' in l or 'finishing' in l))
        time.sleep(3); s = spread(lab); lab.is_('the family is whole and everyone is somewhere', sum(s.values()) == 200, s); lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        judged(lab, amoeba('divide', lab.mother), s[lab.mother] // 2); lab.nothing_lost('nothing is lost', callers)
    if what == 'gone':
        d = judged(lab, amoeba('divide', lab.mother)); lab.gone(d); time.sleep(2)
        lab.is_('the daemon knows she is gone', spread(lab) == {lab.mother: 100}, spread(lab))
        final = callers.until('FINAL'); lab.is_('her callers are told so, none waits for ever, and the others notice nothing', re.search(r'lost=100 hung=0 wrong=0', final), final)
        d = judged(lab, amoeba('divide', lab.mother), 0); was = lab.mother; lab.gone(was); time.sleep(2)
        lab.is_('a family without its first machine is none', was not in json.dumps(amoeba('family')), amoeba('family')); lab.gone(d)
        # OWNERS must hold nothing of hers: a machine that gets her address would lose callers to it.
        left = [e for e in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/OWNERS')) if [int(x, 16) for x in e['key'][:4]] == [int(x) for x in lab.address.split('.')]]
        lab.is_('nothing is left of her connections', left == [], len(left)); sys.exit(lab.end())
    if what == 'stalled':
        order = subprocess.Popen(['sudo', 'amoeba', 'divide', lab.mother], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True); time.sleep(0.12)
        worker = sh('systemctl', 'show', '-P', 'MainPID', 'virtax-worker').strip(); sh('sudo', 'kill', '-STOP', worker)
        try: time.sleep(13)
        finally: sh('sudo', 'kill', '-CONT', worker)
        why = order.communicate()[0].strip(); lab.is_('the division is called off', 'called off' in why, why)
        time.sleep(2); amoeba('divide', lab.mother); s = spread(lab); lab.is_('the next one works, and nothing is left over', s[lab.mother] == 100 and len(s) == 2 and left_over(lab) == [], (s, left_over(lab)))
        lab.nothing_lost('nothing is lost', callers)
    print(sh('sudo', 'amoeba', 'family'), end='')
sys.exit(lab.end())
