#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Divides a running machine into four while callers talk to it, and says in plain words what became of them. This is
what the workflow "try" shows to somebody who has no server.
  . ~/virtax.env; make install; python3 e2e/try.py [CALLERS]
The words are Markdown and also go to the file in $GITHUB_STEP_SUMMARY. It ends with 1 if a caller was cut off, got a
wrong answer or was left without one, or if the machine could not be divided."""

import faulthandler
from lab import *

# Half a minute is usual. After ten minutes this prints the line that still waits, and ends the test with 1.
faulthandler.dump_traceback_later(600, exit=True)
CALLERS, QUIET = int(sys.argv[1]) if len(sys.argv) > 1 else 200, 20
NAMES = ['First division', 'The first machine again', 'The second machine too']
for p in 'server', 'callers', 'upstream', 'bulk', 'toobig':
    sh('gcc', '-O2', '-static', '-o', f'rig/{p}', f'rig/{p}.c')


def shown(words):
    """Prints the words, and puts them on the page of the run."""
    print('\n' + '\n'.join(words))
    if place := os.environ.get('GITHUB_STEP_SUMMARY'):
        with open(place, 'a') as f:
            f.write('\n'.join(words) + '\n')


def fetched(*images):
    """A disk made from the first of these images that arrives within a minute. A registry may refuse, and virtax then
    asks it again without end: Amazon's refused three of eight runners of GitHub, with 429 Too Many Requests."""
    for image in images:
        disk = json.loads(vx('disk', 'from-image', image, '--label', 'amoeba.try=image', '--json'))['id']
        for _ in range(60):
            if json.loads(vx('disk', 'get', disk, '--json'))['ready']:
                return disk
            time.sleep(1)
        say(f'{image} did not arrive within a minute')
        vx('disk', 'remove', disk, check=False)
    shown(['# FAILED: no registry gave out the image that the machine starts from. Nothing was divided'])
    sys.exit(1)


def longest(callers):
    """The longest time that any caller has heard nothing so far, in ms."""
    told = lambda: [line for line in callers.read() if line.endswith(' told')]
    known, t = len(told()), time.monotonic()
    inside(lab.outside, 'killall', '-USR2', 'callers')
    while len(said := told()) == known:
        if time.monotonic() - t > 30:
            sys.exit(f'the callers do not tell: {callers.lines[-3:]}')
        time.sleep(0.1)
    return max(int(w.split(':')[1]) for w in said[-1].split()[1:-1])


def divided(m):
    """Divides a machine. Amoeba refuses while the disk is slow or there is no room, with nothing done to anybody."""
    for wait in 5, 10, 20, 40, 0:
        if isinstance(it := amoeba('divide', m, check=False), dict):
            return it
        refused.append(it)
        say(f'not divided: {it}')
        time.sleep(wait)
    return None


refused, rows = [], []
disk = fetched('docker.io/library/busybox:1.37', BUSYBOX)
with Lab('try', disk=disk) as lab:
    lab.adopt()
    callers = lab.callers(CALLERS, QUIET, 600)
    time.sleep(5)
    before = longest(callers)
    rows.append(('Before', lab.spread(), None))
    say(f'{CALLERS + QUIET} connections, one machine')
    second = None
    for name in NAMES:
        it = divided(second if name == NAMES[2] else lab.mother)
        if not it:
            break
        second = second or it['daughter']
        time.sleep(2)
        rows.append((name, lab.spread(), it))
        say(f'{name}: {it["moved"]} moved, {it["stayed"]} stayed, held for {it["gate_shut_ms"]:.0f} ms')
    during = longest(callers)
    inside(lab.outside, 'killall', '-USR1', 'callers')
    final = dict(w.split('=') for w in callers.until('FINAL', 90).split() if '=' in w)
vx('disk', 'remove', disk, check=False)

lost, hung, wrong, mute = (int(final[k]) for k in ('lost', 'hung', 'wrong', 'quiet_unanswered'))
good = len(rows) == 4 and int(final['connections']) == CALLERS + QUIET and not lost + hung + wrong + mute
numbers = {1: 'one', 2: 'two', 3: 'three', 4: 'four'}
if good:
    title = 'One running machine became four, and nobody was cut off'
elif lost + hung + wrong + mute:
    title = f'FAILED: {lost + hung + mute} of {CALLERS + QUIET} connections did not survive, {wrong} answers were wrong'
else:
    title = f'FAILED: the machine could not be divided into four, only into {numbers[len(rows)]}. Nobody was cut off'
words = [
    f'# {title}',
    '',
    f'{CALLERS + QUIET} callers had a TCP connection to one running machine of '
    f'[virtax](https://github.com/boxd-sh/virtax). {CALLERS} of them asked it something all the time and {QUIET} '
    'said nothing. Meanwhile Amoeba divided the machine, and then each half again. '
    'The program in the machine was not told, and neither were the callers.',
    '',
    '| | Machines | Connections in each | Changed machine | Held back for |',
    '|---|---|---|---|---|',
]
for name, spread, it in rows:
    many = ', '.join(map(str, spread.values()))
    told = f'{it["moved"]} | {it["gate_shut_ms"]:.0f} ms' if it else '|'
    words.append(f'| {name} | {len(spread)} | {many} | {told} |')
words += [
    '',
    f'- **Connections broken: {lost}. Left hanging: {hung}.** These callers never dial again, so a loss stays counted.',
    f'- **Answers checked: {int(final["replies"]):,}. Wrong: {wrong}.** Each has a number and a hash of all that '
    'this caller sent before. The machine keeps both in its memory, so an answer is only right if that came along.',
    f'- **The {QUIET} quiet callers** asked once at the end, and {QUIET - mute} of them had the right answer.',
    f'- **The longest time that any caller heard nothing: {during} ms.** In the five seconds before the first '
    f'division it was {before} ms.',
]
if refused:
    words.append(
        f'- Amoeba refused {len(refused)} times to divide, with nothing done to anybody. Its last reason: {refused[-1]}'
    )
model = next((l.split(':')[1].strip() for l in open('/proc/cpuinfo') if l.startswith('model name')), 'unknown')
words += [
    '',
    f'Measured now, on this server: {os.cpu_count()} processors ({model}), Linux {os.uname().release}, '
    f'virtax {re.search(r"[0-9.]+[0-9]", vx("version"))[0]}, '
    f'Amoeba {sh("git", "rev-parse", "--short", "HEAD").strip()}. '
    'The callers ran in a machine of their own on the same server.',
]
shown(words)
sys.exit(not good)
