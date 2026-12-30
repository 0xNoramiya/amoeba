#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Watches the server during a long test, and records its state whenever it stalls.
  sudo python3 e2e/freeze.py DIRECTORY [--at PLACE] [--seconds N]      until N seconds are over, or its input ends
Ten times a second it writes 4 KiB at PLACE (/var/tmp) with fsync, reads 4 KiB from the disk past the page cache, and
sleeps. Once a second it sends a small request to virtax's control node. From the daemon's journal it learns when a
division was called off or its gate was shut for long. If any of these takes too long, that counts as a freeze. During a
freeze it records four times a second: dirty pages, pages in writeback, the disk's queue, the processors, and every task
in uninterruptible sleep with its kernel stack. Tasks inside virtax's kernel module are marked. It looks for those once
a second even when nothing is slow.
DIRECTORY gets log.txt, and for each freeze the journal of virtax, the daemon and the kernel. The journal is copied at
once, because it rotates. The program changes nothing except its own files."""

import argparse, collections, glob, mmap, os, queue, re, shutil, subprocess, sys, threading, time

MODULE = 'virtax_host'
SLOW, SLOW_VIRTAX, SLOW_GATE, LATE = 0.5, 2.0, 2000, 0.3
BEFORE, CALM = 10, 3  # seconds: logged from before a freeze; without anything slow until the freeze counts as over
now, over = time.monotonic, threading.Event()


def read(path):
    with open(path) as f:
        return f.read()


def clock(t=None):
    t = time.time() if t is None else t
    return time.strftime('%T', time.gmtime(t)) + f'.{int(t % 1 * 10)}'


class Log:
    """The log file, written by a thread of its own. So the caller never waits for the disk, which may be what is
    stalled."""

    def __init__(self, directory):
        os.makedirs(directory, exist_ok=True)
        self.lines, self.file = queue.Queue(), open(os.path.join(directory, 'log.txt'), 'a')
        self.thread = threading.Thread(target=self.run)
        self.thread.start()

    def run(self):
        while (line := self.lines.get()) is not None:
            self.file.write(line + '\n')
            self.file.flush()

    def __call__(self, line, aloud=False):
        self.lines.put(line)
        if aloud:
            print(line, flush=True)

    def end(self):
        self.lines.put(None)
        self.thread.join()


class Probe(threading.Thread):
    """Repeats an operation that should be quick, and measures how long it takes, also while it is still running."""

    def __init__(self, name, slow, every, do):
        super().__init__(daemon=True)
        self.name_, self.slow, self.every, self.do = name, slow, every, do
        self.since, self.took, self.last_slow, self.worst, self.failed = None, [], -1e9, 0, None
        self.start()

    def run(self):
        while not over.is_set():
            self.since = start = now()
            try:
                self.do()
            except Exception as error:
                self.failed = f'{type(error).__name__}: {error}'
            took, self.since = now() - start, None
            self.took.append(took)
            if took > self.slow:
                self.last_slow = now()
            time.sleep(self.every)

    def at_it(self):
        since = self.since
        return now() - since if since else 0

    def is_slow(self):
        return self.at_it() > self.slow or now() - self.last_slow < 0.5

    def longest(self):
        return max([self.at_it(), *self.took[-20:]])

    def minute(self):
        took, self.took = sorted(self.took) or [0], []
        return f'{self.name_} p50 {took[len(took) // 2] * 1e3:.1f}, worst {took[-1] * 1e3:.0f} ms' + (
            f' ({self.failed})' if self.failed else ''
        )


class Disk:
    """The numbers of /proc/diskstats for the disk that holds PLACE."""

    def __init__(self, place):
        device = os.stat(place).st_dev
        self.key = [str(os.major(device)), str(os.minor(device))]
        self.name = self.read()[2]

    def read(self):
        return next(l.split() for l in read('/proc/diskstats').splitlines() if l.split()[:2] == self.key)


class Server:
    """The load of the whole server between two calls of `look`."""

    def __init__(self, disk):
        self.disk = disk
        self.last = self.raw()

    def raw(self):
        vm = dict(l.split() for l in read('/proc/vmstat').splitlines())
        stat = read('/proc/stat').splitlines()
        return (
            now(),
            [int(x) for x in self.disk.read()[3:]],
            [int(x) for x in stat[0].split()[1:9]],
            vm,
            {l.split()[0]: int(l.split()[1]) for l in stat if l.startswith('procs_')},
        )

    def look(self):
        (then, disk0, cpu0, vm0, _), (t, disk, cpu, vm, procs) = self.last, (it := self.raw())
        self.last = it
        span, cpus = max(t - then, 1e-3), [b - a for a, b in zip(cpu0, cpu)]
        total = sum(cpus) or 1
        d = [b - a for a, b in zip(disk0, disk)]
        memory = {l.split(':')[0]: int(l.split()[1]) >> 10 for l in read('/proc/meminfo').splitlines()}
        flushes = (d[15], d[16]) if len(d) > 16 else (0, 0)
        return {
            'at': time.time(),
            'dirty': memory['Dirty'],
            'writeback': memory['Writeback'],
            'available': memory['MemAvailable'],
            'in flight': disk[8],
            'written': d[6] / 2048 / span,
            'read': d[2] / 2048 / span,
            'busy': min(100, d[9] / span / 10),
            'write ms': d[7] / d[4] if d[4] else 0,
            'flush ms': flushes[1] / flushes[0] if flushes[0] else 0,
            'idle': 100 * cpus[3] / total,
            'iowait': 100 * cpus[4] / total,
            'steal': 100 * cpus[7] / total,
            'blocked': procs['procs_blocked'],
            'running': procs['procs_running'],
            'stalls': sum(int(vm[k]) - int(vm0[k]) for k in vm if k.startswith('allocstall') or k == 'compact_stall'),
        }

    def words(self, s):
        return (
            f'{clock(s["at"])}  dirty {s["dirty"]} MiB, writeback {s["writeback"]} MiB, available '
            f'{s["available"]} MiB; {self.disk.name}: {s["in flight"]} in flight, {s["written"]:.0f} MiB/s '
            f'written, {s["read"]:.0f} read, '
            f'busy {s["busy"]:.0f}%, a write {s["write ms"]:.1f} ms, a flush {s["flush ms"]:.1f} ms; processors: '
            f'idle {s["idle"]:.0f}%, iowait {s["iowait"]:.1f}%, steal {s["steal"]:.1f}%; tasks: {s["running"]} '
            f'run, {s["blocked"]} blocked; {s["stalls"]} waits for memory'
        )


class Tasks:
    """All tasks in state D. A task whose context switch count has not changed since the last look has waited since
    then."""

    def __init__(self):
        self.known = {}

    def look(self):
        t, known, found = now(), {}, []
        for stat in glob.iglob('/proc/[0-9]*/task/[0-9]*/stat'):
            try:
                text = read(stat)
                end = text.rindex(')')
                if text[end + 2] != 'D':
                    continue
                task = os.path.dirname(stat)
                switches = sum(int(l.split()[1]) for l in read(task + '/status').splitlines() if 'ctxt_switches' in l)
                try:
                    stack = tuple(
                        re.sub(r'\[<\w+>\] |\+0x\w+/0x\w+', '', l) for l in read(task + '/stack').splitlines()
                    )
                except OSError:
                    stack = ('its stack cannot be read',)
            except (OSError, ValueError):
                continue  # the task has ended meanwhile
            tid = int(os.path.basename(task))
            before = self.known.get(tid)
            since = before[1] if before and before[0] == switches else t
            known[tid] = (switches, since)
            found.append((t - since, re.sub(r'\d+', 'N', text[text.index('(') + 1 : end]), tid, stack))
        self.known = known
        return sorted(found, reverse=True)


def in_module(stack):
    return any(f'[{MODULE}]' in frame for frame in stack)


def grouped(tasks):
    groups = {}
    for waited, name, tid, stack in tasks:
        groups.setdefault((name, stack), []).append((waited, tid))
    return sorted(((max(w)[0], len(w), name, stack) for (name, stack), w in groups.items()), reverse=True)


def words_of(waited, count, name, stack):
    return f'{waited:6.1f} s  {count} x {name}{"  IN " + MODULE if in_module(stack) else ""}: {" < ".join(stack[:9])}'


class Freeze:
    def __init__(self, number, why, server, log):
        self.number, self.why, self.start, self.log = number, why, time.time(), log
        self.worst, self.peak, self.where = collections.Counter(), collections.Counter(), {}
        log(f'== freeze {number} begins at {clock()}: {why}')

    def note(self, sample, tasks, probes, late):
        for p in probes:
            self.worst[p.name_] = max(self.worst[p.name_], p.longest())
        self.worst['the clock, late by'] = max(self.worst['the clock, late by'], late)
        for key, value in sample.items():
            self.peak[key] = max(self.peak[key], value)
        self.peak['least idle'] = max(self.peak['least idle'], 100 - sample['idle'])
        groups = grouped(tasks)
        for waited, count, name, stack in groups:
            old = self.where.get((name, stack), (0, 0))
            self.where[name, stack] = (max(old[0], waited), max(old[1], count))
        for g in groups[:12]:
            self.log('      ' + words_of(*g))

    def end(self, directory, disk):
        p, stop = self.peak, time.time()
        inside = [(w, n, name, s) for (name, s), (w, n) in self.where.items() if in_module(s)]
        self.log(
            f'freeze {self.number}: {clock(self.start)} to {clock(stop - CALM)} UTC, '
            f'{stop - CALM - self.start:.1f} s. First slow: {self.why}\n'
            f'  at worst: {", ".join(f"{k} {v:.2f} s" for k, v in self.worst.items())}\n'
            f'  up to {p["dirty"]} MiB dirty, {p["writeback"]} MiB in writeback; {disk.name}: up to '
            f'{p["in flight"]} in flight, {p["written"]:.0f} MiB/s, busy {p["busy"]:.0f}%, a write '
            f'{p["write ms"]:.0f} ms, a flush {p["flush ms"]:.0f} ms\n'
            f'  processors at most {p["least idle"]:.0f}% busy, iowait {p["iowait"]:.0f}%, steal '
            f'{p["steal"]:.0f}%; {p["stalls"]} waits for memory in one look\n'
            f'  waiting in {MODULE}: {sum(n for _, n, _, _ in inside)} tasks, the longest '
            f'{max([w for w, *_ in inside], default=0):.1f} s; longest anywhere:\n'
            + '\n'.join(
                '    ' + words_of(w, n, name, s)
                for w, n, name, s in sorted(
                    ((w, n, name, s) for (name, s), (w, n) in self.where.items()), reverse=True
                )[:6]
            ),
            aloud=True,
        )

        def copied(name, *what):
            with open(os.path.join(directory, f'freeze-{self.number}.{name}'), 'w') as f:
                subprocess.run(
                    [
                        'journalctl',
                        '--utc',
                        '--no-pager',
                        '-o',
                        'short-precise',
                        '--since',
                        f'@{self.start - 20:.0f}',
                        '--until',
                        f'@{stop + 1:.0f}',
                        *what,
                    ],
                    stdout=f,
                    stderr=subprocess.STDOUT,
                )

        copied('journal', '-u', 'virtax-*', '-u', 'amoeba')
        copied('kernel', '-k')


def about(place):
    """The settings of the server that are needed to interpret the numbers."""
    value = lambda path: read(path).strip() if os.path.exists(path) else 'not there'
    mount = max(
        (
            l.split()
            for l in read('/proc/mounts').splitlines()
            if (os.path.realpath(place) + '/').startswith(l.split()[1].rstrip('/') + '/')
        ),
        key=lambda m: len(m[1]),
        default=['?'] * 4,
    )
    module = f'/sys/module/{MODULE}'
    settings = ', '.join(
        f'{os.path.basename(p)}={value(p)}'
        for p in sorted(glob.glob(module + '/parameters/*'))
        if os.access(p, os.R_OK)
    )
    config = '/etc/virtax/worker.toml'
    away = (
        any(re.match(r'\s*put_away\s*=', l) or re.match(r'\s*\[.*put_away\]', l) for l in read(config).splitlines())
        if os.path.exists(config)
        else None
    )
    return [
        (
            f'# {time.strftime("%F %T", time.gmtime())} UTC, kernel {os.uname().release}, {os.cpu_count()} '
            f'processors; {place} is {mount[2]} on {mount[0]} ({mount[3]})'
        ),
        '# '
        + ', '.join(
            f'{k} {value("/proc/sys/vm/" + k)}'
            for k in (
                'dirty_background_ratio',
                'dirty_ratio',
                'dirty_background_bytes',
                'dirty_bytes',
                'dirty_expire_centisecs',
                'dirty_writeback_centisecs',
            )
        ),
        (
            f'# {MODULE} {value(module + "/version")}, {settings or "no settings"}; put_away in virtax\'s '
            f'worker.toml: {"no such file" if away is None else "set" if away else "not set"}'
        ),
    ]


def ask_virtax():
    """Returns a function that sends a small request to virtax's control node with the daemon's key, or None if vx or
    the daemon's settings are missing."""
    known = '/etc/amoeba/env'
    settings = dict(l.split('=', 1) for l in read(known).splitlines() if '=' in l) if os.path.exists(known) else {}
    environment = {**os.environ, **{k: v.strip('"\'') for k, v in settings.items()}}
    vx = (
        shutil.which(
            'vx', path=f'{os.environ["PATH"]}:{os.path.expanduser("~" + os.environ.get("SUDO_USER", ""))}/.local/bin'
        )
        or ''
    )

    def ask():
        r = subprocess.run(
            [vx, 'network', 'list', '--json'], env=environment, capture_output=True, text=True, timeout=60
        )
        if r.returncode:
            raise RuntimeError(r.stderr.strip()[-120:])

    return ask if os.path.exists(vx) and 'VIRTAX_API' in environment else None


