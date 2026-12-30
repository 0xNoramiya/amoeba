#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Four Minecraft servers in one machine, each with a world of its own, unmodified. The machine divides while people play.
The players are programs, so the servers do not ask Mojang who they are (offline mode): nobody else can reach them.
  I_ACCEPT_THE_MINECRAFT_EULA=yes bash e2e/minecraft.sh      once
  . ~/virtax-one/env; bash deploy/install.sh; python3 e2e/minecraft.py WHAT [PLAYERS [ANIMALS]]     (6 in each world, 0)
                    ANIMALS is by how many cows at a time each world gets more work, until one machine is too slow for the four
  ports    each world has a port of its own, and is a group by that
  door     all are behind port 25565, and the group is the address a player has dialed. mc-router passes them on in the machine
  point    nothing divides, and Amoeba has no part in it: virtax writes a point of the machine, once
  join     MINECRAFT_NAME=... : a server in online mode for one person with their own client, and nobody else gets in. It
           says when they can come, by port 30000 of this server. Beside it a world of programs, which stays where it is:
           so it is the person's world that goes to the daughter, two minutes after they came
"""

import statistics, sys
from lab import *

JAVA, FROM = (
    'public.ecr.aws/docker/library/eclipse-temurin:25-jre',
    os.environ.get('MINECRAFT', os.path.expanduser('~/minecraft')),
)
WORLDS, DOOR = {'one': 25601, 'two': 25602, 'three': 25603, 'four': 25604}, 25565
# A player's first packet: its length, its kind, a version, how long the address is, and the address. The group is its
# first name.
GROUP = r'(?s).\x00[\x80-\xff]*[\x00-\x7f].([A-Za-z0-9-]+)\.'
what, PLAYERS, ANIMALS = sys.argv[1], *(int(it) for it in (sys.argv[2:] + ['6', '0'][len(sys.argv) - 2 :]))
if what not in ('ports', 'door', 'point', 'join'):
    sys.exit(f'no such test: {what}')
PERSON = os.environ.get('MINECRAFT_NAME', '')
# What each server may have as its heap, in MiB. An eighth is for what is new, which Java goes through again and again.
HEAP = int(os.environ.get('HEAP', '768'))
# How many MB a second the server's disk writes at most, from the order to divide on. 0 for as many as it can.
SLOW = int(os.environ.get('SLOW', '0'))
# With this it becomes slow only when the daemon has looked at the disk and found it fast.
SUDDEN = 'SUDDEN' in os.environ
if what == 'join':
    if not re.fullmatch(r'\w{3,16}', PERSON):
        sys.exit('MINECRAFT_NAME has to be the name of the one who may come in')
    WORLDS = {'yours': 25601, 'theirs': 25602}
PROPERTIES = '''online-mode=false
enforce-secure-profile=false
level-type=minecraft\\:flat
gamemode=creative
difficulty=peaceful
view-distance=4
simulation-distance=4
spawn-protection=0
max-players=50
'''
# Mojang says who somebody is, and only one name is let in.
ONLINE = (
    PROPERTIES.replace('online-mode=false', 'online-mode=true').replace('enforce-secure-profile=false\n', '')
    + 'white-list=true\nenforce-whitelist=true\n'
)


class Minecraft(Lab):
    def __init__(self, name):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0
        self.clean()
        version = open(f'{FROM}/version').read().strip()
        self.network = self.made('network', 'create')
        net = ['--net', f'eth0={self.network}']
        disks = [self.made('disk', 'from-image', image) for image in (JAVA, NODE)]
        for disk in disks:
            vx('disk', 'wait', disk)
        servers = ' '.join(
            (
                f'(cd /w/{it}; mkfifo in; sleep 86400 > in & exec java -Xms{HEAP}M -Xmx{HEAP}M -Xmn{HEAP // 8}M -jar '
                f'/server.jar --nogui < in > out 2>&1) &'
            )
            for it in WORLDS
        )
        door = (
            (
                f'/mc-router --port {DOOR} --mapping '
                f'{",".join(f"{it}.example=127.0.0.1:{port}" for it, port in WORLDS.items())} > /door 2>&1 &'
            )
            if what == 'door'
            else ''
        )
        self.mother = self.made(
            'machine',
            'create',
            disks[0],
            '--name',
            'minecraft',
            '--cpus',
            '2',
            '--memory',
            '6GiB',
            *net,
            '--service',
            'amoeba',
            '--',
            'sh',
            '-c',
            f'while [ ! -e /go ]; do sleep 0.1; done; {servers} {door} wait',
        )
        self.outside = self.made(
            'machine',
            'create',
            disks[1],
            '--name',
            'players',
            '--cpus',
            '4',
            '--memory',
            '4GiB',
            *net,
            '--',
            'sleep',
            '86400',
        )
        for m in (self.mother, self.outside):
            vx('machine', 'wait', m, 'running')
        write(self.mother, f'{FROM}/server.jar', *([f'{FROM}/mc-router'] if door else []))
        write(self.outside, f'{FROM}/bots.tgz', 'e2e/bots.mjs')
        inside(self.outside, 'tar', 'xzf', '/bots.tgz', '-C', '/')
        # Whoever fetched the server has accepted its licence.
        for it, port in WORLDS.items():
            inside(
                self.mother,
                'sh',
                '-c',
                (
                    f'mkdir -p /w/{it}; cd /w/{it}; echo eula=true > eula.txt; printf "%s" "$0" > server.properties; '
                    f'echo server-port={port} >> server.properties'
                ),
                ONLINE if it == 'yours' else PROPERTIES,
            )
        self.address = address(self.mother)
        inside(self.mother, 'touch', '/go')
        for it in WORLDS:
            self.log(self.mother, it, 'Done (', 180)
        say(f'{len(WORLDS)} Minecraft {version} in {self.mother}, at {self.address}')
        where = [f'{it}:{DOOR if door else port}' for it, port in WORLDS.items() if it != 'yours']
        inside(
            self.outside,
            'sh',
            '-c',
            (
                f'BOTS=/bots/ setsid node /bots.mjs {self.address} {version} {PLAYERS} {" ".join(where)} > /said 2>&1 '
                f'< /dev/null &'
            ),
        )
        while not (last := self.said()) or any(it['there'] < PLAYERS for it in last['worlds'].values()):
            if last and any(it['ended'] for it in last['worlds'].values()) or time.monotonic() - T0 > 600:
                sys.exit(f'they do not come in: {last or inside(self.outside, "tail", "-n", "5", "/said")}')
            time.sleep(1)

    def log(self, m, world, line, wait=0):
        """What a server says of itself, as soon as this is in it."""
        t = time.monotonic()
        while line not in (text := inside(m, 'cat', f'/w/{world}/out', check=False)):
            if time.monotonic() - t > wait:
                return None
            time.sleep(0.5)
        return text

    def left(self, m, world):
        """How often each of its players has left, as a server's log has it."""
        text = self.log(m, world, 'Done (') or ''
        return [text.count(f'{world}_{nth} left the game') for nth in range(PLAYERS)]

    def order(self, m, world, *lines):
        inside(m, 'sh', '-c', f'cat > /w/{world}/in <<"."\n' + '\n'.join(lines) + '\n.')

    def said(self, since=None):
        rows = [
            json.loads(line)
            for line in inside(self.outside, 'cat', '/said', check=False).splitlines()
            if line.startswith('{')
        ]
        return [it for it in rows if it['second'] > since] if since is not None else rows and rows[-1]

    def play(self, what, seconds=12):
        time.sleep(seconds)
        s = self.said()['worlds']
        self.is_(
            f'{what}: everybody plays on, and hears their own world and no other',
            all(it['there'] == PLAYERS and not it['ended'] and not it['wrong'] for it in s.values()),
            {k: [v['there'], *v['ended'][:2], *v['wrong'][:2]] for k, v in s.items()},
        )
        say(f"ticks a second: {', '.join(f'{k} {v['rate']}' for k, v in s.items())}")
        return statistics.mean(it['rate'] for it in s.values())

    def build(self, what):
        built = json.loads(inside(self.outside, 'wget', '-qO-', 'http://127.0.0.1:8080/build'))
        self.is_(
            f'{what}: a new block is there for everybody in its world',
            all(it.get('seen') == PLAYERS for it in built.values()),
            built,
        )
        return built

    def clock(self, m):
        """Our time and that in a machine, at the same moment. She may take long to answer: the quickest of a few says most."""
        looks = []
        for _ in range(5):
            t = time.monotonic()
            it = inside(m, 'cat', '/proc/uptime')
            looks.append((time.monotonic() - t, t, float(it.split()[0])))
        took, t, it = min(looks)
        return t + took / 2, it

    def caught_up(self, least):
        """A server that was held up makes the ticks it owes as fast as it can, unless it gives up on them, which it says. That is no speed, so this waits until it is over. For how long, and how many a second at most."""
        t, last, fast = time.monotonic(), 0, {}
        while (now := time.monotonic() - t) < least or now - last < 12 and now < 120:
            for it, world in self.said()['worlds'].items():
                if world['rate'] > 20.5:
                    last = now
                    fast[it] = max(fast.get(it, 0), world['rate'])
            time.sleep(1)
        return last, fast

    def owed(self, daughter):
        ours = [self.mother, daughter]
        began = {m: self.clock(m) for m in ours}
        last, fast = self.caught_up(25)
        say(f'more than 20 ticks a second for {last + 3:.0f} s after the division, at most: {fast}')
        ended = {m: self.clock(m) for m in ours}
        ran = {m: (ended[m][1] - began[m][1]) / (ended[m][0] - began[m][0]) for m in ours}
        self.is_(
            'a second in either machine is a second',
            all(abs(it - 1) < 0.02 for it in ran.values()),
            {m: round(it, 3) for m, it in ran.items()},
        )
        for m in ours:
            say(
                f'given up on in {m}: {
                    (
                        {
                            it: re.findall(
                                ("Running ([0-9]+ms) or ([0-9]+) ticks behind"), self.log(m, it, "Done (") or ""
                            )
                            for it in WORLDS
                        }
                    )
                }'
            )

    def pace(self, rows, *phases):
        """Ticks a second of each world, and for how long a player heard nothing at most, in each phase: its name, when it began and when it ended.
        The server says every 20 ticks how old the world is. Between two of these it is taken to have gone on evenly."""

        def age(it, at):
            told = sorted({tuple(row['worlds'][it]['age']) for row in rows if 'age' in row['worlds'][it]})
            return next(
                (
                    b[1] - (b[0] / 1000 - at) * (b[1] - a[1]) / (b[0] - a[0]) * 1000
                    for a, b in zip(told, told[1:])
                    if at * 1000 <= b[0]
                ),
                told[-1][1],
            )

        for name, a, b in phases:
            silent = max(
                (it['silence'] for row in rows if a < row['at'] / 1000 <= b + 1 for it in row['worlds'].values()),
                default=0,
            )
            say(
                f'{name}, {b - a:.1f} s: ticks a second '
                f'{", ".join(f"{it} {(age(it, b) - age(it, a)) / (b - a):.1f}" for it in WORLDS)}. The longest '
                f'any player heard nothing: {silent} ms'
            )

    def cut_off(self, rows, began, *members):
        """Nobody may be, and the checks after this say so. Here is who it was, when, and why, by their own word and the servers'."""
        for it in WORLDS:
            if not (ended := rows[-1]['worlds'][it]['ended']):
                continue
            first = next(row['at'] for row in rows if row['worlds'][it]['ended']) / 1000 - began
            say(f'cut off in {it}, the first {first:.0f} s after the order: {ended}')
            # Minecraft ends a server whose tick takes a minute (`max-tick-time`). Then nobody's connection was lost on
            # the way.
            for m in members or self.members():
                say(
                    f'  its server in {m}: {
                        re.findall(
                            (
                                r"^(.*(?:lost connection: |single server tick "
                                r"took|forcibly shutdown).*)$"
                            ),
                            self.log(m, it, "Done (") or "",
                            re.M,
                        )
                    }'
                )

    def divided(self, rows, began, steps):
        """From the order to divide on: while she is searched, written down, behind the gate, and after it."""
        self.cut_off(rows, began)
        at, phases = began, []
        for nth, (name, _) in enumerate(steps):
            if called := {
                'searched': 'while it is searched',
                'written ahead': 'while it is written down',
                'open': 'from then until the gate is open',
            }.get(name):
                end = began + sum(ms for _, ms in steps[: nth + 1]) / 1000
                phases.append((called, at, end))
                at = end
        self.pace(rows, *phases, *self.after(at))

    def after(self, at):
        return [(f'{nth * 10} to {nth * 10 + 10} s after it', at + nth * 10, at + nth * 10 + 10) for nth in range(4)]

    def memory(self):
        """How much of the machine's memory is in use, and how much of it Java's."""
        of = {
            l.split()[0][:-1]: int(l.split()[1]) // 1024
            for l in inside(self.mother, 'cat', '/proc/meminfo').splitlines()
        }
        java = (
            sum(
                int(it)
                for it in inside(
                    self.mother,
                    'sh',
                    '-c',
                    (
                        'for p in /proc/[0-9]*; do [ "$(cat $p/comm)" != java ] || awk "/^VmRSS/{print \\$2}" '
                        '$p/status; done'
                    ),
                ).split()
            )
            // 1024
        )
        say(
            f'memory in use: {of["MemTotal"] - of["MemFree"]} MiB, of it {java} are the four Java programs\', '
            f'which may have {HEAP} each as their heap'
        )

    def load(self):
        """More and more cows, away from the players, until one machine cannot make its 20 ticks a second any more. Java is slow at first, so that does not count."""
        rate, cows = 20, 0
        while rate > 14 and cows < 6000:
            for it in WORLDS:
                self.order(
                    self.mother,
                    it,
                    *(f'summon minecraft:cow {26 + nth % 20} -60 {26 + nth // 20 % 20}' for nth in range(ANIMALS)),
                )
            cows += ANIMALS
            time.sleep(90 if cows == ANIMALS else 30)
            rate = statistics.mean(it['rate'] for it in self.said()['worlds'].values())
            say(f'{cows} cows in each world: {rate:.1f} ticks a second')
        self.is_('one machine is too slow for its four worlds', rate <= 14, f'{rate:.1f}')

    def where(self):
        """Which machines have players of a world, by the machines' own word."""
        found = {it: [] for it in WORLDS}
        ports = {port: it for it, port in WORLDS.items()}
        for m in self.members():
            there = {
                ports.get(int(words[1].rsplit(':', 1)[1], 16))
                for words in map(str.split, inside(m, 'cat', '/proc/net/tcp', '/proc/net/tcp6').splitlines())
                if words[3] == '01'
            }
            for it in there - {None}:
                found[it].append(m)
        return found


