#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests `isolate`: one caller, in a shell with a running command, is moved to a machine of its own.
  . ~/virtax-one/env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/isolate.py
The terminal must show no interruption. In the isolated machine the secret is replaced by a fake, and stays replaced
when the real one changes. No other machine can be reached from there, and all of the caller's traffic is recorded."""

import re, sys, tempfile
from lab import *

SECRET, FAKE, CHANGED, OTHER = (
    'sk-live-7f3c1e90aa55',
    'sk-fake-000000000000',
    'sk-live-changed-1234',
    'sk-live-without-a-fake',
)


class Shell:
    """A telnet session from the callers' machine, and everything its terminal shows."""

    def __init__(self, lab):
        self.m = lab.outside
        inside(self.m, 'sh', '-c', 'mkfifo /in; setsid sleep 86400 > /in 2> /dev/null < /dev/null &')
        self.shown = Said(self.m, 'sh', '-c', f'"telnet {lab.address} 23 < /in"')
        self.shown.until('#')
        self.port = next(
            int(l.split()[3].rsplit(':', 1)[1])
            for l in inside(self.m, 'netstat', '-tn').splitlines()
            if l.split()[4:5] == [f'{lab.address}:23']
        )

    def type(self, line):
        inside(self.m, 'sh', '-c', f"printf '%b' '{line}' > /in")

    def ticks(self):
        return [int(l.split()[1]) for l in self.shown.read() if re.fullmatch(r'tick \d+', l.strip())]

    def ran(self, command, wait=15):
        """Runs a command in the shell and returns its output, up to an end marker. The marker is typed with two quotes
        in it, so the terminal's echo of the line does not match."""
        n = f'{time.monotonic_ns()}'
        had = len(self.shown.read())
        self.type(f'{command}; echo en""d{n}\\n')
        self.shown.until(f'end{n}', wait)
        return '\n'.join(self.shown.lines[had:])


def search(m):
    return tuple(
        map(int, re.findall(r'\d+', inside(m, '/find', bytes(255 - b for b in SECRET.encode()).hex()).splitlines()[-1]))
    )


# These secrets come from virtax, which writes their files itself, and writes them again when a secret changes or when
# virtax's worker restarts.
for left in json.loads(vx('secret', 'store', 'list', '--label', 'amoeba.family=isolate', '--json'))['stores']:
    vx('secret', 'store', 'remove', left['id'])
