#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""An isolated daughter reaches no other machine, also when our programs are not at her tap.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/alone.py
A program in the mother, and so in each daughter, says a datagram every millisecond to the callers' machine, which writes
down whom it hears. That is to be the mother and nobody else: when the daemon stands still while the daughter starts, when
a division is called off and virtax does not answer it, and when the daughter is retired."""

import sys
from lab import *


def taps():
    """The taps our programs have a member for."""
    return {
        int.from_bytes(bytes(int(x, 16) for x in e['key']), 'little')
        for e in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/MEMBERS'))
    }


class Log:
    """What the daemon prints from here on."""

    def __init__(self):
        self.it = follow_journal()

    def until(self, *what):
        for line in map(bytes.decode, self.it.stdout):
            if any(re.match(' *' + w, line) for w in what):
                return line.strip()


class Unheard:
    """virtax's API does not answer the daemon. It answers us and virtax's own parts, which are other services."""

    RULE = (
        'add rule inet amoeba_e2e out socket cgroupv2 level 2 "system.slice/amoeba.service" tcp dport 7400 '
        'reject with tcp reset'
    )

    def __enter__(self):
        sh(
            'sudo',
            'nft',
            'add table inet amoeba_e2e; add chain inet amoeba_e2e out { type filter hook output priority 0 ; }; '
            + self.RULE,
        )

    def __exit__(self, *_):
        sh('sudo', 'nft', 'delete table inet amoeba_e2e')


class Halted:
    """The daemon stands still from the moment there is one more tap. It looks for one every 2 ms, this without a pause."""

    CODE = (
        "import os, sys; there = set(os.listdir('/sys/class/net')); print('ready', flush=True)\nwhile "
        "set(os.listdir('/sys/class/net')) <= there: pass\nos.kill(int(sys.argv[1]), 19); print('halted', "
        "flush=True)"
    )

    def __init__(self):
        self.pid = daemon()
        self.it = subprocess.Popen(
            ['sudo', 'timeout', '20', 'python3', '-c', self.CODE, self.pid], stdout=subprocess.PIPE, text=True
        )
        self.it.stdout.readline()

    def wait(self):
        return self.it.stdout.readline().strip() == 'halted'

    def go_on(self):
        sh('sudo', 'kill', '-CONT', self.pid)


with Lab('alone') as lab:
    write(lab.mother, 'rig/knock')
    write(lab.outside, 'rig/knock')
    here = address(lab.outside)

    def listens():
        """Forgets whom it heard, and listens again."""
        inside(lab.outside, 'sh', '-c', 'pkill -f "^/knock hear"', check=False)
        ear = Said(lab.outside, '/knock', 'hear', '9999')
        ear.until(f'heard {lab.address}')
        return ear

    Said(lab.mother, '/knock', here, '9999')
    ear = listens()
    lab.adopt()
    others = lab.callers(20, 5, 600)
    label = ['--label', f'amoeba.family={lab.mother}', '--json']
    ports = lambda: {
        int(w[3].rsplit(':', 1)[1])
        for w in map(str.split, inside(lab.outside, 'netstat', '-tn').splitlines())
        if w[4:5] == [f'{lab.address}:7000']
    }
    networks = lambda: [n['id'] for n in json.loads(vx('network', 'list', *label))['networks']]
    daughters = lambda: [m['id'] for m in json.loads(vx('machine', 'list', *label))['machines']]

    def caller():
        """One more, to be isolated."""
        before = ports()
        one = Said(lab.outside, '/callers', '1', '0', '600', lab.address, '7000')
        one.until('connected ')
        (port,) = ports() - before
        return one, port

    def isolate(port):
        return subprocess.Popen(
            ['sudo', 'amoeba', 'isolate', lab.mother, '--caller', f'{here}:{port}'],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )

    def only_the_mother(what):
        heard = {l.split()[1] for l in ear.read()}
        lab.is_(what, heard == {lab.address}, f'heard {sorted(heard)}, the mother is {lab.address}')

    def hangs_up(one, what, who='1 0'):
        """The caller who was isolated leaves in good order, and whoever is left of the daughters goes."""
        inside(lab.outside, 'sh', '-c', f'kill -USR1 $(pgrep -f "^/callers {who}")')
        lab.nothing_lost(what, one)
        for m in lab.members()[1:]:
            amoeba('retire', m, '--drain')

    # 1. She runs, and the daemon stands still before it can put our programs at her tap.
    one, port = caller()
    known, still = taps(), Halted()
    it = isolate(port)
    halted = still.wait()
    lab.is_('the daemon stands still before its programs are at her tap', halted and taps() == known)
    (d,) = daughters()
    vx('machine', 'wait', d, 'running')
    time.sleep(2)
    say(f'{d} runs at {address(d)}, on {"a network of her own" if networks() else "the network of all"}')
    still.go_on()
    said = it.communicate()[0].strip()
    say('whoever asked was told:', said[-300:])
    only_the_mother('she is not heard before our programs are there')
    lab.is_('and the division is called off', 'called off' in said and lab.members() == [lab.mother])
    hangs_up(one, 'her caller lost nothing')

    # 2. The division is called off, and virtax does not answer when the daemon wants to remove her. So she goes on
    # running, until the next division takes her away, or the daemon as it starts.
    for again in (False, True):
        one, port = caller()
        known, still = taps(), Halted()
        it = isolate(port)
        still.wait()
        (d,) = daughters()
        vx('machine', 'wait', d, 'running')
        # Until virtax's answer to her start has come too.
        time.sleep(1)
        with Unheard():
            still.go_on()
            said = it.communicate()[0].strip()
            say('whoever asked was told:', said[-300:])
            kept = taps() - known
            if again:
                sh('sudo', 'systemctl', 'stop', 'amoeba')
                say('the daemon is stopped')
            ear = listens()
            time.sleep(2)
            runs = [machine(d)['phase'] for d in daughters()]
            lab.is_('it is called off, and she still runs', 'called off' in said and runs == ['running'], runs)
            only_the_mother('she is not heard')
            lab.is_('our programs stay at her tap', len(kept) == 1 and kept <= taps(), (kept, taps()))
        if again:
            sh('sudo', 'systemctl', 'start', 'amoeba')
            for _ in range(100):
                if not daughters():
                    break
                time.sleep(0.1)
            only_the_mother('nor while the daemon starts and takes her away')
            lab.is_('she is gone', daughters() == [], daughters())
        hangs_up(one, 'her caller lost nothing')
        ear = listens()
        one, port = caller()
        it = isolate(port)
        said = it.communicate()[0].strip()
        say(said[-300:])
        time.sleep(1.5)
        d = lab.members()[1]
        lab.is_(
            'she is gone, and our programs from her tap',
            lab.left_over() == [] and not taps() & kept,
            (lab.left_over(), taps() & kept),
        )

        # 3. The new one is on a network of her own, and is retired.
        net = lambda m: next(x['network'] for x in machine(m)['shape']['devices'] if x['kind'] == 'net')
        lab.is_('the new one is on a network of her own', networks() == [net(d)] != [net(lab.mother)], networks())
        hangs_up(one, 'her caller lost nothing')
        time.sleep(0.5)
        only_the_mother('she is not heard on her way out')
        lab.is_('her network goes with her', networks() == [] and lab.members() == [lab.mother], networks())
    hangs_up(others, 'nobody else lost anything', '20 5')
sys.exit(lab.end())
