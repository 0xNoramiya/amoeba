#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Tests a Postgres that is divided (demo/postgres/half.sh). The first machine keeps the writers. Half of the readers
move to the daughter without reconnecting, and the daughter replicates what is written after the cut.
  . ~/virtax-one/env; bash deploy/install.sh; python3 e2e/postgres.py WHAT [TIMES [NAME]]
  follow    TIMES divisions (20), each while writers and readers run. Afterwards both halves must have the same rows
  late      the same (6), but the writers are paused until the division is over, not only until the capture
  no-pause  the same (6) without pausing the writers during the cut, to show why the pause is needed
  gone      nothing is kept for a daughter that is killed, retired or never started, even if the daemon dies meanwhile
  clock     the first machine's clock goes back ten times, as can happen when virtax resumes a machine after a pause
  rates     reads a second before and after a division, and how far the daughter is behind
"""

import sys, time
from lab import *

what, times = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 0
NAME = sys.argv[3] if len(sys.argv) > 3 else what  # for several of them side by side
IMAGE = 'public.ecr.aws/docker/library/postgres:16-alpine'
WRITER, READERS = 6432, (6433, 6434, 6435, 6436)
# Each step of a client writes a row to `log` in the same transaction.
WRITE = r'''\set a random(1, 100000)
begin;
update steps set n = n + 1 where client = :client_id returning n \gset now_
insert into log (client, n, said) values (:client_id, :now_n, md5(:now_n::text));
update accounts set balance = balance + 1 where id = :a;
commit;
'''
# A reader must see only whole transactions, and never an older state than before.
READ = (
    r'''select n, (select coalesce(max(n), 0) from log where client = :client_id) as logged from steps'''
    r''' where client = :client_id \gset now_
\if :now_n <> :now_logged or :now_n < :seen
select 'half a transaction, or an older state' / 0;
\endif
\set seen :now_n
'''
)
HEAVY = r'''\set a random(1, 95000)
select sum(balance), count(*) from accounts where id between :a and :a + 5000;
'''
# Ten readers of this share four connections to Postgres, so some of them are waiting at any moment.
SLOW = 'select pg_sleep(0.2);'
SUMS = (
    "select count(*), md5(string_agg(client || ':' || n || ':' || said || at, ',' order by client, n)) from log;\n"
    "select md5(string_agg(client || ':' || n, ',' order by client)) from steps; "
    "select sum(balance), md5(string_agg(id || ':' || balance, ',' order by id)) from accounts"
)


class Bench:
    """A pgbench in the callers' machine. It ends with an error as soon as one of its connections does."""

    n = itertools.count(1)

    def __init__(self, lab, port, script, clients, seconds):
        self.m, self.log = lab.outside, f'/tmp/bench{next(Bench.n)}'
        user = 'writer' if port == WRITER else 'reader'
        inside(
            self.m,
            'sh',
            '-c',
            f'''export PGPASSWORD={user}; setsid sh -c "pgbench -h {lab.address} -p {port} -U {user} -n -M simple '''
            f'''-D seen=0 -c {clients} -j 2 -T {seconds} -P 1 --progress-timestamp -l --log-prefix={self.log}.each '''
            f'''-f /{script}.sql app; echo exit \\$?" > {self.log} 2>&1 < /dev/null &''',
        )

    def ended(self, wait=60):
        t = time.monotonic()
        while 'exit ' not in (said := inside(self.m, 'cat', self.log)):
            if time.monotonic() - t > wait:
                return False, 0, 0, said.splitlines()[-3:]
            time.sleep(0.3)
        done = re.search(r'actually processed: (\d+)', said)
        fine = 'exit 0' in said and 'failed transactions: 0 ' in said and 'abort' not in said
        longest = inside(
            self.m,
            'sh',
            '-c',
            f"cat {self.log}.each.* | awk '$3 > m {{ m = $3 }} END {{ print m / 1000 }}'; rm {self.log}.each.*",
        )
        return (
            fine,
            int(done[1]) if done else 0,
            float(longest or 0),
            [] if fine else [l for l in said.splitlines() if re.search('error|fatal|exit|warning', l, re.I)][:6],
        )

    @staticmethod
    def stop(benches):
        """Ends them as if their time were over: they finish the current transactions and print their results."""
        inside(benches[0].m, 'pkill', '-ALRM', 'pgbench')
        return [bench.ended() for bench in benches]

    def rates(self):
        return {
            float(l.split()[1]): float(l.split()[3])
            for l in inside(self.m, 'cat', self.log).splitlines()
            if l.startswith('progress: ')
        }


