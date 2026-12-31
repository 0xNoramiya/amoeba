#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests a division while the server's disk is slow.
  . ~/virtax.env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/disk.py WHAT [MIB]
  fast    the disk is not limited: the mother is divided, and no program ends itself. If the disk is too slow for a
          division for two minutes, the test says "not tested"
  slow    the disk is slow before the order: there is no division, and no turn of the mother's program becomes slow
  sudden  the disk becomes slow once virtax has begun to write: the division is given up early, and the program recovers
  changes the disk is slow, but within the limit, and writing what the mother changes during a point takes as long as
          the point itself: the division is given up
  watch   the disk is slow, and the watch orders the division: it waits longer after each failed attempt
  turns   no test but a measurement: how long the program's slow turn takes in both halves of a division, compared with
          the one after a point alone. MIB, if given, is what the program holds
The mother's program works on all of its memory all the time, and ends itself when one turn of that takes too long, as
game servers do. After a point, the first access to each page is slow. How long such a turn takes differs from server to
server, so it is measured first, with a point taken by virtax alone. The program may then take 2.2 times as long, and
the disk is limited so that the next point is written just before such a turn ends. While a daughter does the same work
beside it, the mother took up to 1.9 times as long with virtax 0.1.24, and the steps of a division that do not depend on
the disk take 2.6 s. The rest is what the disk may take, and the operator passes it as --written-within.
Since virtax 0.1.26 a machine reads freely after a point, and only its first write to a page is slow. Such a turn of a
program with 512 MiB takes 10 s instead of 15. A daughter still takes a page fault for each read, so a turn in a
division takes 25 s instead of 34, which is more than 2.2 times those 10 s. `fast` failed by that and cut callers off.
So there the program may take 33 s, the least it had with 0.1.24, and the disk gets what docs/divide.md tells an
operator to give it: what is left of these 33 s after 2.4 times the turn that was measured, and 3 s more. That is 3 to
5 s on our server. On a slower one the program may need more than 33 s. See docs/evaluation.md.
In the other tests nothing has changed. That leaves the disk 1 s for 545 MB, which ours cannot do. `sudden` needs a
division that begins, so its program holds twice as much: 4 s for 1,090 MB, as many megabytes a second as with 0.1.24.
"""

from lab import *

what = sys.argv[1]
HOLDS = int(sys.argv[2]) if len(sys.argv) > 2 else 1024 if what == 'sudden' else 512
if what not in ('fast', 'slow', 'sudden', 'changes', 'watch', 'turns'):
    sys.exit(f'no such test: {what}')
with Lab('disk-' + what, memory=f'{2 * HOLDS}MiB', holds=HOLDS, limit=600, given=('--cpus', '2')) as lab:
    said = lambda m: vx('machine', 'logs', m, check=False)

    def turns(m):
        return [int(ms) for ms in re.findall(r'a turn of (\d+) ms', said(m))]

    # The machine stops soon after its program, and virtax has no log of a stopped machine.
    def lives(m):
        return 'ends itself' not in said(m) and machine(m)['phase'] == 'running'

    def rests(m, wait):
        """Waits until no turn is slow any more. The program then answers at once again."""
        t = time.monotonic()
        while time.monotonic() - t < wait and lives(m):
            it = time.monotonic()
            answer = inside(lab.outside, 'sh', '-c', f'nc -w 2 {lab.address} 7001 < /dev/null; true')
            if answer.startswith('talking=') and time.monotonic() - it < 0.6:
                return
            time.sleep(0.2)

    callers = lab.callers(40, 0, 600)
    time.sleep(2)
    lab.is_('before it no turn is slow', not turns(lab.mother), turns(lab.mother))
    point = lab.made('machine', 'capture', lab.mother)
    vx('point', 'wait', point)
    time.sleep(1)
    rests(lab.mother, 120)
    vx('point', 'remove', point)
    time.sleep(1)
    alone = sum(turns(lab.mother)) / 1000
    lab.is_('one point alone makes her slow, and she gets over it', lives(lab.mother) and alone > 1, f'{alone:.1f} s')
    limit, slow = round(2.2 * alone), round((HOLDS * 1.05 + 100) / (0.85 * alone))
    within = max(1, round(0.3 * alone - 2.6))
    if what == 'fast':
        limit = round(33 * HOLDS / 512)
        within = max(1, int(limit - 2.4 * alone - 3))
    inside(lab.mother, 'sh', '-c', f'echo {limit} > /limit')
    say(f'her program ends itself after {limit} s, so her memory has to be written within {within}')
    lab.adopt('--written-within', str(within))
    before, tested = len(turns(lab.mother)), True

    def rested(members):
        # The family's address leads to one member only. So wait for the slow turn of each: a daughter's log begins with
        # what its mother had printed before.
        t = time.monotonic()
        while len(members) > 1 and time.monotonic() - t < 3 * limit:
            if all(len(turns(m)) > had or not lives(m) for m in members):
                break
            time.sleep(0.5)
        for m in members:
            rests(m, 3 * limit)
        for m in members:
            lab.is_(f'the program in {m} has not ended itself', lives(m), turns(m)[before:])

    def unharmed():
        lab.is_(
            'no turn of hers was slow', lives(lab.mother) and not turns(lab.mother)[before:], turns(lab.mother)[before:]
        )

    def ordered(*how):
        global had
        had, t = len(turns(lab.mother)), time.monotonic()
        d = amoeba('divide', lab.mother, *how, check=False)
        say(
            f'the order took {time.monotonic() - t:.1f} s: '
            f'{d if isinstance(d, str) else (d["moved"], d["steps"], d["remarks"])}'
        )
        return d, [lab.mother] + ([d['daughter']] if isinstance(d, dict) else [])

    if what == 'fast':
        # The disk can also be slow without a limit. Then there is no division, and the mother has to survive that too.
        # It may only need a moment, for what the test before this one wrote.
        until, tested = time.monotonic() + 120, False
        while not tested and time.monotonic() < until and lives(lab.mother):
            d, members = ordered()
            rested(members)
            tested = isinstance(d, dict)
            if not tested:
                time.sleep(10)
        say('she was divided' if tested else 'there was no division, so this says nothing of one')
    if what == 'turns':
        inside(lab.mother, 'sh', '-c', 'echo 600 > /limit')
        time.sleep(1)
        d, members = ordered('--written-within', '60')
        rested(members)
        for m in members:
            its = [ms / 1000 for ms in turns(m)[had:]]
            say(f'{m}: {its} s after the division, {sum(its) / alone:.2f} times the {alone:.1f} s after a point alone')
    if what == 'slow':
        with slow_disk(slow):
            d, members = ordered()
            rested(members)
        lab.is_(
            'there is no division, and it says why',
            isinstance(d, str) and 'too slow for her' in d,
            d if isinstance(d, str) else d['moved'],
        )
        unharmed()
    if what == 'sudden':
        it, t = at_the_gate(lab.mother, 'estimated'), time.monotonic()
        with slow_disk(20):
            said_so = it.communicate(timeout=300)[0]
            took = time.monotonic() - t
            say(f'after {took:.1f} s: {said_so.strip()}')
        lab.is_('it is given up early, and it says why', 'has become slow' in said_so and took < 9, f'{took:.1f} s')
        lab.is_('no point of hers is left over', not lab.left_over(), lab.left_over())
        rested([lab.mother])
        # A division that was given up does not prevent the next one. Whether the program survives that one within its
        # limit is tested by `fast`.
        inside(lab.mother, 'sh', '-c', 'echo 600 > /limit')
        time.sleep(1)
        d, members = ordered('--written-within', '60')
        lab.is_('when the disk is fast again she divides', isinstance(d, dict))
        rested(members)
    if what == 'changes':
        # The first write to a page that a point holds takes about 0.15 ms, so the program goes through all of its
        # memory in 20 s. The disk is so slow that writing a point takes as long. So the next point contains all of the
        # memory again.
        inside(lab.mother, 'sh', '-c', 'echo 600 > /limit')
        time.sleep(1)
        since = sh('date', '+%F %T').strip()
        with slow_disk(25):
            d, members = ordered('--written-within', '120')
        lab.is_(
            'it is given up, and it says why',
            isinstance(d, str) and 'changes so much' in d,
            d if isinstance(d, str) else d['moved'],
        )
        lab.is_('no point of hers is left over', not lab.left_over(), lab.left_over())
        steps = sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)
        lab.is_('the gate was never shut', not re.search(r'^ *gate:', steps, re.M))
        rested(members)
    if what == 'watch':
        since = sh('date', '+%F %T').strip()
        journal = lambda: re.findall(
            r'is left alone for (\w+): (.*)', sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)
        )
        with slow_disk(20):
            say(amoeba('watch', lab.mother, '--above', '2', '--below', '1', '--for', '1s'))
            time.sleep(80)
            tries = journal()
            amoeba('watch', lab.mother, '--off')
        lab.is_(
            'it tries again after 30 s, and then only after a minute',
            [pause for pause, _ in tries] == ['30s', '60s'],
            tries,
        )
        unharmed()
    lab.is_('nothing is left over', not lab.left_over(), lab.left_over())
    inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pidof callers)')
    lab.nothing_lost('nobody lost their connection', callers)
    code = lab.end(tested)
sys.exit(code)
