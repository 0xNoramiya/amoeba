#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Runs guest/newborn (C, the reference) and the Rust one on the same machine, and compares what they say and do.

In network, pid and mount namespaces of its own, so nothing outside is touched:
  sudo unshare --net --pid --mount --fork --mount-proc python3 e2e/newborn-same.py guest/newborn target/x86_64-unknown-linux-musl/release/newborn
"""

import os, re, select, socket, subprocess, sys, time

C, RUST = map(os.path.abspath, sys.argv[1:3])
FAMILY = '10.9.0.9'
bad = 0
assert os.getpid() < 10, 'run it under unshare, as above'


def sh(*w):
    return subprocess.run(w, check=True, capture_output=True, text=True).stdout


def same(what, a, b):
    global bad
    ok = a == b
    bad += not ok
    print(f'{"same" if ok else "DIFFERENT"}: {what}: {a!r}' + ('' if ok else f' and {b!r}'))


def ip(*w):
    sh('ip', *w)


def state():
    return sorted(re.findall(r'inet (\S+)', sh('ip', '-4', 'addr', 'show', 'dev', 'lo'))), open(
        '/proc/sys/net/ipv4/conf/all/arp_announce'
    ).read().strip()


ip('link', 'set', 'lo', 'up')
for n in (3, 4, 5):
    ip('addr', 'add', f'10.9.0.{n}/32', 'dev', 'lo')


def pair(family, listen, here, there):
    l = socket.socket(family)
    l.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    l.bind((listen, 0))
    l.listen()
    c = socket.socket()
    c.bind((there, 0))
    c.connect((here, l.getsockname()[1]))
    return l, c, l.accept()[0]


kept = [
    pair(socket.AF_INET, '0.0.0.0', '10.9.0.3', '10.9.0.4'),
    pair(socket.AF_INET6, '::', '10.9.0.3', '10.9.0.4'),
    pair(socket.AF_INET, '0.0.0.0', '10.9.0.5', '10.9.0.4'),
    pair(socket.AF_INET, '0.0.0.0', '127.0.0.1', '127.0.0.1'),
]
half = pair(socket.AF_INET, '0.0.0.0', '10.9.0.3', '10.9.0.4')
half[1].shutdown(socket.SHUT_WR)
asleep = subprocess.Popen(['unshare', '--net', 'sleep', '100'])  # another network namespace: not theirs to speak of

seen = [sorted(sh(p, 'sockets').split('\n')) for p in (C, RUST)]
same('sockets', *seen)
assert len(seen[0]) > 8

ip('addr', 'del', '10.9.0.5/32', 'dev', 'lo')
before = state()
said, after, gone = [], [], []
for p in (C, RUST):
    said.append(sh(p, 'hold', FAMILY))
    after.append(state())
    gone.append((sh(p, 'release', FAMILY), state()))
    for a in (3, 4):
        ip('addr', 'add', f'10.9.0.{a}/32', 'dev', 'lo')
    ip('addr', 'del', FAMILY + '/32', 'dev', 'lo')
    open('/proc/sys/net/ipv4/conf/all/arp_announce', 'w').write('0\n')
    assert state() == before, (state(), before)
same('hold says', *said)
same('hold leaves', *after)
same('release says and leaves', *gone)
assert '10.9.0.5/32' in after[0][0] and '10.9.0.5/32' not in gone[0][1][0]

# A program with OpenSSL's generators and one with a page to be wiped on fork. Each draws before each look.
draw = subprocess.Popen(
    [sys.executable, '-c', 'import ssl, sys\nfor l in sys.stdin: print(ssl.RAND_bytes(8).hex(), flush=True)'],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    text=True,
)
wipes = subprocess.Popen(['rig/wipes'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)


def drawn():
    for p in (draw, wipes):
        p.stdin.write('\n')
        p.stdin.flush()
        p.stdout.readline()


found = []
for p in (C, RUST):
    drawn()
    found.append(re.sub(r' ms=.*', '', sh(p, 'fresh').strip()))
same('fresh', *found)
assert 'wiped=1' in found[0] and 'generators=0' not in found[0], found


# What a generator is behind, or in, when it cannot be got at. Both have to find it, or to say that they did not.
def fresh(p, *under):
    r = subprocess.run([*under, p, 'fresh'], capture_output=True, text=True)
    return r.returncode, re.sub(r' ms=.*', '', r.stdout.strip()), r.stderr.strip()


def over(what, pid, on):
    sh('mount', '--bind', what, f'/proc/{pid}/mem') if on else sh('umount', f'/proc/{pid}/mem')


for what, why in (('/dev/full', 'written'), ('/dev/null', 'read')):
    for one, name in ((draw, 'OpenSSL\'s'), (wipes, 'a page to be wiped')):
        drawn()
        over(what, one.pid, True)
        said = [fresh(p) for p in (C, RUST)]
        over(what, one.pid, False)
        print('  ' + said[1][2][-120:])
        if what == '/dev/null' or one is wipes:
            same(f'memory that cannot be {why} ({name}) fails', *[r[0] for r in said])
            bad += said[1][0] != 1 or f'({one.pid})' not in said[1][2]
said = [fresh(p, 'setpriv', '--reuid', '65534', '--regid', '65534', '--clear-groups') for p in (C, RUST)]
same('who may not look says so', *[r[0] for r in said])
bad += said[1][0] != 1
# The first of two pages is one the program has forbidden to itself, as below a thread's stack. The generator is in the
# second. The program says whether it still remembers the process's own id.
hides = subprocess.Popen(
    [
        sys.executable,
        '-c',
        r'''
import ctypes, mmap, os, struct, sys, time
it = mmap.mmap(-1, 8192, mmap.MAP_PRIVATE | mmap.MAP_ANONYMOUS)
it[0] = 1
at = ctypes.addressof(ctypes.c_char.from_buffer(it))
for line in sys.stdin:
    if line == 'look\n':
        print(int.from_bytes(it[4096:4100], 'little') == os.getpid(), flush=True)
        continue
    fields = (os.getpid(), 0, 0, 256, 0, 1 << 16, 32, 2**31 - 1, 0, 0, 0, 0, 0, 256, int(time.time()), 420)
    it[4096:4192] = struct.pack('<iHHIIQQQQQQQIIqq', *fields)
    print(ctypes.CDLL(None).madvise(ctypes.c_void_p(at), 4096, 102), flush=True)
''',
    ],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    text=True,
)


def hidden(line='make'):
    hides.stdin.write(line + '\n')
    hides.stdin.flush()
    return hides.stdout.readline().strip()


if hidden() == '0':
    said = []
    for p in (C, RUST):
        drawn()
        hidden()
        assert hidden('look') == 'True'
        said.append((fresh(p)[0], 'as it was' if hidden('look') == 'True' else 'made new'))
    same('a generator behind a page nobody may touch', *said)
    bad += said[1] != (0, 'made new')
    hides.kill()
    hides.wait()
else:
    print('this kernel has no pages a program can forbid to itself')
    hides.kill()
[p.kill() for p in (draw, wipes, asleep)]
print('all the same' if not bad else f'{bad} different')
sys.exit(bad > 0)