class Halves(Lab):
    """A mother with two processors that runs Postgres behind PgBouncer, and a machine for callers."""

    def __init__(self, name, cpus=2, late=False):
        self.name, self.label, self.bad = name, ['--label', f'amoeba.family={name}'], 0
        self.clean()
        self.network, second = self.made('network', 'create'), self.made('network', 'create')
        disks = [self.made('disk', 'from-image', IMAGE) for _ in '12']
        for disk in disks:
            vx('disk', 'wait', disk)
        hook = lambda word, seconds: {'command': ['/bin/sh', '/half.sh', word], 'seconds': seconds}
        config = {
            'before_division': hook('before', 10),
            **({} if late else {'after_capture': hook('captured', 10)}),
            'after_division': hook('after', 10),
            'on_settled': hook('settled', 30),
            'on_gone': hook('gone', 10),
        }
        self.mother = self.made(
            'machine',
            'create',
            disks[0],
            '--name',
            'postgres',
            '--cpus',
            str(cpus),
            '--memory',
            '2GiB',
            '--net',
            f'eth0={self.network}',
            '--net',
            f'eth1={second}',
            '--service',
            'amoeba',
            '--config',
            f'amoeba={json.dumps(config)}',
            '--env',
            'WRITER_PASSWORD=writer',
            '--env',
            'READER_PASSWORD=reader',
            '--',
            'sh',
            '-c',
            'while [ ! -e /amoeba/schema.sql ]; do sleep 0.1; done; exec sh /half.sh start',
        )
        self.outside = self.made(
            'machine',
            'create',
            disks[1],
            '--name',
            'callers',
            '--cpus',
            '2',
            '--memory',
            '1GiB',
            '--net',
            f'eth0={self.network}',
            '--',
            'sleep',
            '86400',
        )
        for m in (self.mother, self.outside):
            vx('machine', 'wait', m, 'running')
        self.address = address(self.mother)
        write(self.mother, 'demo/postgres/half.sh')
        inside(self.mother, 'mkdir', '/amoeba')
        self.put(self.mother, '/amoeba/schema.sql', open('demo/postgres/schema.sql').read())
        for script, text in (('write', WRITE), ('read', READ), ('heavy', HEAVY), ('slow', SLOW)):
            self.put(self.outside, f'/{script}.sql', text)
        t = time.monotonic()
        while '1' not in vx(
            'machine',
            'exec',
            self.outside,
            '--',
            'sh',
            '-c',
            (
                f"PGPASSWORD=reader PGCONNECT_TIMEOUT=2 psql -XqAt -h {self.address} -p {READERS[-1]} -U reader app "
                f"-c 'select 1'"
            ),
            check=False,
        ):
            if time.monotonic() - t > 60:
                sys.exit(f"Postgres does not start: {vx('machine', 'logs', self.mother, check=False)[-1500:]}")
            time.sleep(0.5)
        say(f'Postgres is in {self.mother}, at {self.address}')
        say(
            amoeba(
                'adopt',
                self.mother,
                '--net',
                'eth0',
                '--pin',
                str(WRITER),
                *(w for port in READERS for w in ('--group', str(port))),
            )
        )

    def put(self, m, path, text):
        subprocess.run(
            ['vx', 'machine', 'fs', 'write', m, path + '.new', '--mode', '644'],
            input=text,
            text=True,
            check=True,
            capture_output=True,
        )
        inside(m, 'mv', path + '.new', path)

    def sql(self, m, text, user='postgres', check=True):
        return vx(
            'machine',
            'exec',
            m,
            '--',
            'sh',
            '-c',
            'psql -XqAt -h /var/run/postgresql -U "$0" -d app -c "$1" 2>&1',
            user,
            text,
            check=check,
        ).strip()

    def slots(self):
        return self.sql(self.mother, 'select slot_name from pg_replication_slots').split()

    def no_slots(self, what):
        t = time.monotonic()
        while self.slots() and time.monotonic() - t < 20:
            time.sleep(0.3)
        self.is_(what, self.slots() == [], f'{self.slots()} {time.monotonic() - t:.1f} s later')

    def followed(self, daughter, wait=10):
        """Waits until the daughter has everything the first machine had at the time of this call. Returns '' then, or
        the reason if it does not within `wait` seconds."""
        end = self.sql(self.mother, 'select pg_current_wal_lsn()')
        t = time.monotonic()
        while time.monotonic() - t < wait:
            if self.sql(self.mother, f"select confirmed_flush_lsn >= '{end}' from pg_replication_slots") == 't':
                return ''
            time.sleep(0.1)
        return next(
            (l for l in reversed(inside(daughter, 'cat', '/amoeba/log').splitlines()) if 'ERROR' in l),
            'she is behind, and says nothing',
        )

    def same(self, daughter):
        ours, hers = self.sql(self.mother, SUMS).split('\n'), self.sql(daughter, SUMS).split('\n')
        return ours == hers, ours[0].split('|')[0], hers[0].split('|')[0]

    def run(self, seconds, clients=10):
        return [Bench(self, WRITER, 'write', 8, seconds)] + [
            Bench(self, port, 'read', clients, seconds) for port in READERS
        ]


