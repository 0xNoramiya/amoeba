#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Minecraft for the video: one unmodified server a real client from outside is in, beside another, in one machine that divides.
In the client's world are programs too, who walk and build, and the client looks through the eyes of one of them.
  I_ACCEPT_THE_MINECRAFT_EULA=yes bash e2e/minecraft.sh      once
  . ~/virtax-one/env; bash deploy/install.sh; python3 demo/minecraft.py NAME WAY OUT [SECONDS [VIEW]]
    NAME      the client's player. The programs have no accounts, so the servers ask nobody who they are
    WAY       the net device on this server behind which the client is: the end of a tunnel that only their computer has the key
              to. The world is at no public port. What comes from there has to be led to the address and port this says
    OUT       what the panel beside the game is made from: a line of JSON ten times a second
    SECONDS   from when they are there until the machine divides (45)
    VIEW      eyes: what one of the programs sees, who watches the others build. above: all of it from above. builder: one of them from
              near. flights: no division, and three flights over the village. four: as eyes, but there are four worlds, each with so
              many cows that one machine is too slow for them, and two go. It is watched for three minutes, until the game has
              stopped the copies nobody is in. Neither eyes nor four: the client looks out of an invisible thing (eyes)
Nobody is let into the world but NAME: the programs come in first, and are then taken off the list. It ends when NAME leaves."""
import hashlib, socket, struct, sys, uuid
sys.path.insert(0, __file__.rsplit('/', 2)[0] + '/e2e' if '/' in __file__ else '../e2e')

def heard(way):
    """As root: says ten times a second when something new last went to the client, and the longest there was nothing."""
    import json, time
    card = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(3)); card.bind((way, 3)); card.settimeout(0.05); last, longest, told, end, gaps = None, 0, 0, None, []
    while True:
        try: packet, (_, _, kind, *_) = card.recvfrom(65536)
        except TimeoutError: kind = None
        now = time.time()
        if kind == socket.PACKET_OUTGOING and packet[0] >> 4 == 4 and packet[9] == 6:
            at = (packet[0] & 15) * 4; length = struct.unpack('!H', packet[2:4])[0] - at - (packet[at + 12] >> 4) * 4; number = (struct.unpack('!I', packet[at + 4:at + 8])[0] + length) & 0xffffffff
            # What is sent once more is nothing new.
            if length > 0 and (end is None or 0 < (number - end) & 0xffffffff < 1 << 31):
                if last: longest = max(longest, now - last)
                if last and now - last > 0.25: gaps = [*gaps[-19:], [last, now]]
                last, end = now, number
        if last and now - told >= 0.1: told = now; print(json.dumps({'at': now, 'last': last, 'longest': max(longest, now - last), 'gaps': gaps}), flush=True)
if sys.argv[1:2] == ['heard']: heard(sys.argv[2])

from lab import *
NAME, WAY, OUT = sys.argv[1:4]; SECONDS, VIEW = (sys.argv[4:] + ['45', 'eyes'][len(sys.argv[4:]):]); SECONDS = int(SECONDS); FILES = os.path.expanduser('~/minecraft'); JAVA = 'public.ecr.aws/docker/library/eclipse-temurin:25-jre'
if not re.fullmatch(r'\w{3,16}', NAME): sys.exit('NAME has to be a name for a player')
if VIEW not in ('eyes', 'above', 'builder', 'flights', 'four'): sys.exit(f'no such view: {VIEW}')
WORLDS = {'yours': (25601, ['Mira', 'Ada', 'Ben', 'Cleo', 'Dan', 'Eva', 'Finn', 'Gus']), 'theirs': (25602, ['Hana', 'Ivo', 'Jun', 'Kai', 'Lea', 'Max'])}
# So many cows make one machine too slow for four worlds, as in e2e/minecraft.py. The first world has a village and builders to do
# as well, and gets fewer. They stand behind the camera.
COWS, AFTER = ({'yours': 900, 'theirs': 1200, 'third': 1200, 'fourth': 1200}, 200) if VIEW == 'four' else ({}, 66)
if COWS: WORLDS.update(third=(25603, ['Nia', 'Oto', 'Pia', 'Rex', 'Sol', 'Tom']), fourth=(25604, ['Uma', 'Vik', 'Wim', 'Xan', 'Yul', 'Zoe']))
PROPERTIES = '''online-mode=false
enforce-secure-profile=false
level-type=minecraft\\:flat
level-seed=5712882209005737305
gamemode=creative
difficulty=peaceful
view-distance=FAR
simulation-distance=5
spawn-protection=0
max-players=20
white-list=true
'''.replace('FAR', '10' if VIEW == 'flights' else '7')
SCENERY = ['gamerule advance_time false', 'gamerule advance_weather false', 'gamerule spawn_mobs false', 'gamerule locator_bar false', 'time set 3500', 'weather clear',
           'fill -11 -60 13 11 -58 16 minecraft:spruce_planks', 'fill -13 -61 -1 13 -61 1 minecraft:smooth_stone', 'fill -13 -61 2 13 -61 11 minecraft:dirt_path',
           # She whose eyes these are walks between two low walls that nobody sees, at the edge, so that she does not look at her own floor.
           'fill -11 -57 12 11 -57 12 minecraft:barrier', 'fill -11 -57 14 11 -57 14 minecraft:barrier']
VILLAGE = 'place structure minecraft:village_plains 8 -60 -42'
PLACES = ['0 -57 13.5 180 0', '-8 -60 2 180 0', '0 -60 2 180 0', '8 -60 2 180 0', '-6 -60 7', '-2 -60 8', '3 -60 7', '6 -60 9']

# Where the invisible thing is, and how it moves in each tick of a flight.
VIEWS = {'above': '0 -40 22 180 42', 'builder': '3.2 -58.4 4.2 165 4', 'flights': '50 -52 -34 112 12'}
FLIGHTS = {'glide': ('50 -52 -34 112 12', '~-0.17 ~ ~-0.035 ~ ~'), 'round': ('27 -38 -18.6 150 23', '^0.22 ^ ^ ~0.30 ~'), 'rise': ('9 -57.5 -30 180 0', '~ ~0.09 ~-0.06 ~ ~0.11')}
PACK = '{"pack":{"description":"the camera","min_format":[101,1],"max_format":[101,1]}}'

class Scene(Lab):
    def __init__(self):
        self.name, self.label, self.bad = 'scene-minecraft', ['--label', 'amoeba.family=scene-minecraft'], 0; self.clean(); version = open(f'{FILES}/version').read().strip()
        self.network = self.made('network', 'create'); net = ['--net', f'eth0={self.network}']; disks = [self.made('disk', 'from-image', image) for image in (JAVA, NODE)]
        for disk in disks: vx('disk', 'wait', disk)
        servers = ' '.join(f'(cd /w/{it}; mkfifo in; sleep 86400 > in & exec java -Xms768M -Xmx768M -Xmn96M -jar /server.jar --nogui < in > out 2>&1) &' for it in WORLDS)
        self.mother = self.made('machine', 'create', disks[0], '--name', 'minecraft', '--cpus', '2', '--memory', '6GiB' if COWS else '4GiB', *net, '--service', 'amoeba', '--', 'sh', '-c', f'while [ ! -e /start ]; do sleep 0.1; done; {servers} wait')
        self.outside = self.made('machine', 'create', disks[1], '--name', 'players', '--cpus', '4', '--memory', '4GiB', *net, '--', 'sleep', '86400')
        for m in (self.mother, self.outside): vx('machine', 'wait', m, 'running')
        write(self.mother, f'{FILES}/server.jar'); write(self.outside, f'{FILES}/bots.tgz', 'demo/players.mjs'); inside(self.outside, 'tar', 'xzf', '/bots.tgz', '-C', '/')
        for it, (port, _) in WORLDS.items(): inside(self.mother, 'sh', '-c', f'mkdir -p /w/{it}; cd /w/{it}; echo eula=true > eula.txt; printf "%s" "$0" > server.properties; echo server-port={port} >> server.properties', PROPERTIES)
        for it, (_, names) in WORLDS.items(): self.let_in(it, names)
        self.address = address(self.mother); inside(self.mother, 'touch', '/start')
        for it in WORLDS: self.log(self.mother, it, 'Done (', 180)
        say(f'{"four" if COWS else "two"} Minecraft {version} in {self.mother}, at {self.address}'); self.rows = {it: None for it in WORLDS}; self.offset = {}; self.ages = {it: {} for it in WORLDS}
        self.programs = {it: subprocess.Popen(['vx', 'machine', 'exec', self.outside, '--', 'env', 'BOTS=/bots/', 'node', '/players.mjs', self.address, str(port), version, *names], stdout=subprocess.PIPE, text=True) for it, (port, names) in WORLDS.items()}
        for it in WORLDS: threading.Thread(target=self.listen, args=(it,), daemon=True).start()
        t = time.monotonic()
        while any(not row or row['there'] < len(WORLDS[it][1]) for it, row in self.rows.items()):
            if time.monotonic() - t > 180 or any(row and row['ended'] for row in self.rows.values()): sys.exit(f'they do not come in: {self.rows}')
            time.sleep(0.5)
    def let_in(self, world, names):
        """Who may come in from now on. `whitelist add` would ask Mojang whose name it is, and these players have no account."""
        def one(name): it = bytearray(hashlib.md5(f'OfflinePlayer:{name}'.encode()).digest()); it[6], it[8] = it[6] & 15 | 48, it[8] & 63 | 128; return {'uuid': str(uuid.UUID(bytes=bytes(it))), 'name': name}
        inside(self.mother, 'sh', '-c', f'printf "%s" "$0" > /w/{world}/whitelist.json', json.dumps([one(name) for name in names]))
    def listen(self, it):
        for line in self.programs[it].stdout:
            if line.startswith('{'): row = json.loads(line); self.offset[it] = min(self.offset.get(it, 1e9), time.time() - row['at'] / 1000); self.rows[it] = row; self.ages[it].update(row['ages'])
    def ticks(self, seconds):
        """Ticks a second of each world over the last so many seconds, by how old it says it is."""
        since = lambda it: [(at, age) for at, age in sorted(self.ages[it].items()) if at / 1000 + self.offset[it] >= time.time() - seconds]
        return {it: round((told[-1][1] - told[0][1]) / (told[-1][0] - told[0][0]) * 1000, 1) if len(told := since(it)) > 1 else 0 for it in WORLDS}
    def log(self, m, world, line, wait=0):
        """What a server says of itself, as soon as this is in it."""
        t = time.monotonic()
        while line not in (text := inside(m, 'cat', f'/w/{world}/out', check=False)):
            if time.monotonic() - t > wait: return None
            time.sleep(0.5)
        return text
    def order(self, m, world, *lines): inside(m, 'sh', '-c', f'cat > /w/{world}/in <<"."\n' + '\n'.join(lines) + '\n.')
    def owner(self):
        """Whose the client's connection is, as the program at the taps has it."""
        key = [str(x) for x in (*map(int, self.address.split('.')), *map(int, self.came[0].split('.')), *self.came[1].to_bytes(2, 'big'), *WORLDS['yours'][0].to_bytes(2, 'big'))]
        it = json.loads(sh('sudo', 'bpftool', '-j', 'map', 'lookup', 'pinned', '/sys/fs/bpf/amoeba/OWNERS', 'key', *key, check=False) or '{}') or {}; return int.from_bytes([int(x, 16) for x in it['value'][:4]], 'little') if 'value' in it else None