store = json.loads(
    vx(
        'secret',
        'store',
        'create',
        '--name',
        'isolate',
        '--label',
        'amoeba.family=isolate',
        '--secret',
        'KEY=-',
        '--json',
        input=SECRET,
    )
)['id']
vx('secret', 'set', f'{store}/OTHER', input=OTHER)
with Lab(
    'isolate',
    given=['--file', f'/run/secrets/key={store}/KEY:0400', '--file', f'/run/secrets/other={store}/OTHER:0400'],
) as lab:
    write(lab.mother, 'rig/find')
    inside(
        lab.mother,
        'sh',
        '-c',
        (
            f'echo {SECRET} > /secret; echo {SECRET} > /tmp/copy; SECRET={SECRET} setsid sleep 86400 > /dev/null 2>&1 '
            f'< /dev/null &'
        ),
    )
    inside(lab.mother, 'telnetd', '-p', '23', '-l', '/bin/sh')
    say(amoeba('adopt', lab.mother, '--port', '7000', '--port', '7002', '--port', '23'))
    others = lab.callers(80, 20, 40)
    shell = Shell(lab)
    here = address(lab.outside)
    lab.is_('the secret is in files and in memory', all(n > 0 for n in search(lab.mother)), search(lab.mother))
    lab.is_('the session reads it', SECRET in shell.ran('cat /secret'))
    lab.is_(
        'and reaches another machine',
        '0% packet loss' in shell.ran(f'ping -c 1 -W 2 {here}').replace('100% packet loss', ''),
    )
    shell.type('i=0; while :; do i=$((i+1)); echo tick $i; sleep 0.1; done\\n')
    time.sleep(2)
    with tempfile.NamedTemporaryFile('w') as pairs:
        pairs.write(f'{SECRET} {FAKE}\n')
        pairs.flush()
        why = amoeba('isolate', lab.mother, '--caller', f'{here}:{shell.port + 1}', check=False)
        lab.is_('a caller who is none is refused', 'is no caller' in str(why), why)
        lab.is_('and nothing is left over of that', lab.left_over() == [], lab.left_over())
        it = amoeba('isolate', lab.mother, '--caller', f'{here}:{shell.port}', '--swap', pairs.name)
    d = it['daughter']
    say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in it['steps']), f'| gate shut {it["gate_shut_ms"]:.0f}')
    lab.is_(
        'one connection moved',
        (it['moved'], it['stayed'], it['strays_left'], it['remarks']) == (1, 100, 0, []),
        {k: it[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'swapped')},
    )
    ticks = shell.ticks()
    time.sleep(2)
    more = shell.ticks()
    lab.is_(
        'the terminal shows no break',
        len(ticks) > 30 and ticks == list(range(1, len(ticks) + 1)) and more[-1] > ticks[-1] + 10,
        f'{len(ticks)} ticks',
    )
    shell.type('\\003')
    said = shell.ran('cat /secret /tmp/copy /run/secrets/key')
    lab.is_('the session reads the fake now', said.count(FAKE) == 3 and SECRET not in said)
    said = shell.ran('cat /run/secrets/other')
    lab.is_(
        'one that got no fake is gone in her, and still in the mother',
        'No such file' in said and OTHER not in said and inside(lab.mother, 'cat', '/run/secrets/other') == OTHER,
        said.splitlines()[-2:-1],
    )
    lab.is_('the secret is nowhere in her files, nor in her processes', search(d) == (0, 0), search(d))
    lab.is_('and as it was in the mother', inside(lab.mother, 'cat', '/secret') == SECRET)
    said = shell.ran(
        f'ping -c 2 -W 1 {here}; ping -c 1 -W 1 1.1.1.1; telnet {here} 7001 < /dev/null & sleep 3; kill %1', 30
    )
    lab.is_(
        'she reaches nobody', '100% packet loss' in said and 'Connected' not in said and ' 0% packet loss' not in said
    )
    vx('secret', 'set', f'{store}/KEY', input=CHANGED)
    key = lambda: inside(lab.mother, 'cat', '/run/secrets/key')
    t = time.monotonic()
    while key() != CHANGED and time.monotonic() - t < 15:
        time.sleep(0.2)
    lab.is_('the secret is changed, and the mother has the new one', key() == CHANGED)
    time.sleep(1)
    said = shell.ran('cat /run/secrets/key')
    lab.is_('the session does not', FAKE in said and CHANGED not in said, said.splitlines()[-2:-1])
    sh('sudo', 'systemctl', 'restart', 'virtax-worker')
    time.sleep(5)
    while subprocess.run(['vx', 'machine', 'exec', lab.outside, '--', 'true'], capture_output=True).returncode:
        time.sleep(1)
    said = shell.ran('cat /run/secrets/key', 30)
    lab.is_(
        "nor after virtax's worker has started anew",
        FAKE in said and CHANGED not in said and SECRET not in said,
        said.splitlines()[-2:-1],
    )
    second = Said(lab.outside, '/callers', '60', '0', '4', lab.address, '7000')
    second.until('connected ')
    time.sleep(1)
    s = lab.spread()
    lab.is_('no newcomer goes to her', s[d] == 1, s)
    lab.nothing_lost('nor is one lost', second)
    lab.nothing_lost('nor anybody else', others)
    recorded = it['recording']
    film = subprocess.run(['sudo', 'cat', recorded], capture_output=True).stdout
    mode = sh('sudo', 'stat', '-c', '%a', recorded).strip()
    lab.is_(
        'it is recorded, for root alone',
        FAKE.encode() in film and SECRET.encode() not in film and mode == '600',
        f'{len(film)} bytes, {sh("sudo", "tcpdump", "-r", recorded, "-n").count(chr(10))} packets',
    )
    why = amoeba('divide', d, check=False)
    lab.is_('she does not divide', 'is isolated' in str(why), why)
    print(sh('sudo', 'amoeba', 'family', lab.mother), end='')
    shell.type('exit\\n')
    time.sleep(3)
    why = amoeba('retire', d, '--drain', check=False)
    lab.is_('she goes when the caller has hung up', 'is retired' in str(why), why)
    lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
    sh('sudo', 'rm', recorded)
vx('secret', 'store', 'remove', store)
sys.exit(lab.end())
