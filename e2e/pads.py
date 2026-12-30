#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests the division of a machine with an unmodified Etherpad, a server for texts that several people write together.
All texts (pads) are in the memory of one process behind one port, and a connection names its pad in the first request.
. ~/virtax.env; bash deploy/install.sh; python3 e2e/pads.py WHAT [PADS [PEOPLE]]                  (16 pads, 5 in each)
  people  the pad is the group. The machine divides twice while everybody types. People who share a pad stay together,
          nobody connects again, and every word that was typed is there exactly once
  torn    the same without --group-by, so the two halves of a pad's people go on without each other. This passes only if
          the check of the texts notices it
In these two the people are programs that run Etherpad's own client code: see e2e/pads.mjs. In the other two they are
pages in a headless Chrome, typed into with its mouse and keyboard: see e2e/pages.mjs.
  pages   two pads with two pages each. The machine divides, and three more pages of each pad are opened afterwards. A
          browser uses a connection for several requests, and only the first one counts for us. So a proxy (Caddy) is in
          front of Etherpad, in the same machine, and ends each connection after one answer. It is downloaded first:
          bash e2e/pads.sh
  bare    the same without the proxy. The pages that were open stay whole, but one that is opened later may not find
          the others in its pad. This passes only if that happens, so that we notice when it no longer does"""

import sys
from lab import *

ETHERPAD, CHROME = 'docker.io/etherpad/etherpad:3.5.0', 'docker.io/chromedp/headless-shell:160.0.8195.45'
PORT, PROXY, PAGE = 9001, 9000, 'http://127.0.0.1:8080'
CADDY = os.path.join(os.environ.get('ETHERPAD', os.path.expanduser('~/etherpad')), 'caddy')
# A connection that is about to become a WebSocket is left alone.
ONCE = """{
	auto_https off
	admin off
}
http://:9000 {
	@asks not header Connection *pgrade*
	header @asks Connection close
	reverse_proxy 127.0.0.1:9001
}
"""
# A page is /p/PAD, and a page's socket names the pad in its query, for proxies that share pads out (pad.ts).
PAD = r'(?:GET|POST) /(?:p/|socket\.io/\?(?:[^ ]*&)?padId=)([^ /?&]+)'
what, PADS, PEOPLE = sys.argv[1], *(int(it) for it in (sys.argv[2:] + ['16', '5'][len(sys.argv) - 2 :]))
if what not in ('people', 'torn', 'pages', 'bare'):
    sys.exit(f'no such test: {what}')


class Pads(Lab):
    def __init__(self, name):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0
        self.clean()
        self.network = self.made('network', 'create')
        net = ['--net', f'eth0={self.network}']
        first = self.made('disk', 'from-image', ETHERPAD)
        vx('disk', 'wait', first)
        second = self.made('disk', 'copy', first)
        vx('disk', 'wait', second)
        size = ['--cpus', '2', '--memory', '2GiB']
        # It runs the image's own command as the image's own user.
        self.mother = self.made('machine', 'create', first, '--name', 'etherpad', *size, *net, '--service', 'amoeba')
        self.outside = self.made(
            'machine', 'create', second, '--name', 'people', *size, *net, '--command', 'sleep', '--', '86400'
        )
        for m in (self.mother, self.outside):
            vx('machine', 'wait', m, 'running')
        self.put(self.outside, 'e2e/pads.mjs', 'e2e/pages.mjs')
        self.address = address(self.mother)
        self.listens(PORT)
        say(f'{ETHERPAD} in {self.mother}, at {self.address}')

    def put(self, m, *files):
        """Etherpad's user, who also runs our commands, may write to /tmp and not to /."""
        for f in files:
            vx('machine', 'fs', 'write', m, f'/tmp/{os.path.basename(f)}', '--input', f, '--mode', '755')

    def listens(self, port):
        t = time.monotonic()
        while f':{port:04X} ' not in inside(self.mother, 'cat', '/proc/net/tcp', '/proc/net/tcp6', check=False):
            if time.monotonic() - t > 120:
                sys.exit(f'nobody listens at {port}: {vx("machine", "logs", self.mother, check=False)[-600:]}')
            time.sleep(0.5)

    def proxy(self):
        self.put(self.mother, CADDY)
        inside(self.mother, 'sh', '-c', 'printf %s "$0" > /tmp/Caddyfile', ONCE)
        inside(
            self.mother, 'sh', '-c', 'setsid /tmp/caddy run --config /tmp/Caddyfile > /tmp/caddy.log 2>&1 < /dev/null &'
        )
        self.listens(PROXY)

    def browse(self, port, *pads):
        """Starts a machine with a browser, and the program that tells it what to do."""
        disk = self.made('disk', 'from-image', CHROME)
        vx('disk', 'wait', disk)
        size = ['--cpus', '2', '--memory', '2GiB']
        it = self.made('machine', 'create', disk, '--name', 'browser', *size, '--net', f'eth0={self.network}')
        vx('machine', 'wait', it, 'running')
        run = f'setsid node /tmp/pages.mjs {address(it)}:9222 {self.address}:{port} {" ".join(pads)}'
        # The browser needs a moment until it answers.
        inside(self.outside, 'sh', '-c', f'(until {run}; do sleep 1; done) > /tmp/said 2>&1 < /dev/null &')
        t = time.monotonic()
        while 'ready' not in inside(self.outside, 'cat', '/tmp/said', check=False):
            if time.monotonic() - t > 60:
                sys.exit(f'no browser: {inside(self.outside, "tail", "-n", "5", "/tmp/said")}')
            time.sleep(0.5)

    def enter(self):
        """Starts the people, and waits until all are in."""
        run = f'setsid node --require tsx/cjs /tmp/pads.mjs {self.address}:{PORT} {PADS} {PEOPLE}'
        inside(self.outside, 'sh', '-c', f'cd /opt/etherpad-lite/src; {run} > /tmp/said 2>&1 < /dev/null &')
        t = time.monotonic()
        while not (last := self.said()) or last['there'] < PADS * PEOPLE:
            if last and last['gone'] or time.monotonic() - t > 120:
                sys.exit(f'they do not get in: {last or inside(self.outside, "tail", "-n", "5", "/tmp/said")}')
            time.sleep(0.5)

    def said(self, since=None):
        lines = inside(self.outside, 'cat', '/tmp/said', check=False).splitlines()
        rows = [json.loads(line) for line in lines if line.startswith('{')]
        return [it for it in rows if it['second'] > since] if since is not None else rows and rows[-1]

    def ask(self, what):
        it = json.loads(inside(self.outside, 'wget', '-qO-', '-T', '120', f'{PAGE}/{what}'))
        if 'error' in it:
            sys.exit(f'/{what}: {it["error"]}')
        return it

    def texts(self, when):
        """Compares every pad with what was typed. Returns whether all of them are right."""
        it = self.ask('check')
        wrong = {k: v['first'] for k, v in it.items() if isinstance(v, dict) and v['many']}
        say(f'{when}: {it["typed"]} words should be there, and {it["removed"]} not: {wrong or "all right"}')
        return not wrong

    def together(self, when):
        """Checks that the people of each pad are at one member. Returns the member of each pad."""
        ports, hers = self.ask('ports'), {m: self.hers(m) for m in self.members()}
        where = {pad: {m for m in hers for port in of if port in hers[m]} for pad, of in ports.items()}
        many = {m: sum(where[pad] == {m} for pad in where) for m in hers}
        self.is_(f'{when}: the people of each pad are at one member', all(len(it) == 1 for it in where.values()), many)
        return where

    def waited(self, since):
        time.sleep(4)
        say(f'the longest wait until a change was confirmed: {max(row["wait"] for row in self.said(since))} ms')

    def captured(self):
        """Takes a point of the machine as virtax does it alone, to see what of the wait is not our doing."""
        since = self.said()['second']
        point = self.made('machine', 'capture', self.mother)
        vx('point', 'wait', point)
        say('virtax alone has taken a point of it')
        self.waited(since)
        vx('point', 'remove', point)

    def divides(self, m, when):
        since = self.said()['second']
        d = amoeba('divide', m, check=False)
        if isinstance(d, str):
            sys.exit(f'{when}: no division: {d}')
        self.went(d)
        self.waited(since)
        return d

    def went(self, d):
        seen = {k: d[k] for k in ('moved', 'stayed', 'rounds', 'strays_left', 'remarks')}
        self.is_('it has divided, and no stray is left', d['strays_left'] == 0 and not d['remarks'], seen)
        say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}')

    def unharmed(self, when, people):
        last = self.said()
        self.is_(
            f'{when}: nobody was cut off, and nobody was told anything out of order',
            last['there'] == people and not last['gone'] and not last['bad'],
            {k: last[k] for k in ('there', 'gone', 'why', 'bad', 'what')},
        )