with Scene() as lab:
    # A village is only built where the ground is loaded, and that takes a moment.
    lab.order(lab.mother, 'yours', 'forceload add -80 -130 96 30')
    for _ in range(20):
        lab.order(lab.mother, 'yours', VILLAGE)
        if lab.log(lab.mother, 'yours', 'Generated structure', 2): break
    lab.order(lab.mother, 'yours', 'forceload remove all')
    lab.order(lab.mother, 'yours', *SCENERY, *(f'tp {name} {place}' for name, place in zip(WORLDS['yours'][1], PLACES))); inside(lab.outside, 'touch', '/go')
    # Java is slow at first. With all cows at once in the first minute one tick took 60 seconds, and Minecraft ended that world.
    for wait in (90, 30, 30) if COWS else ():
        for it, cows in COWS.items(): lab.order(lab.mother, it, *(f'summon minecraft:cow {26 + nth % 20} -60 {26 + nth // 20 % 20}' for nth in range(cows // 3)))
        time.sleep(wait); say(f'ticks a second with a third more of the cows: {lab.ticks(20)}')
        if min(lab.ticks(20).values()) < 3: sys.exit('one of the worlds stands still')
    if COWS: say(f'cows: {COWS}')
    # Who is in stays in.
    lab.let_in('yours', [NAME]); lab.order(lab.mother, 'yours', 'whitelist reload', 'whitelist list')
    listed = re.findall(r'There are (\d+) whitelisted player\(s\): (.*)', lab.log(lab.mother, 'yours', 'whitelisted player(s):', 20) or ''); lab.is_('one name may come in, and no other', listed and listed[-1] == ('1', NAME), listed and listed[-1][0])
    if lab.bad: sys.exit(lab.end())
    say(amoeba('adopt', lab.mother, '--net', 'eth0', '--pin', str(WORLDS['theirs'][0]), *(word for it, (port, _) in WORLDS.items() if it != 'theirs' for word in ('--group', str(port)))))
    say(f'the client may come to {lab.address}:{WORLDS["yours"][0]}')
    if not (text := lab.log(lab.mother, 'yours', f'{NAME} joined the game', 900)): sys.exit('nobody came')
    at, port = re.search(rf'{NAME}\[/([0-9.]+):(\d+)\] logged in', text).groups(); lab.came = at, int(port); say('they are there')
    # Whoever builds stands in front of the wall. They begin to walk before the server has put them there, and some were behind it then.
    lab.order(lab.mother, 'yours', *(f'execute as {name} at @s run tp @s ~ -60 2 180 0' for name in WORLDS['yours'][1][1:4]), f'gamemode spectator {NAME}', *([f'spectate Mira {NAME}'] if VIEW in ('eyes', 'four') else [f'tp {NAME} {VIEWS[VIEW]}', 'summon minecraft:item_display {} {} {} {{Tags:["camera"],Rotation:[{}f,{}f],teleport_duration:3}}'.format(*VIEWS[VIEW].split())]))
    if VIEW not in ('eyes', 'four'): time.sleep(2); lab.order(lab.mother, 'yours', f'spectate @e[tag=camera,limit=1] {NAME}')
    ears = subprocess.Popen(['sudo', 'python3', __file__, 'heard', WAY], stdout=subprocess.PIPE, text=True); hears = [None]; threading.Thread(target=lambda: [hears.__setitem__(0, json.loads(line)) for line in ears.stdout], daemon=True).start()
    taps, over, out = {lab.owner(): 1}, threading.Event(), open(OUT, 'w')
    def panel():
        while not over.wait(0.1):
            tap, row = lab.owner(), lab.rows['yours']
            if tap: taps.setdefault(tap, len(taps) + 1)
            print(json.dumps({'at': time.time(), 'machine': taps.get(tap), 'heard': hears[0], 'there': row['there'], 'ended': row['ended'], 'ages': [[at / 1000 + lab.offset['yours'], age] for at, age in row['ages']]}), file=out, flush=True)
    showing = threading.Thread(target=panel, daemon=True); showing.start(); time.sleep(SECONDS)
    if VIEW == 'flights':
        def told(what): print(json.dumps({'at': time.time(), 'said': what}), file=out, flush=True); say(what)
        folder = '/w/yours/world/datapacks/film'; inside(lab.mother, 'sh', '-c', f'mkdir -p {folder}/data/film/function; printf %s "$0" > {folder}/pack.mcmeta', PACK)
        for it, (_, moves) in FLIGHTS.items(): inside(lab.mother, 'sh', '-c', f'printf "%s" "$0" > {folder}/data/film/function/{it}.mcfunction', f'execute as @e[tag=camera] at @s run tp @s {moves}\nschedule function film:{it} 1t\n')
        lab.order(lab.mother, 'yours', 'reload'); time.sleep(3)
        for it, (begins, _) in FLIGHTS.items():
            lab.order(lab.mother, 'yours', f'tp @e[tag=camera] {begins}'); time.sleep(6); told(f'{it} begins'); lab.order(lab.mother, 'yours', f'function film:{it}'); time.sleep(16); lab.order(lab.mother, 'yours', f'schedule clear film:{it}'); told(f'{it} ends'); time.sleep(5)
        lab.is_('the client is still in it', f'{NAME} left the game' not in lab.log(lab.mother, 'yours', 'Done (')); say('this ends when the client leaves'); t = time.monotonic()
        while f'{NAME} left the game' not in lab.log(lab.mother, 'yours', 'Done (') and time.monotonic() - t < 900: time.sleep(1)
        over.set(); showing.join(); sh('sudo', 'pkill', '-f', 'minecraft.py heard', check=False); sys.exit(lab.end())
    before = lab.ticks(20)
    for _ in range(8):  # On a slow disk a division is given up before anybody has to wait. Then it is asked for again.
        began = time.time(); d = amoeba('divide', lab.mother, check=False)
        if not isinstance(d, str): break
        print(json.dumps({'at': began, 'said': 'given up', 'until': time.time(), 'why': d}), file=out, flush=True); say(d); time.sleep(20)
    else: sys.exit('the disk stays slow')
    print(json.dumps({'at': began, 'said': 'divide'}), file=out, flush=True); print(json.dumps({'at': time.time(), 'said': 'divided', 'steps': d['steps'], 'gate': d['gate_shut_ms']}), file=out, flush=True)
    say('ms:', ', '.join(f'{k} {v:.0f}' for k, v in d['steps']), f'| gate shut {d["gate_shut_ms"]:.0f}')
    lab.is_('the world with the client went, and no stray is left', d['moved'] == len(WORLDS['yours'][1]) + 1 + (len(WORLDS['fourth'][1]) if COWS else 0) and d['strays_left'] == 0 and not d['remarks'], {k: d[k] for k in ('moved', 'stayed', 'strays_left', 'remarks')})
    left = lambda: f'{NAME} left the game' in (lab.log(d['daughter'], 'yours', 'Done (') or '')
    for _ in range(AFTER):
        time.sleep(1)
        if left(): break
    if COWS: say(f'ticks a second, in the 20 s before the order: {before}, and {AFTER - 20} to {AFTER} s after the division: {lab.ticks(20)}')
    lab.is_(f'{"three minutes" if COWS else "a minute"} later the client is still in it', not left()); lab.is_('its connection is the daughter\'s', taps.get(lab.owner()) == 2)
    lab.is_('nobody was cut off', all(row['there'] == len(WORLDS[it][1]) and not row['ended'] for it, row in lab.rows.items()), {it: [row['there'], row['ended']] for it, row in lab.rows.items()})
    say(f"the longest the client was sent nothing: {hears[0]['longest']:.2f} s"); say('this ends when the client leaves'); t = time.monotonic()
    while not left() and time.monotonic() - t < 900: time.sleep(1)
    over.set(); showing.join(); sh('sudo', 'pkill', '-f', 'minecraft.py heard', check=False)
    names = [NAME, *(name for _, there in WORLDS.values() for name in there)]; seen = {who for m in lab.members() for it in WORLDS for who in re.findall(r'(\w+) ?[\[(]/[0-9.]+:\d+[\])]', lab.log(m, it, 'Done (') or '')}; lab.is_('nobody else has tried to come in', seen == set(names), sorted(seen - set(names))); code = lab.end()
sys.exit(code)
