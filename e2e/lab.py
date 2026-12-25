# SPDX-License-Identifier: Apache-2.0
"""What the tests against the virtax on this server share. All a test makes carries the label amoeba.family=NAME, so tests
with different names can run side by side, and each cleans up after itself."""
import json, os, re, socket, subprocess, sys, time
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
T0 = time.monotonic(); PUBLIC = '10.45.15.238'; BUSYBOX = 'docker.io/library/busybox:1.37'

def say(*w): print(f'{time.monotonic() - T0:7.3f}s ', *w, flush=True)
def sh(*w, check=True, **k):
    r = subprocess.run(w, capture_output=True, text=True, **k)
    if check and r.returncode: sys.exit(f'{" ".join(w)[:200]}: {r.stdout[-600:]}{r.stderr[-600:]}')
    return r.stdout
def vx(*w, **k): return sh('vx', *w, **k)
def amoeba(*w, check=True):
    """An order to the daemon. The answer, or the reason as text when it failed and `check` is off."""
    r = subprocess.run(['sudo', 'amoeba', '--json', *w], capture_output=True, text=True)
    if r.returncode and check: sys.exit(f'amoeba {" ".join(w)}: {r.stderr}')
    return r.stderr.strip() if r.returncode else next(iter(json.loads(r.stdout).values()))
def inside(m, *w, **k): return vx('machine', 'exec', m, '--', *w, **k).strip()
def machine(m): return json.loads(vx('machine', 'get', m, '--json'))
def address(m): return next(d['address'] for d in machine(m)['shape']['devices'] if d['kind'] == 'net')
def write(m, *files):
    for f in files: vx('machine', 'fs', 'write', m, '/' + os.path.basename(f), '--input', f, '--mode', '755')

class Said:
    """A command inside a machine that outlives a restart of virtax's worker, and all it says."""
    n = 0
    def __init__(self, m, *w):
        Said.n += 1; self.m, self.log, self.lines = m, f'/tmp/said{Said.n}', []
        inside(m, 'sh', '-c', f'setsid {" ".join(w)} > {self.log} 2>&1 < /dev/null &')
    def read(self): self.lines = inside(self.m, 'cat', self.log, check=False).splitlines(); return self.lines
    def until(self, what, wait=60):
        t = time.monotonic()
        while not any(what in l for l in self.read()):
            if time.monotonic() - t > wait: sys.exit(f'waited for {what!r}: {self.lines[-5:]}')
            time.sleep(0.1)
        return next(l for l in self.lines if what in l)

class Lab:
    """A mother with rig/server in her, and a machine with callers and what the mother calls herself."""
    def __init__(self, name, memory=None):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0; self.clean()
        self.network = self.made('network', 'create'); first = self.made('disk', 'from-image', BUSYBOX); vx('disk', 'wait', first)
        second = self.made('disk', 'copy', first); vx('disk', 'wait', second); net = ['--net', f'eth0={self.network}']
        self.mother = self.made('machine', 'create', first, '--name', 'mother', *net, '--service', 'amoeba', *(['--memory', memory] if memory else []), '--', 'sh', '-c', 'while [ ! -e /go ]; do sleep 0.1; done; [ ! -x /bulk ] || /bulk serve 7003 & exec /server $(cat /go)')
        self.outside = self.made('machine', 'create', second, '--name', 'callers', *net, '--', 'sleep', '86400')
        for m in (self.mother, self.outside): vx('machine', 'wait', m, 'running')
        write(self.mother, 'rig/server', 'rig/bulk'); write(self.outside, 'rig/callers', 'rig/upstream', 'rig/bulk')
        self.address = address(self.mother); self.up = Said(self.outside, '/upstream'); inside(self.mother, 'sh', '-c', f'echo {address(self.outside)} > /go')
        say(f'mother {self.mother} at {self.address}, callers {self.outside}')
    def __enter__(self): return self
    def __exit__(self, *_): self.clean()
    def made(self, kind, verb, *w): return json.loads(vx(kind, verb, *self.label, '--json', *w))['id']
    def callers(self, talking, quiet, seconds):
        c = Said(self.outside, '/callers', str(talking), str(quiet), str(seconds), self.address, '7000'); c.until('connected'); return c
    def adopt(self): say(amoeba('adopt', self.mother, '--port', '7000', '--port', '7002', '--port', '7003'))
    def family(self): return amoeba('family', self.mother)[0]
    def is_(self, what, ok, seen=''): self.bad += not ok; say(f'{"pass" if ok else "FAIL"}: {what}' + (f': {seen}' if seen != '' else ''))
    def nothing_lost(self, what, callers, wait=90):
        """Waits for the callers' end and checks that nobody was lost, hung or told something wrong."""
        final = callers.until('FINAL', wait); self.is_(what, re.search(r'lost=0 hung=0 wrong=0 quiet_unanswered=0', final), final)
    def clean(self):
        ours = lambda kind, label: [x['id'] for x in json.loads(vx(kind, 'list', *label, '--json'))[kind + 's']]
        mothers = [m for m in ours('machine', self.label)]
        for m in mothers:  # her daughters carry her id
            label = ['--label', f'amoeba.family={m}']
            for d in ours('machine', label): self.gone(d)
            for kind in ('point', 'disk'):
                for x in ours(kind, label): vx(kind, 'remove', x, check=False)
        for m in mothers: self.gone(m)
        for kind in ('point', 'disk', 'network'):
            for x in ours(kind, self.label): vx(kind, 'remove', x, check=False)
    def gone(self, m): vx('machine', 'stop', '--force', '--wait', m, check=False); vx('machine', 'remove', m, check=False)
    def end(self): print('pass' if not self.bad else f'{self.bad} failed'); return self.bad > 0