def typed(lab, when):
    """In every page a word is typed. Returns the pages that lack a word of their pad, and what shows that
    pages of a pad are apart: words that only some of them have, and pages in which no text ever appeared."""
    it = lab.ask('type')
    say(f'{when}: {it["words"]} words were typed in {it["pages"]} pages. Missing: {it["missing"] or "none"}')
    if it['shut']:
        say(f'{when}: no text ever appeared in {it["shut"]}')
    return it['missing'], it['apart'] + it['shut']


def pages(lab, whole):
    port = PROXY if whole else PORT
    if whole:
        lab.proxy()
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--port', str(port), '--group-by', PAD, '--stateful'))
    lab.browse(port, 'red', 'blue')
    say(lab.ask('open/2'))
    lab.is_('one machine: who shares a pad sees every word', not typed(lab, 'one machine')[0])
    before = lab.ask('state')
    d = amoeba('divide', lab.mother, check=False)
    if isinstance(d, str):
        sys.exit(f'no division: {d}')
    lab.went(d)
    for m in lab.members():
        say(m, 'has', len(lab.hers(m)), 'connections')
    lab.is_('two machines: who shares a pad sees every word', not typed(lab, 'two machines')[0])
    after = lab.ask('state')
    lab.is_('no page lost its connection or opened another', after == before, after)
    came = lab.ask('open/3')
    say(came)
    missing, apart = typed(lab, 'three more pages of each pad')
    if whole:
        lab.is_('all of them got in', all(it == 'websocket' for it in came.values()), came)
        lab.is_('and see every word of their pad, as the others see theirs', not missing)
    else:
        lab.is_('without the proxy, some of them do not find the others', apart, apart)
    now = lab.ask('state')
    lab.is_('the first four kept their connections', all(now[it] == before[it] for it in before), now)