def join(lab):
    lab.order(lab.mother, 'yours', f'whitelist add {PERSON}')
    lab.is_('one person may come in, and nobody else', lab.log(lab.mother, 'yours', 'to the whitelist', 30) is not None)
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--pin', str(WORLDS['theirs']), '--group', str(WORLDS['yours'])))
    lab.public(30000, WORLDS['yours'])
    say('port 30000 of this server leads to the world')
    if not lab.log(lab.mother, 'yours', 'joined the game', 3600):
        sys.exit('nobody came')
    say('they are there, and it divides in two minutes')
    time.sleep(120)
    d = amoeba('divide', lab.mother)
    say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}')
    lab.is_(
        'their world went, and no stray is left',
        d['moved'] == 1 and d['strays_left'] == 0 and not d['remarks'],
        {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks')},
    )
    time.sleep(30)
    hers = lambda wait=0: lab.log(d['daughter'], 'yours', 'left the game', wait)
    lab.is_('half a minute later they are still in it', hers() is None)
    say('they play on. This ends when they leave')
    hers(3600)


with Minecraft('minecraft-' + what) as lab:
    if what == 'join':
        join(lab)
        sys.exit(lab.end())
    if what != 'point':
        say(
            amoeba(
                'adopt',
                lab.mother,
                '--net',
                'eth0',
                *(
                    ['--port', str(DOOR), '--group-by', GROUP]
                    if what == 'door'
                    else [word for port in WORLDS.values() for word in ('--group', str(port))]
                ),
            )
        )
    if what == 'door':
        # Who came before `adopt` has no group that anybody knows, and stays: so everybody comes once more.
        inside(lab.outside, 'wget', '-qO-', 'http://127.0.0.1:8080/again')
        time.sleep(5)
    last, fast = lab.caught_up(12)
    say(f'they have made the ticks they owed from their start after {last:.0f} s, at most: {fast}')
    if ANIMALS:
        lab.load()
    if what == 'point':
        lab.memory()
        time.sleep(30)
        since = lab.said()['second'] - 25
        with slow_disk(SLOW):
            began = time.time()
            point = lab.made('machine', 'capture', lab.mother)
            vx('point', 'wait', point, timeout=600)
            ready = time.time()
            time.sleep(43)
        rows = lab.said(since)
        lab.cut_off(rows, began, lab.mother)
        ended = {it: rows[-1]['worlds'][it]['ended'] for it in WORLDS}
        lab.pace(rows, ('before it', began - 10, began), ('while it is written down', began, ready), *lab.after(ready))
        lab.is_('nobody was cut off', not any(ended.values()), ended)
        sys.exit(lab.end())
    alone = lab.play('one machine', 15)
    before = lab.build('one machine')
    lab.memory()
    left = {it: lab.left(lab.mother, it) for it in WORLDS}
    since = lab.said()['second']
    began = time.time()
    order = at_the_gate(lab.mother, 'estimated') if SUDDEN else None
    with slow_disk(SLOW):
        d = order.communicate(timeout=300)[0].strip() if SUDDEN else amoeba('divide', lab.mother, check=False)
        if isinstance(d, str):
            # The disk was too slow for her. Then they have to go on as if nobody had asked, or, when it was found out
            # only while she was written down, get over it.
            over = time.time()
            say(f'after {over - began:.1f} s: {d}')
            lab.is_('it says why there is no division', 'MB' in d and 'slow' in d)
            if SUDDEN:
                time.sleep(42)
                lab.pace(lab.said(since), ('from the order until it is given up', began, over), *lab.after(over))
            after = lab.play('one machine, after that', 40)
            rows = lab.said(since)
            say(f'ticks a second: {alone:.1f} before, {after:.1f} after')
            lab.is_('the worlds are as fast as before', after > 0.8 * alone)
            ended = {it: rows[-1]['worlds'][it]['ended'] for it in WORLDS}
            lab.is_('nobody was cut off', not any(ended.values()), ended)
            sys.exit(lab.end())
        lab.is_(
            'two worlds go and two stay, and no stray is left',
            d['strays_left'] == 0 and not d['remarks'],
            {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks')},
        )
        say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}')
        time.sleep(3)
        rows = lab.said(since)
        say(
            f"the longest any player heard nothing, ms: "
            f"{', '.join(f'{it} {max(row['worlds'][it]['silence'] for row in rows)}' for it in WORLDS)}"
        )
        lab.owed(d['daughter'])
        time.sleep(max(0, began + sum(ms for _, ms in d['steps']) / 1000 + 42 - time.time()))
        lab.divided(lab.said(since), began, d['steps'])
    ended = {it: world['ended'] for it, world in lab.said()['worlds'].items()}
    lab.is_('nobody was cut off', not any(ended.values()), {it: len(them) for it, them in ended.items()})
    if any(ended.values()):
        sys.exit(lab.end())
    if ANIMALS:
        # The game itself stops a world that has had no players for a minute. Until then each half still has the work of
        # all four.
        both = lab.play('two machines, while the copies nobody is in still go on', 12)
        say(f'ticks a second: {both:.1f}')
        t = time.monotonic()
        while (stopped := sum(lab.log(m, it, 'pausing') is not None for m in lab.members() for it in WORLDS)) < len(
            WORLDS
        ) and time.monotonic() - t < 120:
            time.sleep(2)
        lab.is_('the game has stopped the worlds nobody is in', stopped == len(WORLDS), stopped)
        lab.caught_up(30)
    both = lab.play('two machines', 20)
    after = lab.build('two machines')
    lab.is_('it is another place than before', all(before[it].get('at') != after[it].get('at') for it in WORLDS))
    where = lab.where()
    lab.is_(
        'each world has its players in one machine, and each machine some',
        all(len(it) == 1 for it in where.values()) and len({m for it in where.values() for m in it}) == 2,
        where,
    )
    for it, (m,) in where.items():
        other, t, once_more = (
            next(x for x in lab.members() if x != m),
            time.monotonic(),
            [many + 1 for many in left[it]],
        )
        while (empty := lab.left(other, it)) != once_more and time.monotonic() - t < 20:
            time.sleep(0.5)
        lab.is_(
            f'in the other machine the copy of {it} has lost all of them, and here nobody has left',
            empty == once_more and lab.left(m, it) == left[it],
            [empty, lab.left(m, it), left[it]],
        )
    say(f'ticks a second: {alone:.1f} in one machine, {both:.1f} in two')
    code = lab.end()
sys.exit(code)
