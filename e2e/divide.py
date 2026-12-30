#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""The daemon divides machines on real virtax, with 200 connections on them.
. ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/divide.py WHAT
plain      a division, then one of the daughter, then the rules of retiring
no-room    the daughter does not fit on the worker, which gives out twice its 31 GiB
killed     the daemon is killed under load, then while the gate is shut, and divides again after each
gone       a daughter is removed behind the daemon's back, then the first machine; another takes her address
removed    somebody removes the daughter while she is being started, then a mother whose point has just been taken
stalled    virtax stops answering before the gate is shut, then while it is
waits      virtax leaves the mother alone for 30 seconds because something of hers has failed twice, and a division is ordered then
frozen     the disk below /var/lib/amoeba stands still for 12 s, and meanwhile a division and an isolation are ordered
"""

import re, subprocess, sys, threading, time
from lab import *

what = sys.argv[1]
TALKING, QUIET = 150, 50


def judged(lab, d, moved=100):
    return lab.judged(d, moved)


spread, left_over = Lab.spread, Lab.left_over


def told(callers, final, hers):
    """Whether just the callers of a member who is gone were cut off. One whose question she had acknowledged, and not
    answered yet, has nothing to repeat, and hears that she is gone when they say something new: so it is with any server."""
    lost, hung = map(int, re.search(r'lost=(\d+) hung=(\d+)', final).groups())
    left = [l for l in callers.lines if ' hung: ' in l]
    print('\n'.join('    ' + l for l in left), end='\n' if left else '')
    return (
        lost + hung == hers
        and len(left) == hung
        and all(l.endswith('waiting, 0 bytes to repeat') for l in left)
        and 'wrong=0' in final
    )


class Stalled:
    def __enter__(self):
        self.worker = sh('systemctl', 'show', '-P', 'MainPID', 'virtax-worker').strip()
        sh('sudo', 'kill', '-STOP', self.worker)

    def __exit__(self, *_):
        sh('sudo', 'kill', '-CONT', self.worker)


class Disk:
    """A file system of its own below /var/lib/amoeba, so that it can stand still and the server's own does not. All of
    it where the daemon sees it: a shell by ssh may have mounts of its own, and does on boxd. What was recorded of isolated
    daughters stays below it: that is kept until its owner removes it, and may be more than fits."""

    AT = '/var/lib/amoeba'

    def __enter__(self):
        try:
            self.over(
                f'truncate -s 128M /run/frozen.img; mkfs.ext4 -q /run/frozen.img; mkdir /run/frozen; mount -o '
                f'loop /run/frozen.img /run/frozen; chmod --reference={self.AT} /run/frozen; find {self.AT} '
                f'-mindepth 1 -maxdepth 1 ! -name recorded -exec cp -a -t /run/frozen/ {{}} +; umount '
                f'/run/frozen; mount -o loop /run/frozen.img {self.AT}'
            )
        except BaseException:
            self.there('umount /run/frozen 2> /dev/null || true; rm -rf /run/frozen /run/frozen.img')
            raise
        sh('sudo', 'nsenter', '-t', daemon(), '-m', 'mountpoint', '-q', self.AT)
        return self

    def __exit__(self, *_):
        self.there(f'fsfreeze -u {self.AT} 2> /dev/null || true')
        self.over(
            f'cp -a {self.AT}/. /run/frozen/; umount {self.AT}; cp -a /run/frozen/. {self.AT}/; rm -r '
            f'{self.AT}/lost+found; rm -r /run/frozen /run/frozen.img'
        )

    def there(self, how):
        sh('sudo', 'nsenter', '-t', '1', '-m', 'sh', '-ec', how)

    def over(self, how):
        """The daemon stops for it, and is there again whatever comes of it. Connections go on."""
        sh('sudo', 'systemctl', 'stop', 'amoeba')
        try:
            self.there(how)
        finally:
            sh('sudo', 'systemctl', 'start', 'amoeba')
        while 'no daemon' in str(amoeba('family', check=False)):
            time.sleep(0.05)

    def frozen(self, seconds):
        self.there(f'fsfreeze -f {self.AT}')
        self.until = time.monotonic() + seconds
        threading.Timer(seconds, lambda: self.there(f'fsfreeze -u {self.AT}')).start()

    def thawed(self):
        time.sleep(max(0, self.until - time.monotonic()) + 1)


with Lab('divide-' + what, memory='17GiB' if what == 'no-room' else None) as lab:
    if what == 'no-room':  # before anybody calls: on a slow server it takes longer than they stay
        # virtax also wants as much really free as a machine asks for, and its storage server alone can have 5 GiB: so
        # two of them.
        for _ in range(2):
            ballast = lab.made('disk', 'from-image', BUSYBOX)
            vx('disk', 'wait', ballast)
            vx(
                'machine',
                'wait',
                lab.made('machine', 'create', ballast, '--memory', '16GiB', '--', 'sleep', '86400'),
                'running',
            )
    lab.adopt()
    callers = lab.callers(
        TALKING,
        QUIET,
        {'plain': 14, 'no-room': 8, 'killed': 26, 'stalled': 45, 'waits': 75, 'frozen': 60, 'gone': 8, 'removed': 20}[
            what
        ],
    )
    time.sleep(1.5)
    if what == 'plain':
        d = judged(lab, amoeba('divide', lab.mother))
        e = judged(lab, amoeba('divide', d), 50)
        say('callers:', spread(lab))
        lab.is_('everyone is somewhere', sorted(spread(lab).values()) == [50, 50, 100], spread(lab))
        lab.is_(
            'the first machine cannot be retired while daughters live',
            'has daughters' in str(amoeba('retire', lab.mother, check=False)),
        )
        lab.is_('nor a daughter with callers', 'has 50 callers' in str(amoeba('retire', e, check=False)))
        lab.nothing_lost('nothing is lost over two generations', callers)
        say(amoeba('retire', e, '--drain'))
        say(amoeba('retire', d, '--drain'))
        lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        say(amoeba('retire', lab.mother))
    if what == 'no-room':
        why = amoeba('divide', lab.mother, check=False)
        lab.is_('the division is called off', 'called off' in str(why), why)
        lab.is_('the mother has everyone', spread(lab) == {lab.mother: 200}, spread(lab))
        lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        lab.nothing_lost('nothing is lost', callers)
    if what == 'killed':
        start = time.strftime('%F %T')
        killed(lab)
        d = judged(lab, amoeba('divide', lab.mother))
        killed(lab)
        lab.is_('everyone is where they were', spread(lab) == {lab.mother: 100, d: 100}, spread(lab))
        for m, after in (
            (lab.mother, 0),
            (d, 0.15),
        ):  # both halves can be caught at the gate: the first machine, and one who owns by name
            it = at_the_gate(m)
            time.sleep(after)
            killed(lab)
            say('whoever asked was told:', it.communicate()[0].strip())
        log = [
            l
            for l in sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--no-pager', '--since', start).splitlines()
            if 'behind' in l or 'finishing' in l
        ]
        print('\n'.join('    ' + l for l in log))
        lab.is_('both times the gate was shut', sum('were behind a gate' in l for l in log) == 2)
        time.sleep(3)
        s = spread(lab)
        lab.is_('the family is whole and everyone is somewhere', sum(s.values()) == 200, s)
        lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        judged(lab, amoeba('divide', lab.mother), s[lab.mother] // 2)
        lab.nothing_lost('nothing is lost', callers)
    if what == 'gone':
        d = judged(lab, amoeba('divide', lab.mother))
        lab.gone(d)
        time.sleep(2)
        lab.is_('the daemon knows she is gone', spread(lab) == {lab.mother: 100}, spread(lab))
        final = callers.until('FINAL')
        lab.is_(
            'her callers are told so, whoever of them has anything to say or to repeat, and the others notice nothing',
            told(callers, final, 100),
            final,
        )
        d = judged(lab, amoeba('divide', lab.mother), 0)
        was = lab.mother
        lab.gone(was)
        time.sleep(2)
        lab.is_('a family without its first machine is none', was not in json.dumps(amoeba('family')), amoeba('family'))
        lab.gone(d)
        # A machine that gets her address would lose callers to what is left in OWNERS.
        lab.is_('nothing is left of her connections', lab.entries() == 0, lab.entries())
        sys.exit(lab.end())
    if what == 'removed':
        made = lambda: [
            m['id']
            for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']
            if m['id'] not in known
        ]
        known = []
        it = at_the_gate(lab.mother)
        lab.gone(until_made(it, made)[0])
        why = it.communicate()[0].strip()
        lab.is_('without a daughter the division is called off', 'called off' in why, why)
        time.sleep(1)
        lab.is_('the mother has everyone', spread(lab) == {lab.mother: 200}, spread(lab))
        lab.is_('nothing is left over', left_over(lab) == [], left_over(lab))
        d = judged(lab, amoeba('divide', lab.mother))
        # Earlier than that there is nothing to make a daughter of, and her callers are lost with her.
        it = at_the_gate(d, 'point ready')
        lab.gone(d)
        say('whoever asked was told:', it.communicate()[0].strip())
        time.sleep(3)
        s = spread(lab)
        lab.is_(
            'those who moved live on without the mother',
            len(s) == 2 and d not in s and sorted(s.values()) == [50, 100],
            s,
        )
        e = next(m for m in s if m != lab.mother)
        there = inside(e, 'cat', '/proc/net/tcp').splitlines()
        # A copy that speaks is reset by itself. Those of the quiet callers, on port 7002, are the ones that stay.
        copies = sum(l.split()[3] == '01' and l.split()[1][-5:] in (':1B58', ':1B5A') for l in there[1:]) - s[e]
        lab.is_('no copy of the others is left in her', copies == 0, copies)
        # vx leaves the disk of a machine it removes.
        judged(lab, amoeba('divide', lab.mother), 50)
        lab.is_('the next division takes away what else is left', left_over(lab) == [], left_over(lab))
        final = callers.until('FINAL')
        lab.is_(
            (
                'only the callers of the one who was removed are lost, and are told so, whoever of them has anything '
                'to say or to repeat'
            ),
            told(callers, final, 50),
            final,
        )
    if what == 'stalled':
        with Stalled():
            it = order(lab.mother)
            time.sleep(5)
        said = it.communicate()[0]
        shut = re.search(r'shut for (\d+) ms', said)
        lab.is_(
            'before the gate a division waits, and nobody else does', shut and int(shut[1]) < 2000, shut and shut[0]
        )
        it = at_the_gate(lab.mother)
        with Stalled():
            time.sleep(13)
        why = it.communicate()[0].strip()
        lab.is_('behind it, it is called off', 'called off' in why, why)
        time.sleep(2)
        amoeba('divide', lab.mother)
        s = spread(lab)
        lab.is_(
            'the next one works, and nothing is left over',
            sorted(s.values()) == [50, 50, 100] and left_over(lab) == [],
            (s, left_over(lab)),
        )
        lab.nothing_lost('nothing is lost', callers)
    if what == 'waits':
        # virtax asks her vmm every five seconds. When that has not answered in two, it does nothing with her for five,
        # and the next time for 30.
        tap, since = lab.family()['family']['members'][0]['tap'], sh('date', '+%F %T').strip()
        name = next(
            it for it in os.listdir('/sys/class/net') if int(open(f'/sys/class/net/{it}/ifindex').read()) == tap
        )
        vmm = sh('sudo', 'sh', '-c', f"grep -ls 'iff:.{name}$' /proc/[0-9]*/fdinfo/* | cut -d/ -f3 | sort -u").split()
        lab.is_('one process holds her tap', len(vmm) == 1, vmm)
        sh('sudo', 'kill', '-STOP', vmm[0])
        t = time.monotonic()
        try:
            # virtax writes its log in colours.
            while (
                not (
                    left := re.search(
                        rf'tried again later id={lab.mother} tries=2 .*',
                        re.sub(
                            r'\x1b\[[0-9;]*m',
                            '',
                            sh('sudo', 'journalctl', '-u', 'virtax-worker', '-o', 'cat', '--since', since),
                        ),
                    )
                )
                and time.monotonic() - t < 25
            ):
                time.sleep(0.1)
        finally:
            sh('sudo', 'kill', '-CONT', vmm[0])
        lab.is_('virtax leaves her alone for a while', left, left and left[0])
        d = amoeba('divide', lab.mother, check=False)
        lab.is_(
            'a division waits for that, and is no less one',
            isinstance(d, dict),
            d if isinstance(d, str) else {step: round(ms) for step, ms in d['steps']},
        )
        if isinstance(d, dict):
            judged(lab, d)
        lab.nothing_lost('nothing is lost', callers)
    if what == 'frozen':
        with Disk() as disk:
            disk.frozen(12)
            d = amoeba('divide', lab.mother)
            lab.is_('nobody waits for our own disk', d['gate_shut_ms'] < 2000, f"shut for {d['gate_shut_ms']:.0f} ms")
            disk.thawed()
            judged(lab, d)
            here, there = next(
                l.split()[2].split(':')
                for l in inside(lab.mother, 'cat', '/proc/net/tcp').splitlines()
                if l.split()[1].endswith(':1B58') and l.split()[3] == '01'
            )
            caller = '.'.join(str(b) for b in bytes.fromhex(here)[::-1]) + f':{int(there, 16)}'
            disk.frozen(12)
            began = time.monotonic()
            why = amoeba('isolate', lab.mother, '--caller', caller, check=False)
            took = time.monotonic() - began
            lab.is_(
                'who cannot be recorded is not isolated, and does not wait long to hear more',
                'called off' in str(why) and took < 10,
                f'{took:.1f} s: {why if type(why) is str else {k: why[k] for k in ("moved", "gate_shut_ms")}}',
            )
            disk.thawed()
            if 'called off' in str(why):
                it = amoeba('isolate', lab.mother, '--caller', caller)
                lab.is_(
                    'with a disk that answers it works',
                    it['moved'] == 1 and it['strays_left'] == 0,
                    {k: it[k] for k in ('moved', 'gate_shut_ms', 'strays_left')},
                )
            lab.nothing_lost('nothing is lost', callers)
    print(sh('sudo', 'amoeba', 'family'), end='')
sys.exit(lab.end())
