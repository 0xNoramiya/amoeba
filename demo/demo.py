#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""The demo, from nothing to eight machines and back to nothing: an arena with one thread, a swarm of players, and a
daemon that divides the arena whenever it is too busy.
  python3 demo/demo.py [PLAYERS [SECONDS]]     SECONDS: how long to go on once there are eight
With ?player=PORT behind its address the page joins as one more player, the red grain, when the arena answers at that
port of the host the page came from. From outside the arena is at port 30000 of this server."""
import json, os, subprocess, sys, threading, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'e2e'))
from lab import BUSYBOX, Lab, address, amoeba, inside, say, vx, write
players = int(sys.argv[1]) if len(sys.argv) > 1 else 2000; seconds = int(sys.argv[2]) if len(sys.argv) > 2 else 30
MOST, NODE, OUTSIDE = 8, 'docker.io/library/node:24-alpine', 30000

class Demo(Lab):
    def __init__(self):
        self.name, self.label, self.bad, self.last = 'demo', ['--label', 'amoeba.family=demo'], 0, None; self.clean()
        self.network = self.made('network', 'create'); net = ['--net', f'eth0={self.network}']
        disks = [self.made('disk', 'from-image', image) for image in (NODE, BUSYBOX)]
        for disk in disks: vx('disk', 'wait', disk)
        self.mother = self.made('machine', 'create', disks[0], '--name', 'arena', '--cpus', '1', '--memory', '512MiB', *net, '--service', 'amoeba', '--', 'sh', '-c', 'while [ ! -e /go ]; do sleep 0.1; done; exec node /arena.js 7000')
        self.outside = self.made('machine', 'create', disks[1], '--name', 'swarm', *net, '--', 'sleep', '86400')
        for m in (self.mother, self.outside): vx('machine', 'wait', m, 'running')
        write(self.mother, 'demo/arena/arena.js'); write(self.outside, 'target/x86_64-unknown-linux-musl/release/swarm')
        self.address = address(self.mother); inside(self.mother, 'touch', '/go')
        while ':1B58 ' not in inside(self.mother, 'cat', '/proc/net/tcp', '/proc/net/tcp6'): time.sleep(0.05)
        vx('port', 'allocate', 'ports', 'tcp', '--port', str(OUTSIDE), '--to', f'{self.mother}:eth0:7000', *self.label)
        say(f'the arena is {self.mother}, at {self.address}:7000, and at port {OUTSIDE} of this server')
    def clean(self):
        for port in json.loads(vx('port', 'list', *self.label, '--json'))['ports']: vx('port', 'release', port['id'], check=False)
        super().clean()
    def play(self):
        """The swarm, whose lines go to the dish as they come."""
        it = subprocess.Popen(['vx', 'machine', 'exec', self.outside, '--', '/swarm', f'{self.address}:7000', '--players', str(players), '--seconds', '86400'], stdout=subprocess.PIPE, text=True)
        relay = subprocess.Popen(['sudo', 'amoeba', 'heard', '-'], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, text=True)
        def pass_on():
            for line in it.stdout:
                self.last = json.loads(line); relay.stdin.write(line); relay.stdin.flush()
        threading.Thread(target=pass_on, daemon=True).start(); self.swarm = it

with Demo() as demo:
    demo.play()
    while not demo.last or demo.last['players'] < players:
        if demo.swarm.poll() is not None: sys.exit('the swarm has ended')
        time.sleep(0.2)
    say(f'{players} players are there: {demo.last}')
    # Above half a processor: 2,000 players are then too many for four machines, and eight have a third of one to do each.
    say(amoeba('adopt', demo.mother, '--port', '7000')); say(amoeba('watch', demo.mother, '--above', '50', '--below', '10', '--for', '5', '--at-most', str(MOST)))
    known, since, full = 1, time.monotonic(), None
    while full is None or time.monotonic() - full < seconds:
        time.sleep(1); spread, seen = demo.spread(), demo.last
        if len(spread) != known: known = len(spread); say(f'{known} machines with {sorted(spread.values(), reverse=True)} players; {json.dumps(seen)}')
        if known >= MOST and full is None: full = time.monotonic()
        if time.monotonic() - since > 600: say('it is not going to be eight'); demo.bad += 1; break
    seen = demo.last
    demo.is_(f'{MOST} machines, and nobody was cut off', known == MOST and seen['lost'] == 0 and seen['wrong'] == 0 and seen['players'] == players, json.dumps(seen))
    amoeba('watch', demo.mother, '--off'); demo.swarm.terminate(); failed = demo.end()
sys.exit(failed)
