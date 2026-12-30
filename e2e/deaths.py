#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Kills the daemon, the command, the daughter, or the daughter and the daemon together at every step of a division, on
real virtax, while callers check every answer. Each connection must end up with exactly one half, or be reported as
lost.
. ~/virtax.env; bash rig/images.sh; bash deploy/install.sh
python3 e2e/deaths.py WHOM [FIRST [EVERY [ROUNDS]]]
daemon    the daemon dies, and systemd starts it again. Nobody may be lost
command   whoever ordered the division dies. The daemon finishes it all the same, and nobody may be lost
daughter  the daughter's VMM dies. Only callers that had moved to her or were just moving may be lost, and they have to
          be told. Before the gate begins to open to her nobody may be lost
both      the daughter's VMM dies, and the daemon right after it. The same holds. systemd starts the daemon again before
          virtax has taken the daughter's tap away
late      the same, and the daemon is started again only when the tap is gone

What a death leaves behind depends only on what the daemon had done by then to the kernel, to virtax and to its files.
So rig/nth holds the daemon as it is about to do the FIRST such thing since the order, somebody is killed, and all is
checked. The next round takes the next one, or with EVERY the one so many later, until a division is over before that.
Each round has callers of its own, 40 that talk all the time and 20 that are quiet until its end."""

import collections, sys
from lab import *

whom = sys.argv[1]
FIRST, EVERY, ROUNDS = (int(it) for it in (sys.argv[2:] + ['1', '1', '10000'][len(sys.argv) - 2 :]))
TALKING, QUIET = 40, 20
# So long may it take until everything that a death left behind is put right. A round of resets takes 0.6 s.
RIGHT_WITHIN = 20
if whom not in ('daemon', 'command', 'daughter', 'both', 'late'):
    sys.exit(f'no such test: {whom}')


class Held:
    """The daemon, held at the N-th call from now on with which it can change something outside itself."""

    def __init__(self, n):
        self.it = subprocess.Popen(
            ['sudo', 'rig/nth', daemon(), str(n)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        )
        if (said := self.it.stdout.readline().strip()) != 'ready':
            sys.exit(f'rig/nth: {said}')

    def comes(self, order):
        """Waits until it is held. Returns the call, or None if the division is over before it."""
        while not select.select([self.it.stdout], [], [], 0.02)[0]:
            if order.poll() is not None:
                self.goes_on('')
                return None
        return self.it.stdout.readline().strip()

    def goes_on(self, word='go'):
        if word:
            self.it.stdin.write(word + '\n')
        self.it.stdin.close()
        self.it.wait()


def child_of(pid):
    """The process that sudo runs."""
    while below := sh('pgrep', '-P', str(pid), check=False).split():
        pid = below[0]
    return pid


def connections(m):
    """The established connections to the server in a machine, by the callers' ports. In the callers' own machine they
    are the other way round."""
    ends = [l.split()[1:4] for l in inside(m, 'cat', '/proc/net/tcp').splitlines()[1:]]
    ports = [[int(it.split(':')[1], 16) for it in pair[:2]] for pair in ends if pair[2] == '01']
    return {next(p for p in pair if p not in (7000, 7002)) for pair in ports if {7000, 7002} & {*pair}}


class Round:
    def __init__(self, lab, n):
        self.lab, self.n, self.wrong = lab, n, []
        self.callers = lab.callers(TALKING, QUIET, 10**6)
        self.all = connections(lab.outside)
        time.sleep(0.3)
        self.before, self.since = vmms(), sh('date', '+%F %T.%6N').strip()
        held = Held(n)
        order = subprocess.Popen(
            ['sudo', 'amoeba', '--json', 'divide', lab.mother],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        self.hers, self.moving, self.died = set(), set(), False
        self.call = held.comes(order)
        self.step = self.last_step() if self.call else 'over'
        if self.call:
            self.died = getattr(self, whom)(held, order)
        self.answer = order.communicate()[0].strip()

    def last_step(self):
        """The last step of the division that is done. What the daemon has printed by now is in the journal first."""
        sh('sudo', 'journalctl', '--sync')
        said = self.journal()
        if re.search(r'^divided: ', said, re.M):
            return 'divided'
        return (re.findall(r'^  ([a-z ]+): [0-9.]+ ms$', said, re.M) or ['the order'])[-1]

    def daemon(self, held, _):
        held.goes_on('kill')
        return True

    def command(self, held, order):
        sh('sudo', 'kill', '-9', child_of(order.pid))
        held.goes_on()
        return True

    def both(self, held, order):
        return self.daughter(held, order, 'kill')

    def late(self, held, order):
        died = self.daughter(held, order, 'kill')
        if died:
            sh('sudo', 'systemctl', 'stop', 'amoeba')
            t = time.monotonic()
            while os.path.exists(f'/sys/class/net/{self.tap}') and time.monotonic() - t < 60:
                time.sleep(0.02)
            sh('sudo', 'systemctl', 'start', 'amoeba')
        return died

    def daughter(self, held, _, then='go'):
        new = {tap: pid for tap, pid in vmms().items() if tap not in self.before}
        if new:
            # Nothing moves to her or away from her while the daemon is held.
            entries, self.moving = self.lab.owned()
            (tap, pid), *_ = new.items()
            self.tap = tap
            self.hers = entries.get(int(sh('cat', f'/sys/class/net/{tap}/ifindex')), set())
            # The gate begins to open with the first change to OWNERS after it was shut.
            if not self.hers and not re.fullmatch(rf'call \d+: bpf \d+ map {self.lab.map_of("OWNERS")}', self.call):
                self.moving = set()
            sh('sudo', 'kill', '-9', pid)
            while os.path.exists(f'/proc/{pid}'):
                time.sleep(0.001)
        held.goes_on(then if new else 'go')
        return bool(new)

    def look(self):
        """What is not right yet: connections that are in both halves or in none, and things that are left over."""
        lab, now = self.lab, connections(self.lab.outside)
        members = lab.family()['family']['members']
        entries, gated = lab.owned()
        there = {m['machine']: connections(m['machine']) for m in members}
        of = {m['machine']: entries[m['tap']] for m in members}
        # Who has no entry belongs to the first machine.
        of[members[0]['machine']] |= now - set().union(gated, *entries.values())
        wrong = {
            'copies in a half that does not own them': {m: sorted(there[m] - of[m]) for m in there if there[m] - of[m]},
            'connections with a member that does not have them': sorted(
                p for m in there for p in (of[m] & now) - there[m]
            ),
            'still behind the gate': sorted(gated & now),
            'entries of nobody': sorted(p for tap in {*entries} - {m['tap'] for m in members} for p in entries[tap]),
            'left over': lab.left_over(),
        }
        # Quiet callers do not notice that their machine is gone until they ask at the end.
        if {*wrong['connections with a member that does not have them']} <= self.hers | self.moving:
            wrong.pop('connections with a member that does not have them')
        return {k: v for k, v in wrong.items() if v}

    def check(self):
        t = time.monotonic()
        while True:
            try:
                wrong = self.look()
            except SystemExit as error:
                # The daemon is starting, or a member has just gone.
                wrong = {'no look': str(error)[-200:]}
            if not wrong or time.monotonic() - t > RIGHT_WITHIN:
                break
            time.sleep(0.2)
        self.took = time.monotonic() - t
        may = self.hers | self.moving
        self.wrong += [f'{k}: {v}' for k, v in wrong.items()]
        self.members = len(self.lab.members())
        inside(self.lab.outside, 'killall', '-USR1', 'callers')
        self.final = self.callers.until('FINAL', 60)
        lines = self.callers.lines
        lost = {int(it[1]) for l in lines if ' lost: ' in l and (it := re.search(r'port (\d+)', l))}
        hung = {int(it[1]) for l in lines if ' hung: ' in l and (it := re.search(r'port (\d+)', l))}
        self.lost = len(lost | hung)
        if strangers := (lost | hung) - may:
            self.wrong.append(f'{len(strangers)} callers were cut off who had not moved: {sorted(strangers)}')
        # A caller that has something to repeat and hears nothing was not told.
        self.wrong += [l for l in lines if ' hung: ' in l and ', 0 bytes to repeat' not in l]
        if 'wrong=0' not in self.final or (not self.lost and 'quiet_unanswered=0' not in self.final):
            self.wrong.append(self.final)
        if self.lost and 'is gone, and with her the connections she had' not in self.journal():
            self.wrong.append('callers were cut off, and the daemon has not said so')
        divided = '"divided"' in self.answer.lower()
        # When the daemon has written down that the machine is divided, only the answer is still to be sent.
        if self.lost and divided and self.step != 'divided' and 'died before the division was over' not in self.answer:
            self.wrong.append('callers were cut off, and the answer does not say so')

    def journal(self):
        return sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--no-pager', '--since', self.since)

    def tell(self):
        what = re.sub(r'\s+', ' ', self.answer)
        if '"divided"' in what.lower():
            what = 'divided, and she died' if 'died before the division was over' in what else 'divided'
        what = what[-160:] or 'nothing'
        say(
            f'{"FAIL" if self.wrong else "ok"} {self.n}: after "{self.step}", {self.call}; '
            f'{"killed" if self.died else "nobody was killed"}; right after {self.took:.1f} s, {self.members} members, '
            f'{self.lost} lost of {len(self.hers)} who had moved and {len(self.moving)} just moving; answer: {what}'
        )
        for it in self.wrong:
            print('     ', it, flush=True)
        if self.wrong:
            print('\n'.join('        | ' + l for l in self.journal().splitlines()[-40:]), flush=True)

    def leaves(self):
        """Leaves the family with its first machine only, for the next round."""
        for m in self.lab.members()[1:]:
            it = amoeba('retire', m, '--drain', check=False)
            if 'is retired' not in str(it) and 'no family' not in str(it):
                self.wrong.append(f'retiring: {it}')


class Deaths(Lab):
    def owned(self):
        """The callers' ports with an entry in the BPF map OWNERS, by the tap that owns them, and those of them that are
        behind a gate."""
        here, whole = [int(x) for x in self.address.split('.')], lambda b: [int(x, 16) for x in b]
        all, gated, number = collections.defaultdict(set), set(), lambda b: int.from_bytes(whole(b), 'little')
        for e in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/OWNERS')):
            if whole(e['key'][:4]) == here:
                port = int.from_bytes(whole(e['key'][8:10]), 'big')
                (gated if number(e['value'][4:8]) == 1 else all[number(e['value'][:4])]).add(port)
        return all, gated

    def map_of(self, name):
        """The number that the kernel has given to one of our maps."""
        return json.loads(sh('sudo', 'bpftool', '-j', 'map', 'show', 'pinned', f'/sys/fs/bpf/amoeba/{name}'))['id']


with Deaths('deaths-' + whom) as lab:
    lab.adopt()
    seen, bad, n = collections.defaultdict(lambda: [0, 0, 0]), 0, FIRST
    for _ in range(ROUNDS):
        it = Round(lab, n)
        it.check()
        it.leaves()
        it.tell()
        bad += bool(it.wrong)
        if not it.call:
            break
        row = seen[it.step]
        row[0], row[1], row[2] = row[0] + it.died, row[1] + it.lost, row[2] + bool(it.wrong)
        n += EVERY
    for name, (kills, lost, failed) in seen.items():
        say(f'after "{name}": {kills} deaths, {lost} callers lost and told, {failed} rounds that failed')
    deaths = sum(row[0] for row in seen.values())
    what = f'{deaths} deaths, and each connection ended up with one half or was reported as lost'
    lab.is_(what, not bad, f'{bad} failed')
    lab.is_('a division after all of them', isinstance(amoeba('divide', lab.mother, check=False), dict))
    code = lab.end()
sys.exit(code)
