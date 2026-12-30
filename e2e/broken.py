#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests what the daemon does when the server's kernel refuses what it asks for. strace, attached to the daemon, makes
its system calls fail for a while. Needs the package strace.
. ~/virtax.env; bash rig/images.sh; bash deploy/install.sh; python3 e2e/broken.py WHAT
shut [some]  a division is called off, and the daemon cannot change the programs' tables, so the gate stays shut. The
             command must not say that nobody lost a connection, and the callers must go on as soon as the tables can
             be changed again. With `some` one call in ten fails
deaf         the task that holds packets ends, because it cannot write to the log. Without it no newcomer to a port with
             groups gets an answer. Needs the swarm:
             cargo build --release --target x86_64-unknown-linux-musl -p swarm
often        the daemon dies eight times within a few seconds. systemd has to start it again each time
"""

import contextlib, sys
from lab import *

what = sys.argv[1:]


@contextlib.contextmanager
def failing(calls, error, when='', to=()):
    """Within this context these system calls of the daemon fail: all of them or those that `when` names, and with `to`
    only those to these files. strace also ends when the daemon does."""
    names = ','.join(calls)
    words = ['sudo', 'strace', '-f', '-o', '/dev/null', '-e', f'inject={names}:error={error}{when}']
    it = subprocess.Popen(
        [*words, *(w for path in to for w in ('-P', path)), '-p', daemon()], stderr=subprocess.PIPE, text=True
    )
    while 'attached' not in (line := it.stderr.readline()):
        if not line:
            sys.exit('strace did not start: is it installed?')
    try:
        yield
    finally:
        sh('sudo', 'pkill', '-INT', '-x', 'strace', check=False)
        it.wait()


def log_and_wire():
    """The daemon's log and its raw sockets, by the names that strace knows them by."""
    link = lambda fd: sh('sudo', 'readlink', f'/proc/{daemon()}/fd/{fd}').strip()
    all = [link(fd) for fd in sh('sudo', 'ls', f'/proc/{daemon()}/fd').split()]
    raw = {f'socket:[{l.split()[-1]}]' for l in sh('sudo', 'cat', '/proc/net/packet').splitlines()[1:]}
    return [link(1), *(it for it in all if it in raw)]


def said_since(since):
    return sh('sudo', 'journalctl', '-u', 'amoeba', '-o', 'cat', '--since', since)


def wait_for(sees, seconds):
    t = time.monotonic()
    while not (it := sees()) and time.monotonic() - t < seconds:
        time.sleep(0.05)
    return it, time.monotonic() - t


if what[:1] == ['shut']:
    with Lab('broken') as lab:
        lab.adopt()
        callers = lab.callers(150, 50, 45)
        time.sleep(1.5)
        since, worker = sh('date', '+%F %T').strip(), sh('systemctl', 'show', '-P', 'MainPID', 'virtax-worker').strip()
        it = at_the_gate(lab.mother)
        # virtax does not answer, so the division is called off after five seconds.
        sh('sudo', 'kill', '-STOP', worker)
        try:
            with failing(['bpf'], 'EPERM', ':when=1+10' if 'some' in what else ''):
                off, _ = wait_for(lambda: re.search('^called off.*', said_since(since), re.M), 20)
                sh('sudo', 'kill', '-CONT', worker)
                why = it.communicate()[0].strip()
                say('the daemon wrote:', off and off[0])
                time.sleep(2)
        finally:
            sh('sudo', 'kill', '-CONT', worker)
        lab.is_('it is called off', 'called off' in why, why)
        lab.is_('and does not say that nobody lost a connection', 'nobody lost' not in why)
        lab.is_('but that callers still wait', 'behind the gate' in why)
        free, took = wait_for(lambda: 'were behind a gate' in said_since(since).partition('called off')[2], 10)
        lab.is_('the daemon lifts the gate as soon as it can', free, f'after {took:.1f} s')
        lab.is_('the mother has everyone', lab.spread() == {lab.mother: 200}, lab.spread())
        time.sleep(2)
        lab.is_('nothing is left over', lab.left_over() == [], lab.left_over())
        lab.judged(amoeba('divide', lab.mother), 100)
        lab.nothing_lost('nothing is lost', callers)
        sys.exit(lab.end())
if what == ['deaf']:
    with Arena('broken', 16, by_name=True) as lab:
        say(amoeba('adopt', lab.mother, '--port', '7000', '--port', '8080', '--group-by', 'GET /room/([^ /?]+)'))
        words = lambda rooms: [
            json.loads(l)
            for l in inside(
                lab.outside,
                'node',
                '/words.mjs',
                lab.address,
                '8080',
                'through',
                '10',
                str(rooms / 10),
                str(rooms),
                '10',
            ).splitlines()
        ]
        before, players = daemon(), Swarm(lab, 80)
        players.all_there()
        # What it cannot send it writes to its log, and that fails too.
        with failing(['sendto', 'write'], 'EPIPE', to=log_and_wire()):
            say('while it cannot write:', [it['end'] for it in words(3)])
            new, took = wait_for(lambda: daemon() not in ('0', before), 5)
        lab.is_('the daemon has started anew', new, f'{before} before, {daemon()} now')
        time.sleep(2)
        after = words(30)
        lab.is_(
            'newcomers are served',
            all(it['served'] for it in after),
            f"{sum(it['served'] for it in after)} of 30, after {max(it['over'] - it['at'] for it in after)} ms at most",
        )
        more = Swarm(lab, 40)
        time.sleep(5)
        lab.is_('and so are players', more.last and more.last['players'] == 40, more.last)
        lab.is_('those who were there before noticed nothing', players.well(), players.last)
        sys.exit(lab.end())
if what == ['often']:
    with Lab('broken') as lab:
        lab.adopt()
        callers = lab.callers(150, 50, 30)
        t, back = time.monotonic(), 0
        try:
            for back in range(8):
                before = daemon()
                sh('sudo', 'kill', '-9', before)
                if not wait_for(lambda: daemon() not in ('0', before), 5)[0]:
                    break
                wait_for(lambda: not isinstance(amoeba('family', lab.mother, check=False), str), 5)
            else:
                back = 8
            took = time.monotonic() - t
        finally:
            # systemd's own limit is five starts within ten seconds. After that it leaves the daemon dead.
            if daemon() == '0':
                sh('sudo', 'systemctl', 'reset-failed', 'amoeba')
                sh('sudo', 'systemctl', 'start', 'amoeba')
                wait_for(lambda: not isinstance(amoeba('family', lab.mother, check=False), str), 5)
        lab.is_('the daemon came back after each of eight deaths', back == 8, f'{back} times in {took:.1f} s')
        lab.is_('and that took less than ten seconds, or it says nothing', took < 10, f'{took:.1f} s')
        lab.judged(amoeba('divide', lab.mother), 100)
        lab.nothing_lost('nothing is lost', callers)
        sys.exit(lab.end())
sys.exit(f'no such test: {what}')
