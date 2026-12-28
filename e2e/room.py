#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A division for which the server has no memory left. virtax starts a machine only when what it has promised to all of them stays below what
one of its servers may promise. The gate must not be shut for a daughter who has no place: the callers would wait for nothing.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/room.py"""
from lab import *
worker = next(m for m in json.loads(vx('node', 'list', '--json'))['members'] if m['kind'] == 'worker')
total, times = worker['memoryTotal'] >> 20, worker.get('overcommit', 2.0); share = total * 2 // 5
say(f"the server has {total} MiB, may promise {times} times as much, and has {worker['memoryInUse'] >> 20} MiB in use")
with Lab('room', memory=f'{share}MiB', holds=64) as lab:
    lab.adopt(); callers = lab.callers(80, 20, 600); time.sleep(2)
    # Machines as large as she is that do nothing, until virtax has no place for one more. So there is none for a daughter either.
    many = 0
    while many < 9:
        disk = lab.made('disk', 'from-image', BUSYBOX); vx('disk', 'wait', disk); r = subprocess.run(['vx', 'machine', 'create', *lab.label, '--json', disk, '--memory', f'{share}MiB', '--', 'sleep', '86400'], capture_output=True, text=True)
        if r.returncode: say(f'after {many} others: {r.stderr.strip()[-400:]}'); break
        m = json.loads(r.stdout)['id']; waited = subprocess.run(['vx', 'machine', 'wait', m, 'running'], capture_output=True, text=True)
        if waited.returncode: say(f'after {many} others: {waited.stderr.strip()[-400:]}'); lab.gone(m); break
        many += 1
    lab.is_('one more has no place', many < 9, many)
    since = sh('date', '+%F %T').strip(); t = time.monotonic(); d = amoeba('divide', lab.mother, check=False); took = time.monotonic() - t
    said = sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since); say(f'the order took {took:.1f} s: {d if isinstance(d, str) else d["steps"]}')
    lab.is_('there is no division, and it says that there is no room', isinstance(d, str) and ' room' in d); lab.is_('the gate was never shut for it', not re.search(r'^ *gate:', said, re.M), re.findall(r'^ *([a-z ]+): [\d.]+ ms', said, re.M))
    lab.is_('she is alone in her family, and nothing is left over', lab.members() == [lab.mother] and not lab.left_over(), lab.left_over())
    inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pidof callers)'); lab.nothing_lost('nobody lost their connection', callers); say(f"the longest silence: {re.search('longest_silence=([^ ]*)', callers.until('FINAL', 1))[1]}")
    for m in [x['id'] for x in json.loads(vx('machine', 'list', *lab.label, '--json'))['machines'] if x['id'] not in (lab.mother, lab.outside)][:1]: lab.gone(m)
    d = amoeba('divide', lab.mother, check=False); lab.is_('with one of the others gone she divides', isinstance(d, dict), d if isinstance(d, str) else f'gate shut {d["gate_shut_ms"]:.0f} ms')
    code = lab.end()
sys.exit(code)
