#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""What the video shows beside the page. Each scene is prepared out of sight, says that it is ready, and begins when you
press Enter: nothing has to be waited for while the camera runs. Use a large font and 100 columns.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 demo/scenes.py SCENE
  connection   one connection, while the machine it was opened to divides three times
  programs     our programs at a tap, in front of virtax's own
  gate         a division without the gate beside one with it
  shell        a terminal session that is moved to a machine of its own while a command runs in it"""
import os, re, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'e2e'))
import lab as e2e
from lab import Lab, address, amoeba, inside, sh, vx
BOLD, RED, DIM, PLAIN = '\033[1m', '\033[31m', '\033[2m', '\033[0m'

def ready(): input(f'{DIM}ready: press Enter{PLAIN}'); print('\033[2J\033[H', end='', flush=True)
def next_(): input()
def ran(words): print(f'{DIM}$ {words}{PLAIN}')
def quiet(*_): pass
e2e.say = quiet
short = lambda machine: machine[:12]

def connection():
    with Lab('scene-connection') as lab:
        lab.adopt(); lab.callers(60, 20, 1800); time.sleep(1); here = address(lab.outside)
        # A division moves every second connection in the order of the callers' ports: this one moves each time.
        ports = sorted(int(l.split()[3].rsplit(':', 1)[1]) for l in inside(lab.outside, 'netstat', '-tn').splitlines() if l.split()[4:] == [f'{lab.address}:7000', 'ESTABLISHED'])
        port, owner = ports[7], lab.mother; ready()
        def show():
            line = next(l for l in inside(lab.outside, 'netstat', '-tn').splitlines() if f'{here}:{port} ' in l)
            print(f'  {" ".join(line.split()[3:])}\n  answered by {BOLD}{short(owner)}{PLAIN}, one of {len(lab.members())}\n')
        ran(f'netstat -tn | grep {port}      # on the caller'); show()
        for _ in range(3):
            next_(); ran(f'amoeba divide {short(owner)}'); it = amoeba('divide', owner); print(f'  {it["moved"]} of {it["moved"] + it["stayed"]} connections moved, silent for {it["gate_shut_ms"]:.0f} ms')
            owner = next(m for m in lab.members() if port in lab.hers(m)); show()
        next_()

def programs():
    with Lab('scene-programs') as lab:
        lab.adopt(); lab.callers(60, 20, 1800); time.sleep(1); d = amoeba('divide', lab.mother)['daughter']
        tap = next(m['tap'] for m in lab.family()['family']['members'] if m['machine'] == d); name = open_name(tap); ready()
        ran(f'bpftool net show dev {name}')
        for l in sh('sudo', 'bpftool', 'net', 'show', 'dev', name).splitlines():
            if 'tcx' in l: print('  ' + (BOLD if 'guest' in l and 'machine' not in l else '') + l + PLAIN)
        next_(); ran('amoeba family'); print(sh('sudo', 'amoeba', 'family', lab.mother)); next_()

def open_name(tap): return next(l.split(':')[1].strip().split('@')[0] for l in sh('ip', '-o', 'link').splitlines() if l.startswith(f'{tap}:'))

def gate():
    said = {}
    for skip in ('gate', None):
        words = ['python3', 'e2e/by-hand.py'] + (['--skip', skip] if skip else []); print(f'{DIM}{" ".join(words)} ...{PLAIN}')
        said[' '.join(words)] = next(l for l in subprocess.run(words, capture_output=True, text=True).stdout.splitlines()[::-1] if 'FINAL' in l)
    ready()
    for words, final in said.items():
        ran(words); it = dict(re.findall(r'(\w+)=(\d+)', final)); colour = RED if it['hung'] != '0' else ''
        print(f'  {it["connections"]} connections, lost {it["lost"]}, {colour}{BOLD}hanging for ever {it["hung"]}{PLAIN}\n'); next_()

def shell():
    with Lab('scene-shell') as lab:
        secret, fake = 'sk-live-7f3c1e90aa55', 'sk-fake-000000000000'
        inside(lab.mother, 'sh', '-c', f'echo {secret} > /secret'); inside(lab.mother, 'telnetd', '-p', '23', '-l', '/bin/sh'); amoeba('adopt', lab.mother, '--port', '23', '--port', '7000'); lab.callers(60, 20, 3600)
        print(f'In another terminal, the one to be shown:\n\n  vx machine exec {lab.outside} -- telnet {lab.address} 23\n\nThere: cat /secret, then: i=0; while :; do echo $((i=i+1)); sleep 0.2; done\nThen press Enter here.'); input()
        at = lambda: [int(l.split()[3].rsplit(':', 1)[1]) for l in inside(lab.outside, 'netstat', '-tn').splitlines() if l.split()[4:] == [f'{lab.address}:23', 'ESTABLISHED']]
        while not (ports := at()): input('Nobody has opened it yet. Press Enter once it is open.')
        port = ports[0]
        with tempfile.NamedTemporaryFile('w') as swap:
            swap.write(f'{secret} {fake}\n'); swap.flush(); ready(); ran(f'amoeba isolate {short(lab.mother)} --caller {address(lab.outside)}:{port} --swap secrets'); next_()
            it = amoeba('isolate', lab.mother, '--caller', f'{address(lab.outside)}:{port}', '--swap', swap.name)
        print(f'  the session has {BOLD}{short(it["daughter"])}{PLAIN} for itself, the other {it["stayed"]} connections stay\n  fakes in {it["swapped"]["in_files"]} places in files and {it["swapped"]["in_memory"]} in memory\n\n{DIM}There: Ctrl-C, and cat /secret again.{PLAIN}'); next_()

if len(sys.argv) != 2 or sys.argv[1] not in ('connection', 'programs', 'gate', 'shell'): sys.exit(__doc__)
{'connection': connection, 'programs': programs, 'gate': gate, 'shell': shell}[sys.argv[1]]()