with Pads('pads-' + what) as lab:
    if what in ('pages', 'bare'):
        pages(lab, what == 'pages')
        sys.exit(lab.end())
    by = ['--group-by', PAD] if what == 'people' else []
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--port', str(PORT), *by, '--stateful'))
    lab.enter()
    time.sleep(5)
    say(f'{PADS} pads, {PEOPLE} people in each. Longest wait for a confirmation: {lab.said()["wait"]} ms')
    lab.is_('one machine: every word is there exactly once', lab.texts('one machine'))
    if what == 'torn':
        lab.divides(lab.mother, 'two machines')
        lab.is_('the check notices that people who share a pad were separated', not lab.texts('two machines'))
        sys.exit(lab.end())
    lab.captured()
    everybody = PADS * PEOPLE
    d = lab.divides(lab.mother, 'two machines')
    lab.is_('half of the people went', d['moved'] == d['stayed'] == everybody // 2, [d['moved'], d['stayed']])
    lab.unharmed('two machines', everybody)
    before = lab.together('two machines')
    lab.is_('two machines: every word is there exactly once', lab.texts('two machines'))
    everybody = lab.ask('join')['people']
    time.sleep(3)
    lab.unharmed('one more person in each pad', everybody)
    lab.is_('each came to the member that has the pad', lab.together('one more person in each pad') == before)
    lab.is_('one more person in each pad: every word is there exactly once', lab.texts('one more person in each pad'))
    lab.divides(d['daughter'], 'three machines')
    lab.unharmed('three machines', everybody)
    lab.together('three machines')
    lab.is_('three machines: every word is there exactly once', lab.texts('three machines'))
    left = amoeba('retire', d['daughter'], '--drain', check=False)
    lab.is_('a daughter that has pads is not retired', isinstance(left, str) and 'lose-state' in left, left)
    code = lab.end()
sys.exit(code)