def daemon_says(found):
    """Adds to `found` each division that was called off or had its gate shut for long, from the daemon's journal."""
    log = subprocess.Popen(
        ['journalctl', '-u', 'amoeba', '-o', 'cat', '-n', '0', '-f'],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )

    def follow():
        for line in log.stdout:
            shut = re.search(r'shut for (\d+) ms', line)
            if line.startswith('called off') or shut and int(shut[1]) > SLOW_GATE:
                found.append((now(), 'the daemon: ' + line.strip()[:160]))

    threading.Thread(target=follow, daemon=True).start()
    return log


def main():
    words = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    words.add_argument('directory')
    words.add_argument('--at', default='/var/tmp')
    words.add_argument('--seconds', type=float)
    args = words.parse_args()
    log = Log(args.directory)
    disk = Disk(args.at)
    server, tasks, mine = Server(disk), Tasks(), os.path.join(args.at, f'freeze-probe.{os.getpid()}')
    for line in about(args.at):
        log(line, aloud=True)
    file = os.open(mine, os.O_CREAT | os.O_RDWR, 0o600)
    os.pwrite(file, bytes(1 << 20), 0)
    os.fsync(file)
    straight = os.open(mine, os.O_RDONLY | os.O_DIRECT)
    page = mmap.mmap(-1, 4096)
    probes = [
        Probe('fsync', SLOW, 0.1, lambda: (os.pwrite(file, os.urandom(4096), 0), os.fsync(file))),
        Probe(
            'a read from the disk', SLOW, 0.1, lambda: os.preadv(straight, [page], 4096 * (1 + int(now() * 10) % 255))
        ),
    ]
    if ask := ask_virtax():
        probes.append(Probe('virtax', SLOW_VIRTAX, 1, ask))
    else:
        log('# virtax is not asked: no vx, or no /etc/amoeba/env', aloud=True)
    slow_divisions, freeze, count = [], None, 0
    follower = daemon_says(slow_divisions)
    if not args.seconds:
        threading.Thread(target=lambda: (sys.stdin.read(), over.set()), daemon=True).start()
    before, begin, minute, last_look, looks, last_slow, late_worst, most = (
        collections.deque(maxlen=BEFORE * 2),
        now(),
        now(),
        0,
        0,
        0,
        0,
        collections.Counter(),
    )
    while not over.is_set() and not (args.seconds and now() - begin > args.seconds):
        t = now()
        time.sleep(0.1)
        late = now() - t - 0.1
        late_worst = max(late_worst, late)
        t = now()
        slow = (
            [f'{p.name_} takes {p.longest():.1f} s' for p in probes if p.is_slow()]
            + ([f'a sleep ended {late:.1f} s late'] if late > LATE else [])
            + [slow_divisions.pop(0)[1] for _ in slow_divisions[:]]
        )
        if slow:
            last_slow = t
        if slow and not freeze:
            count += 1
            freeze = Freeze(count, '; '.join(slow), server, log)
            for sample, seen in before:
                log('  ' + server.words(sample))
                for g in grouped(seen)[:4]:
                    log('      ' + words_of(*g))
        if t - last_look >= (0.25 if freeze else 0.5):
            sample, looks, last_look = server.look(), looks + 1, t
            seen = tasks.look() if freeze or looks % 2 else []
            for k in ('dirty', 'writeback', 'in flight', 'steal', 'blocked'):
                most[k] = max(most[k], sample[k])
            stuck = [x for x in seen if in_module(x[3])]
            most['in module'] = max(most['in module'], len(stuck))
            most['longest in module'] = max([most['longest in module'], *(x[0] for x in stuck)])
            if freeze:
                log('  ' + server.words(sample))
                freeze.note(sample, seen, probes, late)
            else:
                before.append((sample, seen))
                for g in grouped([x for x in stuck if x[0] > SLOW]):
                    log(f'{clock()}  waits long: {words_of(*g)}')
        if freeze and t - last_slow > CALM:
            freeze.end(args.directory, disk)
            freeze = None
        if t - minute > 60:
            log(
                f'{clock()}  a minute: {"; ".join(p.minute() for p in probes)}; a sleep late by '
                f'{late_worst * 1e3:.0f} ms; up to {most["dirty"]} MiB dirty, {most["writeback"]} in writeback, '
                f'{most["in flight"]} in flight, steal {most["steal"]:.1f}%; '
                f'in {MODULE} at once {most["in module"]} tasks, the longest {most["longest in module"]:.1f} s'
            )
            minute, late_worst, most = t, 0, collections.Counter()
    if freeze:
        freeze.end(args.directory, disk)
    over.set()
    follower.kill()
    os.unlink(mine)
    log(f'{count} freezes in {(now() - begin) / 60:.1f} minutes', aloud=True)
    log.end()


if __name__ == '__main__':
    main()
