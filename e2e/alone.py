#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""An isolated daughter reaches no other machine, also when our programs are not at her tap.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/alone.py
A program in the mother, and so in each daughter, says a datagram every millisecond to the callers' machine, which writes
down whom it hears. That is to be the mother and nobody else: when the daemon stands still while the daughter starts, when
a division is called off and virtax does not answer it, and when the daughter is retired."""
import sys
from lab import *
HOST, PORT = re.search(r'([\d.]+):(\d+)', os.environ['VIRTAX_API']).groups()

def taps():
    """The taps our programs have a member for."""
    return {int.from_bytes(bytes(int(x, 16) for x in e['key']), 'little') for e in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/MEMBERS'))}
class Log:
    """What the daemon prints from here on."""
    def __init__(self): self.it = subprocess.Popen(['sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '-n', '0', '-f'], stdout=subprocess.PIPE, text=True); time.sleep(0.5)
    def until(self, *what):
        for line in self.it.stdout:
            if any(re.match(' *' + w, line) for w in what): return line.strip()
class Unheard:
    """virtax's API does not answer the daemon. It answers us, who are not root, and virtax's own parts, which use another address."""
    RULE = ['OUTPUT', '-p', 'tcp', '-d', HOST, '--dport', PORT, '-m', 'owner', '--uid-owner', '0', '-j', 'REJECT', '--reject-with', 'tcp-reset']
    def __enter__(self): sh('sudo', 'iptables', '-I', *self.RULE)
    def __exit__(self, *_): sh('sudo', 'iptables', '-D', *self.RULE)

with Lab('alone') as lab:
    write(lab.mother, 'rig/knock'); write(lab.outside, 'rig/knock'); here = address(lab.outside)
    ear = Said(lab.outside, '/knock', 'hear', '9999'); Said(lab.mother, '/knock', here, '9999'); ear.until(f'heard {lab.address}')
    lab.adopt(); others = lab.callers(20, 5, 100); label = ['--label', f'amoeba.family={lab.mother}', '--json']
    ports = lambda: {int(w[3].rsplit(':', 1)[1]) for w in map(str.split, inside(lab.outside, 'netstat', '-tn').splitlines()) if w[4:5] == [f'{lab.address}:7000']}
    networks = lambda: [n['id'] for n in json.loads(vx('network', 'list', *label))['networks']]
    daughters = lambda: [m['id'] for m in json.loads(vx('machine', 'list', *label))['machines']]
    def caller():
        """One more, to be isolated."""
        before = ports(); one = Said(lab.outside, '/callers', '1', '0', '600', lab.address, '7000'); one.until('connected '); port, = ports() - before; return one, port
    def isolate(port): return subprocess.Popen(['sudo', 'amoeba', 'isolate', lab.mother, '--caller', f'{here}:{port}'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    def only_the_mother(what):
        heard = {l.split()[1] for l in ear.read()}; lab.is_(what, heard == {lab.address}, f'heard {sorted(heard)}, the mother is {lab.address}')
    def hangs_up(one, what):
        """The caller who was isolated leaves in good order, and whoever is left of the daughters goes."""
        inside(lab.outside, 'sh', '-c', 'kill -USR1 $(pgrep -f "^/callers 1 0")'); lab.nothing_lost(what, one)
        for m in lab.members()[1:]: amoeba('retire', m, '--drain')

    # 1. She runs and the daemon does not: it stands still from the moment she is placed.
    for tried in range(1, 7):
        one, port = caller(); log, known, pid = Log(), taps(), daemon(); it = isolate(port); log.until('placed'); sh('sudo', 'kill', '-STOP', pid); early = taps() == known
        if early: break
        sh('sudo', 'kill', '-CONT', pid); it.communicate(); hangs_up(one, 'too late, once more')
    lab.is_('the daemon stands still before its programs are at her tap', early, f'at try {tried}')
    d, = daughters(); vx('machine', 'wait', d, 'running'); time.sleep(2); say(f'{d} runs at {address(d)}, on {"a network of her own" if networks() else "the network of all"}')
    sh('sudo', 'kill', '-CONT', pid); said = it.communicate()[0].strip(); say('whoever asked was told:', said[-300:])
    only_the_mother('she is not heard before our programs are there'); lab.is_('and the division is called off', 'called off' in said and lab.members() == [lab.mother])
    hangs_up(one, 'her caller lost nothing')

    # 2. She runs, the division is called off, and virtax cannot be asked to remove her.
    one, port = caller(); log, known = Log(), taps(); it = isolate(port); log.until('running')
    with Unheard():
        said = it.communicate()[0].strip(); say('whoever asked was told:', said[-300:]); kept = taps() - known; time.sleep(2)
        runs = [machine(d)['phase'] for d in daughters()]; lab.is_('it is called off, and she still runs', 'called off' in said and runs == ['running'], runs)
        lab.is_('our programs stay at her tap', len(kept) == 1, kept)
    only_the_mother('she is not heard'); hangs_up(one, 'her caller lost nothing')

    # 3. The next division takes away what that one left. She is on a network of her own, and is retired.
    one, port = caller(); it = isolate(port); said = it.communicate()[0].strip(); say(said[-300:]); time.sleep(1.5); d = lab.members()[1]
    net = lambda m: next(x['network'] for x in machine(m)['shape']['devices'] if x['kind'] == 'net')
    lab.is_('the next division takes her away, and our programs from her tap', lab.left_over() == [] and not taps() & kept, (lab.left_over(), taps() & kept))
    lab.is_('the new one is on a network of her own', networks() == [net(d)] != [net(lab.mother)], networks())
    hangs_up(one, 'her caller lost nothing'); time.sleep(0.5); only_the_mother('she is not heard on her way out'); lab.is_('her network goes with her', networks() == [] and lab.members() == [lab.mother], networks())
    lab.nothing_lost('nobody else lost anything', others)
sys.exit(lab.end())