if what in ('follow', 'late', 'no-pause'):
    with Halves(NAME, late=what == 'late') as lab:
        if what == 'no-pause':
            inside(lab.mother, 'touch', '/amoeba/no-pause')
        wrong, gates, held, slowest, strays, lost = [], [], [], [], [], 0
        times = times or (20 if what == 'follow' else 6)
        for nth in range(1, times + 1):
            benches = lab.run(100)
            time.sleep(1.5)
            d = amoeba('divide', lab.mother)
            daughter = d['daughter']
            time.sleep(1.5)
            ends = Bench.stop(benches)
            lost += not all(e[0] for e in ends)
            why = '; '.join(d['remarks']) or lab.followed(daughter)
            strays.append(d['strays_left'])
            alike, ours, hers = lab.same(daughter)
            gates.append(d['gate_shut_ms'])
            held.append(ends[0][2])
            slowest.append(max(e[2] for e in ends[1:]))
            refused = [
                lab.sql(daughter, 'update steps set n = 0', user='writer', check=False),
                inside(
                    daughter,
                    'sh',
                    '-c',
                    (
                        f"PGPASSWORD=writer psql -XqAt -h 127.0.0.1 -p {READERS[0]} -U writer app -c 'update steps "
                        f"set n = 0' 2>&1"
                    ),
                    check=False,
                ),
            ]
            fine = (
                not why
                and alike
                and (d['moved'], d['stayed']) == (20, 28)
                and 'read-only' in refused[0]
                and 'ERROR' in refused[1]
            )
            wrong += [] if fine else [nth]
            say(
                (
                    f"{'' if fine else 'NOT '}well {nth}: moved {d['moved']}, stayed {d['stayed']}, gate "
                    f"{d['gate_shut_ms']:.0f} ms, {ends[0][1]} writes and {sum(e[1] for e in ends[1:])} reads, a "
                    f"writer waited {held[-1]:.0f} ms at most and a reader {slowest[-1]:.0f}, rows {ours} and {hers}"
                )
                + (f': {why or refused}' if not fine else '')
                + ''.join(str(e[3]) for e in ends if e[3])
            )
            if nth % 2:
                amoeba('retire', daughter)
            else:
                lab.gone(daughter)
            t = time.monotonic()
            while lab.slots() and time.monotonic() - t < 20:
                time.sleep(0.3)
            if lab.slots():
                lab.is_('no slot is left', False, lab.slots())
                break
        q = lambda v, p: sorted(v)[min(len(v) - 1, int(p * len(v)))]
        for name, v in (
            ('gate shut', gates),
            ('longest wait of a writer', held),
            ('longest wait of a reader', slowest),
        ):
            say(f'{name}, ms: p50 {q(v, 0.5):.0f}, worst {max(v):.0f}')
        lab.is_('no copy of a connection is left', sum(strays) == 0, strays)
        lab.is_(
            'no connection was lost, and no reader saw half a transaction or an older state',
            lost == 0,
            f'{lost} runs of {times}',
        )
        if what != 'no-pause':
            lab.is_(
                'each time both halves had the same rows, and the daughter refused to write',
                wrong == [],
                f'{times - len(wrong)} of {times}',
            )
        else:
            lab.is_('without the pause some of them end up different', wrong != [], f'{len(wrong)} of {times}')

