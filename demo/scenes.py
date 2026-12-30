#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Shows the terminal scenes of the video. Each scene is prepared first, prints that it is ready, and begins when you
press Enter, so there is no waiting while the camera runs. Use a large font and 100 columns.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 demo/scenes.py SCENE
  connection   one connection, while the machine it belongs to divides three times
  secret       many rooms behind one port: one half answers a newcomer's SYN, and the other half serves the connection.
               Captured at the taps of both machines
  programs     Amoeba's BPF programs at a tap, in front of virtax's own
  gate         a division without the gate, compared with one with it
  shell        a terminal session that is moved to a machine of its own while a command runs in it"""

import json, os, re, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'e2e'))
import lab as e2e
from lab import Arena, Lab, Swarm, address, amoeba, inside, sh, tap_at, vx

BOLD, RED, DIM, PLAIN = '\033[1m', '\033[31m', '\033[2m', '\033[0m'


def ready():
    input(f'{DIM}ready: press Enter{PLAIN}')
    print('\033[2J\033[H', end='', flush=True)


def next_():
    input()


def ran(words):
    print(f'{DIM}$ {words}{PLAIN}')


def quiet(*_):
    pass


e2e.say = quiet
short = lambda machine: machine[:12]


def connection():
    with Lab('scene-connection') as lab:
        lab.adopt()
        lab.callers(60, 20, 1800)
        time.sleep(1)
        here = address(lab.outside)
        # A division moves every second connection, in the order of the callers' ports and counting those at the
        # server's other port too. So the eighth connection moves three times.
        there = sorted(
            (int(l.split()[3].rsplit(':', 1)[1]), l.split()[4])
            for l in inside(lab.outside, 'netstat', '-tn').splitlines()
            if l.split()[5:] == ['ESTABLISHED'] and l.split()[4].startswith(f'{lab.address}:700')
        )
        port, owner = next(port for port, to in there[7::8] if to.endswith(':7000')), lab.mother
        ready()

        def show():
            line = next(l for l in inside(lab.outside, 'netstat', '-tn').splitlines() if f'{here}:{port} ' in l)
            print(
                f'  {" ".join(line.split()[3:])}\n  answered by {BOLD}{short(owner)}{PLAIN}, one of '
                f'{len(lab.members())}\n'
            )

        ran(f'netstat -tn | grep {port}      # on the caller')
        show()
        for _ in range(3):
            next_()
            ran(f'amoeba divide {short(owner)}')
            it = amoeba('divide', owner)
            print(
                f'  {it["moved"]} of {it["moved"] + it["stayed"]} connections moved, silent for '
                f'{it["gate_shut_ms"]:.0f} ms'
            )
            owner = next(m for m in lab.members() if port in lab.hers(m))
            show()
        next_()


def secret():
    by = 'GET /room/([^ /?]+)'
    with Arena('scene-secret', 8, by_name=True) as lab:
        amoeba('adopt', lab.mother, '--port', '7000', '--group-by', by)
        players = Swarm(lab, 80)
        players.all_there()
        daughter = amoeba('divide', lab.mother)['daughter']
        time.sleep(3)
        names = {lab.mother: 'mother', daughter: 'daughter'}
        at = {r: names[next(iter(m))] for r, m in lab.where().items()}
        taps = {names[m['machine']]: m['tap'] for m in lab.family()['family']['members']}
        # All members answer a SYN, and the BPF programs let only one answer through, that of the first member in this
        # list. The newcomer asks for a room of the other member.
        hears = json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'pinned', '/sys/fs/bpf/amoeba/HEARING'))
        whole = lambda it: it if isinstance(it, int) else int.from_bytes(bytes(int(x, 16) for x in it[:4]), 'little')
        first = next(whole(it['value']) for it in hears if whole(it['key']) == taps['mother'])
        speaks = next(who for who, tap in taps.items() if tap == first)
        room = next(r for r, m in sorted(at.items()) if m != speaks)
        taps['caller'] = tap_at(address(lab.outside))
        ready()
        ran(f"amoeba adopt {short(lab.mother)} --port 7000 --group-by '{by}'")
        ran(f'amoeba divide {short(lab.mother)}')
        print(
            '  '
            + '   '.join(
                f"{BOLD}{m}{PLAIN} has rooms {', '.join(str(r) for r, who in sorted(at.items()) if who == m)}"
                for m in ('mother', 'daughter')
            )
            + '\n'
        )
        next_()
        ran(f'tcpdump at the taps of all three, while a newcomer asks for room {room}')
        logs = {
            who: tempfile.NamedTemporaryFile('w+', errors='replace') for who in taps
        }  # files, because a pipe that is not read for a while would fill up
        ears = [
            subprocess.Popen(
                [
                    'sudo',
                    'timeout',
                    '4',
                    'tcpdump',
                    '-n',
                    '-S',
                    '-tt',
                    '-A',
                    '-i',
                    open_name(tap),
                    'tcp',
                    'port',
                    '7000',
                ],
                stdout=logs[who],
                stderr=subprocess.DEVNULL,
            )
            for who, tap in taps.items()
        ]
        time.sleep(1)
        newcomer = Swarm(lab, 1, '--rooms', '1', '--first', str(room))
        [ear.wait() for ear in ears]
        heard = {who: packets(open(log.name, errors='replace').read()) for who, log in logs.items()}
        call = next(p for p in heard['caller'] if p['flags'] == 'S')
        port = call['from']
        mine = {who: [p for p in it if port in (p['from'], p['to'])] for who, it in heard.items()}
        print(f"  the caller dials from port {port}")
        next_()
        assert sum(p['flags'] == 'S.' for p in mine['caller']) == 1
        for who in ('mother', 'daughter'):
            it = next((p for p in mine[who] if p['flags'] == 'S.'), None)
            print(
                f"  {who:<9} answers with sequence number {BOLD}{it['seq']}{PLAIN}"
                + (
                    f'   {BOLD}<- the caller gets this one{PLAIN}'
                    if who == speaks
                    else '   dropped at the tap: one is enough'
                )
                if it
                else f'  {who:<9} does not answer'
            )
        next_()
        said = next(p for p in mine['caller'] if 'GET /' in p['text'])
        print(
            f"  the caller says {BOLD}{re.search('GET /room/[^ ]*', said['text'])[0]}{PLAIN}, and goes on from "
            f"{said['ack']}"
        )
        next_()
        # What each half sends on this connection from then on.
        for who in ('mother', 'daughter'):
            print(
                f"  {who:<9} said "
                f"{sum(p['to'] == port and p['length'] > 0 and p['at'] > said['at'] for p in mine[who])} packets "
                f"of the game to it in the {max(p['at'] for p in mine['caller']) - said['at']:.1f} s after that"
            )
        print(f"\n  the newcomer plays: {newcomer.last['players']} here, {newcomer.last['lost']} lost")
        next_()
        newcomer.leave()
        players.leave()


def packets(said):
    """Parses the output of tcpdump into one dict for each packet."""
    them = []
    for l in said.splitlines():
        if it := re.match(r'(\d+\.\d+) IP [\d.]+\.(\d+) > [\d.]+\.(\d+): Flags \[(\S+)\](.*) length (\d+)', l):
            number = lambda name: next(iter(re.findall(rf'{name} (\d+)', it[5])), None)
            them.append(
                {
                    'at': float(it[1]),
                    'from': it[2],
                    'to': it[3],
                    'flags': it[4],
                    'seq': number('seq'),
                    'ack': number('ack'),
                    'clock': number('TS val'),
                    'length': int(it[6]),
                    'text': '',
                }
            )
        elif them:
            them[-1]['text'] += l
    return them


def programs():
    with Lab('scene-programs') as lab:
        lab.adopt()
        lab.callers(60, 20, 1800)
        time.sleep(1)
        d = amoeba('divide', lab.mother)['daughter']
        tap = next(m['tap'] for m in lab.family()['family']['members'] if m['machine'] == d)
        name = open_name(tap)
        ready()
        ran(f'bpftool net show dev {name}')
        for l in sh('sudo', 'bpftool', 'net', 'show', 'dev', name).splitlines():
            if 'tcx' in l:
                print('  ' + (BOLD if 'guest' in l and 'machine' not in l else '') + l + PLAIN)
        next_()
        ran('amoeba family')
        print(sh('sudo', 'amoeba', 'family', lab.mother))
        next_()


def open_name(tap):
    return next(
        l.split(':')[1].strip().split('@')[0] for l in sh('ip', '-o', 'link').splitlines() if l.startswith(f'{tap}:')
    )


def gate():
    said = {}
    for skip in ('gate', None):
        words = ['python3', 'e2e/by-hand.py'] + (['--skip', skip] if skip else [])
        print(f'{DIM}{" ".join(words)} ...{PLAIN}')
        began = time.monotonic()
        final = next(
            l for l in subprocess.run(words, capture_output=True, text=True).stdout.splitlines()[::-1] if 'FINAL' in l
        )
        said[' '.join(words)] = final, time.monotonic() - began
    ready()
    for words, (final, took) in said.items():
        ran(f'{words}      # ran a moment ago, for {took:.0f} s')
        it = dict(re.findall(r'(\w+)=(\d+)', final))
        colour = RED if it['hung'] != '0' else ''
        print(
            f'  {it["connections"]} connections, lost {it["lost"]}, {colour}{BOLD}heard nothing more: '
            f'{it["hung"]}{PLAIN}\n'
        )
        next_()


def shell():
    with Lab('scene-shell') as lab:
        secret, fake = 'sk-live-7f3c1e90aa55', 'sk-fake-000000000000'
        inside(lab.mother, 'sh', '-c', f'echo {secret} > /secret')
        inside(lab.mother, 'telnetd', '-p', '23', '-l', '/bin/sh')
        amoeba('adopt', lab.mother, '--port', '23', '--port', '7000')
        lab.callers(60, 20, 3600)
        print(
            f'In another terminal, the one to be shown:\n\n  vx machine exec {lab.outside} -- telnet '
            f'{lab.address} 23\n\nThere: cat /secret, then: i=0; while :; do echo $((i=i+1)); sleep 0.2; '
            f'done\nThen press Enter here.'
        )
        input()
        at = lambda: [
            int(l.split()[3].rsplit(':', 1)[1])
            for l in inside(lab.outside, 'netstat', '-tn').splitlines()
            if l.split()[4:] == [f'{lab.address}:23', 'ESTABLISHED']
        ]
        while not (ports := at()):
            input('Nobody has opened it yet. Press Enter once it is open.')
        port = ports[0]
        with tempfile.NamedTemporaryFile('w') as swap:
            swap.write(f'{secret} {fake}\n')
            swap.flush()
            ready()
            ran(f'amoeba isolate {short(lab.mother)} --caller {address(lab.outside)}:{port} --swap secrets')
            next_()
            it = amoeba('isolate', lab.mother, '--caller', f'{address(lab.outside)}:{port}', '--swap', swap.name)
        print(
            f'  the session has {BOLD}{short(it["daughter"])}{PLAIN} for itself, the other {it["stayed"]} '
            f'connections stay\n  fakes in {it["swapped"]["in_files"]} places in files and '
            f'{it["swapped"]["in_memory"]} in memory\n\n{DIM}There: Ctrl-C, and cat /secret again.{PLAIN}'
        )
        next_()


if len(sys.argv) != 2 or sys.argv[1] not in ('connection', 'secret', 'programs', 'gate', 'shell'):
    sys.exit(__doc__)
{'connection': connection, 'secret': secret, 'programs': programs, 'gate': gate, 'shell': shell}[sys.argv[1]]()
