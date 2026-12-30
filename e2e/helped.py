#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests what Amoeba offers to a program that takes part in its own division.
. ~/virtax-one/env; bash deploy/install.sh; bash rig/images.sh
cargo build --release --target x86_64-unknown-linux-musl -p swarm; python3 e2e/helped.py WHAT
hooks     a command in the mother before each division and one after it: when the mother divides, when the first command
          fails or takes too long, when the division is called off, and when the daemon dies
captured  a command in the mother right after the capture: in ten divisions it never runs in a daughter, and no daughter
          sees its effect; also when the division is called off after it, when it fails or takes too long, or the daemon
          dies
slow      the daemon still manages the family while a daughter takes long to settle; the first machine is retired right
          after its last daughter, and is told that this daughter is gone
silent    the daemon dies during a division, and a member's guest service does not answer the next daemon: the new
          daughter settles all the same. Needs the guest service of e2e/unreachable.py
pinned    a group stays with the first machine however large it is, whether it is named by its port or by its name
moved     each half gets the list of callers that went to the other half before their connections end in it, and the
          arena reports nobody as gone
dial      which machine a daughter reaches when it connects to its mother's addresses
"""

import sys, time
from lab import *

what = sys.argv[1]
if f"what == '{what}'" not in open(__file__).read():
    sys.exit(f'no such test: {what}')

if what == 'hooks':
    LOG = '/tmp/hooks'
    hook = lambda script, seconds: {'command': ['/bin/sh', '-c', script], 'seconds': seconds}
    config = {
        'before_division': hook(
            (
                f'echo before $AMOEBA_FAMILY $AMOEBA_GENERATION >> {LOG}; [ ! -e /tmp/refuse ] || exit 3; [ ! -e '
                f'/tmp/stuck ] || sleep 77; [ ! -e /tmp/slowly ] || {{ sleep 1.5; echo slept >> {LOG}; }}'
            ),
            2,
        ),
        'after_division': hook(
            f'echo after $AMOEBA_OUTCOME $AMOEBA_GENERATION $AMOEBA_DAUGHTER $AMOEBA_DAUGHTER_ADDRESS >> {LOG}', 5
        ),
    }
    with Lab('hooks', given=['--config', f'amoeba={json.dumps(config)}']) as lab:
        lab.adopt()
        callers = lab.callers(60, 20, 75)
        said = lambda m=lab.mother: inside(m, 'cat', LOG, check=False).splitlines()
        first = f'before {lab.address}'

        def clear():
            inside(lab.mother, 'rm', '-f', LOG, '/tmp/refuse', '/tmp/stuck', '/tmp/slowly')

        d = amoeba('divide', lab.mother)
        daughter = lab.judged(d, 40)
        lab.is_(
            'both ran in the mother, in this order',
            said() == [f'{first} 1', f'after divided 1 {daughter} {address(daughter)}'],
            said(),
        )
        lab.is_(
            'the daughter was copied between them, and runs neither', said(daughter) == [f'{first} 1'], said(daughter)
        )
        lab.is_('it is one of the steps', 'prepared' in [k for k, _ in d['steps']])
        clear()
        shut = lab.family()['counts']['gated_in']
        inside(lab.mother, 'touch', '/tmp/refuse')
        why = str(amoeba('divide', lab.mother, check=False))
        lab.is_(
            'when the first command fails there is no division',
            'before a division failed' in why and 'exit status: 3' in why and len(lab.members()) == 2,
            why,
        )
        lab.is_('and the second one ran', said() == [f'{first} 1', 'after called-off 1'], said())
        clear()
        inside(lab.mother, 'touch', '/tmp/stuck')
        t = time.monotonic()
        why = str(amoeba('divide', lab.mother, check=False))
        lab.is_('nor when it takes longer than it may', 'still ran after 2 s' in why and time.monotonic() - t < 12, why)
        lab.is_(
            'it is killed with what it started, and the second one ran',
            'sleep 77' not in inside(lab.mother, 'ps') and said() == [f'{first} 1', 'after called-off 1'],
            said(),
        )
        clear()
        lab.is_('in both cases the gate was never shut', lab.family()['counts']['gated_in'] == shut)
        lab.is_('and no point of hers is left over', not lab.left_over(), lab.left_over())
        made = lambda: [
            m['id']
            for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']
            if m['id'] != daughter
        ]
        it = at_the_gate(lab.mother)
        lab.gone(until_made(it, made)[0])
        why = it.communicate()[0].strip()
        time.sleep(1)
        lab.is_(
            'when it is called off at the gate, the second one says so',
            'called off' in why and said() == [f'{first} 1', 'after called-off 1'],
            said(),
        )
        clear()

        def second(says, t=None):
            t = t or time.monotonic()
            while len(said()) < len(says) and time.monotonic() - t < 50:
                time.sleep(0.5)
            return said() == says, [said(), f'{time.monotonic() - t:.0f} s later']

        it = at_the_gate(lab.mother)
        killed(lab)
        it.communicate()
        lab.is_(
            'when the daemon dies in between, the next one says how it ended',
            *second([f'{first} 1', 'after called-off 1']),
        )
        clear()
        inside(lab.mother, 'touch', '/tmp/slowly')
        it = order(lab.mother)
        while said() != [f'{first} 1']:
            time.sleep(0.05)
        killed(lab)
        it.communicate()
        lab.is_(
            'when it dies while the first command runs, the second one waits for its end',
            *second([f'{first} 1', 'slept', 'after called-off 1']),
        )
        clear()
        it = at_the_gate(lab.mother)
        sh('sudo', 'systemctl', 'stop', 'amoeba')
        it.communicate()
        lab.is_('when none comes, it runs all the same', *second([f'{first} 1', 'after unknown 1']))
        sh('sudo', 'systemctl', 'start', 'amoeba')
        lab.is_(
            'and once more when one comes after all', *second([f'{first} 1', 'after unknown 1', 'after called-off 1'])
        )
        lab.nothing_lost('no caller noticed any of it', callers)

if what == 'captured':
    # This stands for a program that pauses while /run/wait exists. A daughter that did not find the file at its birth
    # would resume on its own.
    LOG = '/tmp/hooks'
    hook = lambda script, seconds: {'command': ['/bin/sh', '-c', script], 'seconds': seconds}
    config = {
        'before_division': hook(f'touch /run/wait; echo before >> {LOG}', 2),
        'after_capture': hook(
            f'rm /run/wait; echo captured >> {LOG}; [ ! -e /tmp/refuse ] || exit 3; [ ! -e /tmp/stuck ] || sleep 77', 1
        ),
        'after_division': hook(f'rm -f /run/wait; echo after $AMOEBA_OUTCOME >> {LOG}', 5),
        'on_born': ['/bin/sh', '-c', f'[ -e /run/wait ] && echo waits >> {LOG} || echo goes on >> {LOG}'],
    }
    with Lab('captured', given=['--config', f'amoeba={json.dumps(config)}']) as lab:
        lab.adopt()
        callers = lab.callers(200, 40, 100)
        said = lambda m=lab.mother: inside(m, 'cat', LOG, check=False).splitlines()
        clear = lambda: inside(lab.mother, 'rm', '-f', LOG, '/tmp/refuse', '/tmp/stuck')
        of_mother, of_daughters = [], []
        for _ in range(10):
            d = amoeba('divide', lab.mother)
            of_mother.append(said())
            of_daughters.append(said(d['daughter']))
            lab.bad += d['strays_left'] > 0 or bool(d['remarks'])
            clear()
        lab.is_(
            'ten divisions: before, captured, after, each once, in the mother',
            of_mother == [['before', 'captured', 'after divided']] * 10,
            of_mother,
        )
        lab.is_(
            'no daughter ran it, and each still found what it takes away',
            of_daughters == [['before', 'waits']] * 10,
            of_daughters,
        )
        made = lambda known: [
            m['id']
            for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']
            if m['id'] not in known
        ]
        # `after_capture` is requested while the daughter is being started. If the daughter is removed before the
        # command could begin, the command is left out, and `after_division` does its work.
        tries = []
        while len(tries) < 8 and not any('captured' in it for it in tries):
            known = lab.members()
            it = at_the_gate(lab.mother)
            lab.gone(until_made(it, lambda: made(known))[0])
            why = it.communicate()[0].strip()
            time.sleep(1)
            tries.append(said() if 'called off' in why else [why[-200:], *said()])
            clear()
        lab.is_(
            'called off after the capture: she has gone on, and hears that there is no daughter',
            tries[-1] == ['before', 'captured', 'after called-off']
            and all(it == ['before', 'after called-off'] for it in tries[:-1]),
            tries,
        )
        it = at_the_gate(lab.mother)
        killed(lab)
        it.communicate()
        t = time.monotonic()
        while not any(l.startswith('after') for l in said()) and time.monotonic() - t < 50:
            time.sleep(0.5)
        lab.is_(
            'the daemon dies at the gate: nothing out of order, and she goes on',
            said()[0] == 'before'
            and said()[-1].startswith('after ')
            and said()[1:-1] in ([], ['captured'])
            and 'wait' not in inside(lab.mother, 'ls', '/run'),
            said(),
        )
        clear()
        for file, says in (('/tmp/refuse', 'exit status: 3'), ('/tmp/stuck', 'still ran after 1 s')):
            inside(lab.mother, 'touch', file)
            d = amoeba('divide', lab.mother)
            lab.is_(
                f'it fails ({says}): there is a daughter all the same, and a remark',
                any('after the capture' in r and says in r for r in d['remarks'])
                and said() == ['before', 'captured', 'after divided'],
                [d['remarks'], said()],
            )
            clear()
        lab.nothing_lost('no caller noticed any of it', callers)

if what == 'slow':
    LOG = '/tmp/hooks'
    hook = lambda script, seconds: {'command': ['/bin/sh', '-c', script], 'seconds': seconds}
    config = {
        'on_settled': hook(f'sleep 7; echo settled >> {LOG}', 9),
        'on_gone': hook(f'echo gone $AMOEBA_DAUGHTER >> {LOG}', 5),
    }
    with Lab('slow', given=['--config', f'amoeba={json.dumps(config)}']) as lab:
        lab.adopt()
        callers = lab.callers(40, 0, 25)
        said = lambda: inside(lab.mother, 'cat', LOG, check=False).splitlines()
        it = order(lab.mother)
        while len(lab.members()) < 2:
            time.sleep(0.05)
        d = lab.members()[1]
        time.sleep(3)
        had = len(lab.hers(d))
        more = lab.callers(20, 0, 10)
        has = len(lab.hers(d))
        lab.is_(
            'newcomers come to a daughter who has not settled yet',
            it.poll() is None and has - had >= 10,
            f'{had} callers, then {has}',
        )
        it.communicate()
        lab.nothing_lost('nobody was lost', callers)
        lab.nothing_lost('nor of those who came later', more)
        amoeba('divide', lab.mother)
        ds = lab.members()[1:]
        for d in ds:
            say(sh('sudo', 'amoeba', 'retire', d, '--drain').strip())
        say(sh('sudo', 'amoeba', 'retire', lab.mother).strip())
        lab.is_(
            'the first machine heard of both who are gone, though she was let go of at once',
            sorted(said()) == sorted(f'gone {d}' for d in ds),
            said(),
        )
        sys.exit(lab.end())

if what == 'silent':
    with Lab(
        'silent',
        given=[
            '--config',
            f'amoeba={json.dumps({"on_settled": {"command": ["/bin/sh", "-c", "echo settled >> /tmp/hooks"]}})}',
        ],
    ) as lab:
        lab.adopt()
        callers = lab.callers(40, 20, 75)
        d = amoeba('divide', lab.mother)['daughter']
        silence(d, True)
        it = at_the_gate(lab.mother, 'open')
        killed(lab)
        it.communicate()
        last = lab.members()[-1]
        t = time.monotonic()
        settled = lambda: 'settled' in inside(last, 'cat', '/tmp/hooks', check=False)
        while not settled() and time.monotonic() - t < 40:
            time.sleep(0.5)
        lab.is_(
            'the new daughter settles, though a member does not answer',
            settled() and last != d,
            f'{time.monotonic() - t:.0f} s later',
        )
        silence(d, False)
        lab.nothing_lost('nobody was lost', callers)

if what == 'pinned':
    ROOMS = 4
    with Arena('pinned', ROOMS) as lab:
        say(
            amoeba(
                'adopt', lab.mother, '--pin', '7000', *(w for r in range(1, ROOMS) for w in ('--group', str(7000 + r)))
            )
        )
        large = Swarm(lab, 120, '--rooms', '1')
        large.all_there()
        small = Swarm(lab, 40)
        small.all_there()
        for nth in (1, 2, 3):
            d = amoeba('divide', lab.mother, check=False)
            if isinstance(d, str):
                break
            lab.is_(
                f'division {nth}: the pinned room stays, and is by far the largest',
                lab.where()[0] == {lab.mother} and d['strays_left'] == 0,
                {k: d[k] for k in ('moved', 'stayed')},
            )
        d = str(amoeba('divide', lab.mother, check=False))
        lab.is_('when she has no other group left she does not divide', 'pinned' in d or 'never split' in d, d)
        print(sh('sudo', 'amoeba', 'family', lab.mother), end='')
        time.sleep(2.5)
        lab.is_(
            'nobody was lost', large.well() and small.last['lost'] == small.last['wrong'] == 0, [large.last, small.last]
        )
    with Arena('pinned-name', ROOMS, by_name=True) as lab:
        say(amoeba('adopt', lab.mother, '--port', '7000', '--group-by', 'GET /room/([^ /?]+)', '--pin-name', '0'))
        first = Swarm(lab, 80, '--first', '1')
        first.all_there()
        for _ in range(2):
            d = amoeba('divide', lab.mother)
            lab.is_(
                'a division',
                d['strays_left'] == 0 and not d['remarks'],
                {k: d[k] for k in ('moved', 'stayed', 'remarks')},
            )
        large = Swarm(lab, 120, '--rooms', '1')
        large.all_there()
        at = lab.where()
        lab.is_(
            'a pinned name goes to the first machine though it comes last and others have fewer callers',
            at[0] == {lab.mother},
            {r: len(m) for r, m in at.items()},
        )
        d = amoeba('divide', lab.mother, check=False)
        at = lab.where()
        lab.is_(
            'and stays there',
            at[0] == {lab.mother},
            d if isinstance(d, str) else {k: d[k] for k in ('moved', 'stayed')},
        )
        time.sleep(2.5)
        lab.is_('nobody was lost', large.well() and first.well(), [large.last, first.last])

if what == 'moved':
    with Arena('moved') as lab:
        say(amoeba('adopt', lab.mother, '--port', '7000'))
        swarm = Swarm(lab, 200)
        swarm.all_there()
        time.sleep(1)
        d = amoeba('divide', lab.mother)
        daughter = d['daughter']
        time.sleep(3)
        lab.is_(
            'one room is divided, and nobody is lost',
            d['moved'] == d['stayed'] == 100 and d['strays_left'] == 0 and not d['remarks'] and swarm.well(),
            {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks', 'gate_shut_ms')},
        )
        lab.is_('nobody is announced as gone', swarm.last['gone'] == 0, swarm.last)
        word = {
            m: json.loads(inside(m, 'cat', '/run/amoeba/moved', check=False) or '{}') for m in (lab.mother, daughter)
        }
        callers = {m: {f'{address(lab.outside)}:{port}' for port in lab.hers(m)} for m in word}
        lab.is_(
            'the mother knows which half she is, and who went',
            word[lab.mother].get('half') == 'mother' and set(word[lab.mother].get('callers', [])) == callers[daughter],
            {**word[lab.mother], 'callers': len(word[lab.mother].get('callers', []))},
        )
        lab.is_(
            'so does the daughter, of those who stayed',
            word[daughter].get('half') == 'daughter' and set(word[daughter].get('callers', [])) == callers[lab.mother],
            {**word[daughter], 'callers': len(word[daughter].get('callers', []))},
        )
        more = Swarm(lab, 30)
        more.all_there()
        before = swarm.last['gone']
        more.leave()
        time.sleep(2.5)
        lab.is_('who really leaves is announced', 10 <= swarm.last['gone'] - before <= 30, swarm.last)
        d = amoeba('divide', daughter)
        was = swarm.last['gone']
        time.sleep(3)
        lab.is_('nor is anybody when the daughter divides', swarm.last['gone'] == was and swarm.well(), swarm.last)
        it = at_the_gate(lab.mother)
        time.sleep(1.5)
        killed(lab)
        it.communicate()
        time.sleep(6)
        lab.is_('nor when the daemon dies during a division', swarm.last['gone'] == was and swarm.well(), swarm.last)

if what == 'dial':
    # Each machine answers at port 9000 with the content of its own file /tmp/who. This server is copied with the
    # machine, like any other program.
    settled = json.dumps(
        {
            'on_settled': {
                'command': [
                    '/bin/sh',
                    '-c',
                    (
                        'echo $AMOEBA_MOTHER $AMOEBA_FIRST > /tmp/settled; [ -z "$AMOEBA_MOTHER" ] || nc -w 3 '
                        '$AMOEBA_MOTHER 9000 < /dev/null > /tmp/heard'
                    ),
                ],
                'seconds': 8,
            }
        }
    )
    for second in (False, True):
        with Lab('dial', given=['--config', f'amoeba={settled}'], two_nets=second) as lab:
            named = lambda m, name: inside(m, 'sh', '-c', f'echo {name} > /tmp/who')
            named(lab.mother, 'first')
            inside(
                lab.mother,
                'sh',
                '-c',
                'setsid sh -c "while true; do nc -l -p 9000 -e cat /tmp/who; done" > /dev/null 2>&1 < /dev/null &',
            )
            lab.adopt()
            callers = lab.callers(60, 20, 30)
            own = next(
                (
                    d['address']
                    for d in machine(lab.mother)['shape']['devices']
                    if d['kind'] == 'net' and d['name'] == 'eth1'
                ),
                '',
            )
            calls = lambda who, where: inside(who, 'sh', '-c', f'nc -w 3 {where} 9000 < /dev/null', check=False).strip()
            one = lab.judged(amoeba('divide', lab.mother), 40)
            named(one, 'daughter')
            two = lab.judged(amoeba('divide', one), 20)
            named(two, 'granddaughter')
            lab.is_(
                'a daughter who calls the family address reaches herself',
                calls(one, lab.address) == 'daughter',
                calls(one, lab.address),
            )
            lab.is_(
                'at her mother\'s own address she reaches her mother',
                calls(two, address(one)) == 'daughter',
                calls(two, address(one)),
            )
            if second:
                lab.is_(
                    'and the first machine at that of her second net',
                    [calls(m, own) for m in (one, two)] == ['first'] * 2,
                    [calls(m, own) for m in (one, two)],
                )
            for who, mother, says in ((one, own, 'first' if second else ''), (two, address(one), 'daughter')):
                got = inside(who, 'cat', '/tmp/settled', check=False).split()
                heard = inside(who, 'cat', '/tmp/heard', check=False).strip()
                word = json.loads(inside(who, 'cat', '/run/amoeba/born'))
                lab.is_(
                    'she is told where, and can call at once',
                    got == [x for x in (mother, own) if x]
                    and (word['mother'], word['first']) == (mother, own)
                    and (heard == says or not mother),
                    [got, word, heard],
                )
            lab.nothing_lost('no caller noticed', callers)
sys.exit(lab.end())