if what == 'gone':
    with Halves('gone') as lab:
        steps = lambda: int(lab.sql(lab.mother, 'select sum(n) from steps'))
        made = lambda: [
            m['id']
            for m in json.loads(vx('machine', 'list', '--label', f'amoeba.family={lab.mother}', '--json'))['machines']
        ]

        def writes_on(what):
            was = steps()
            time.sleep(1)
            now = steps()
            lab.is_(what, now > was, f'{now - was} writes in a second')

        writers = Bench(lab, WRITER, 'write', 8, 300)
        time.sleep(1)
        lab.sql(lab.mother, "select pg_create_logical_replication_slot('somebody_elses', 'pgoutput')")
        d = amoeba('divide', lab.mother)['daughter']
        lab.is_(
            "a slot of somebody else's stays",
            lab.sql(lab.mother, "select count(*) from pg_replication_slots where slot_name = 'somebody_elses'") == '1',
        )
        lab.sql(lab.mother, "select pg_drop_replication_slot('somebody_elses')")
        lab.is_('she follows', lab.followed(d) == '' and len(lab.slots()) == 1, lab.slots())
        lab.gone(d)
        lab.no_slots('killed: no slot is left')
        d = amoeba('divide', lab.mother)['daughter']
        why = str(amoeba('divide', d, check=False))
        lab.is_('she who follows does not divide', 'before a division failed' in why and lab.followed(d) == '', why)
        amoeba('retire', d)
        lab.no_slots('retired: no slot is left')
        it = at_the_gate(lab.mother)
        lab.gone(until_made(it, made)[0])
        why = it.communicate()[0].strip()
        lab.no_slots('called off: no slot is left')
        writes_on('and the writers go on')
        lab.is_('it was called off', 'called off' in why, why)
        it = at_the_gate(lab.mother)
        killed(lab)
        it.communicate()
        time.sleep(3)
        more = lab.members()[1:]
        if more:
            lab.is_(
                'the daemon died, and there is a daughter: she follows',
                lab.followed(more[0]) == '' and len(lab.slots()) == 1,
                lab.slots(),
            )
            amoeba('retire', more[0])
        lab.no_slots('the daemon died: no slot is left')
        writes_on('and the writers go on')
        d = amoeba('divide', lab.mother)['daughter']
        sh('sudo', 'systemctl', 'stop', 'amoeba')
        lab.gone(d)
        sh('sudo', 'systemctl', 'start', 'amoeba')
        lab.no_slots('killed while there was no daemon: no slot is left')
        inside(
            lab.outside,
            'sh',
            '-c',
            (
                f"PGPASSWORD=writer setsid psql -h {lab.address} -p {WRITER} -U writer app -c 'begin; update accounts "
                f"set balance = 0 where id = 1; select pg_sleep(20); commit' > /tmp/long 2>&1 < /dev/null &"
            ),
        )
        time.sleep(1)
        why = str(amoeba('divide', lab.mother, check=False))
        lab.is_('a transaction that takes longer than the pause may: no division', 'still ran after 10 s' in why, why)
        lab.no_slots('and no slot is left')
        writes_on('and the writers go on')
        ((fine, done, longest, said),) = Bench.stop([writers])
        lab.is_(
            'no writer noticed any of it',
            fine and done > 0,
            f'{done} writes, one waited {longest:.0f} ms' + str(said or ''),
        )

if what == 'clock':
    with Halves(NAME) as lab:
        benches = [Bench(lab, WRITER, 'write', 8, 100)] + [Bench(lab, port, 'slow', 10, 100) for port in READERS]
        time.sleep(2)
        for _ in range(10):
            inside(lab.mother, 'sh', '-c', 'date -s @$(date +%s)')  # sets the clock back to the last whole second
            time.sleep(0.5)
        ends = Bench.stop(benches)
        lab.is_('nobody was lost', all(e[0] for e in ends), [e[3] for e in ends if e[3]])

if what == 'rates':
    with Halves('rates') as lab:
        writers = Bench(lab, WRITER, 'write', 2, 40)
        readers = [Bench(lab, port, 'heavy', 10, 40) for port in READERS]
        time.sleep(14)
        d = amoeba('divide', lab.mother)
        daughter, cut = d['daughter'], time.time()
        say(f"divided: {d['moved']} readers went, gate {d['gate_shut_ms']:.0f} ms", d['remarks'] or '')
        behind = []
        while time.time() < cut + 14:
            behind.append(
                lab.sql(
                    lab.mother,
                    (
                        "select extract(epoch from replay_lag) * 1000, pg_current_wal_lsn() - replay_lsn from "
                        "pg_stat_replication"
                    ),
                ).split('|')
            )
            time.sleep(0.2)
        ends = [b.ended() for b in [writers, *readers]]
        lab.is_('nobody was lost', all(e[0] for e in ends), [e[3] for e in ends if e[3]])
        seconds = {}
        for r in readers:
            for at, rate in r.rates().items():
                seconds.setdefault(int(at), []).append(rate)
        first = min(seconds)
        line = {at - first: sum(v) for at, v in sorted(seconds.items()) if len(v) == 4}
        say('reads a second:', ' '.join(f'{v:.0f}' for v in line.values()))
        mean = lambda v: sum(v) / len(v)
        at = int(cut) - first
        before, after = (mean([v for s, v in line.items() if a <= s <= b]) for a, b in ((2, at - 3), (at + 4, at + 14)))
        lab.is_(
            'more is read by two halves than by one',
            after > 1.3 * before,
            f'{before:.0f} a second before, {after:.0f} after: {after / before:.2f} times',
        )
        lab.is_('she follows', lab.followed(daughter) == '' and lab.same(daughter)[0])
        ms, size = [sorted(float(b[at]) for b in behind[5:] if len(b) == 2 and b[0]) for at in (0, 1)]
        say(
            f'how far she is behind, by the first machine\'s own account, {len(ms)} times: p50 '
            f'{ms[len(ms) // 2]:.1f} ms, worst {ms[-1]:.1f} ms; {size[len(size) // 2]:.0f} and {size[-1]:.0f} '
            f'bytes of log'
        )
sys.exit(lab.end())
