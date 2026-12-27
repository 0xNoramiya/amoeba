#!/usr/bin/env python3
"""Part 4: e2e/servers.py arena 10000 16 with plain virtax, and what is dropped and sent again on the way. In ~/amoeba: python3 ~/out/lost.py OUT"""
import collections, glob, json, os, re, subprocess, sys, threading, time
sys.argv, OUT = sys.argv[:1], sys.argv[1]; sys.path.insert(0, os.path.expanduser('~/amoeba/e2e'))
from lab import *
from concurrent.futures import ThreadPoolExecutor
os.makedirs(OUT, exist_ok=True); began = time.time()
def note(*w): print(f'{time.time() - began:7.1f}', *w, flush=True)
# What each machine writes down about itself every few seconds.
SAMPLER = r'''every=$1; while :; do
echo "T $(date +%s) $(awk 'FNR%2==1{split($0,h);next}{for(i=2;i<=NF;i++)if($i+0)printf "%s=%s ",h[i],$i}' /proc/net/snmp /proc/net/netstat) dev=$(awk '/eth0/{print $3","$4","$5","$11","$12","$13}' /proc/net/dev) softnet=$(awk '{printf "%s:%s,",$2,$3}' /proc/net/softnet_stat) $(cut -d' ' -f1 /proc/loadavg)" >> /tmp/lost.txt
awk 'FNR>1&&$4=="01"{n++; if($7!="00000000"){r++; if($7>m)m=$7; if($7>="00000004")print $2,$3,$5,$6,$7}} END{print "all",n+0,"again",r+0,"most",m}' /proc/net/tcp /proc/net/tcp6 > /tmp/stuck.new; mv /tmp/stuck.new /tmp/stuck; echo "S $(date +%s) $(tail -1 /tmp/stuck)" >> /tmp/lost.txt
sleep $every; done'''
open('/tmp/sampler.sh', 'w').write(SAMPLER)
text = open('e2e/servers.py').read(); end = "longest silence {max(s['silence'] for s in last)} ms\")\nsys.exit"; assert text.count(end) == 1
open('e2e/servers_held.py', 'w').write(text.replace(end, end.replace('\nsys.exit', "\n        open('/tmp/held', 'w').close()\n        while os.path.exists('/tmp/held'): time.sleep(0.5)\nsys.exit")))
if os.path.exists('/tmp/held'): os.remove('/tmp/held')
def drops():
    """virtax's own counts of what it dropped, by map and reason."""
    out = {}
    for m in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'show')):
        if m.get('name') == 'VIRTAX_DROPS':
            for e in json.loads(sh('sudo', 'bpftool', '-j', 'map', 'dump', 'id', str(m['id']))):
                n = sum(int.from_bytes(bytes(int(x, 16) for x in v['value']), 'little') for v in e['values'])
                if n: out[f"{m['id']}:{int(e['key'][0], 16)}"] = n
    return out
def links():
    read = lambda p: int(open(p).read()); out = {}
    for d in glob.glob('/sys/class/net/*/statistics'):
        try: out[d.split('/')[4]] = [read(f'{d}/{k}') for k in ('rx_packets', 'rx_dropped', 'tx_packets', 'tx_dropped')]
        except OSError: pass
    return out
before = drops(); run = subprocess.Popen(['python3', '-u', 'e2e/servers_held.py', 'arena', '10000', '16'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env={**os.environ, 'FIRST': 'worker-0', 'SECOND': 'worker-0'})
said = []
def listen():
    for line in run.stdout: said.append(line); note('|', line.rstrip()[:400])
threading.Thread(target=listen, daemon=True).start()
machines, host, captured = {}, open(f'{OUT}/taps.txt', 'w'), []
def install(m):
    it = machine(m['id']); at = address(m['id']); vx('machine', 'fs', 'write', m['id'], '/sampler.sh', '--input', '/tmp/sampler.sh', '--mode', '755')
    inside(m['id'], 'sh', '-c', f"setsid sh /sampler.sh {4 if m['name'] == 'swarm' else 2} > /dev/null 2>&1 < /dev/null &"); return m['id'], m['name'], at, tap_at(at)
def capture(who, line):
    """Where the packets of one connection that is stuck end: as they pass the arena's tap and the players' tap."""
    here, there = line.split()[:2]; port = int(there.rsplit(':', 1)[1], 16); room = int(here.rsplit(':', 1)[1], 16); note('stuck', who, line); them = []
    names = {l['ifindex']: l['ifname'] for l in json.loads(sh('ip', '-j', 'link'))}
    for name, tap in (('arena', machines[who][2]), ('players', machines[swarm][2])):
        f = open(f'{OUT}/stuck-{len(captured)}-{name}.txt', 'w'); f.write(f'# {who} port {room}, player port {port}: {line}\n'); f.flush()
        them.append(subprocess.Popen(['sudo', 'timeout', '45', 'tcpdump', '-nn', '-S', '-tt', '-l', '-i', names[tap], f'tcp port {port} and port {room} and host {machines[who][1]}'], stdout=f, stderr=subprocess.DEVNULL))
    captured.append((who, port))
swarm, pool = None, ThreadPoolExecutor(8); ended = None
while run.poll() is None:
    listed = [m for m in json.loads(vx('machine', 'list', '--label', 'amoeba.family=arena', '--json'))['machines']] if len(machines) < 17 else []
    new = [m for m in listed if m['id'] not in machines]
    def tried(m):
        try: return install(m)
        except (SystemExit, StopIteration, IndexError, KeyError): return None  # she does not run yet
    for got in filter(None, pool.map(tried, new)):
        machines[got[0]] = got[1:]; swarm = got[0] if got[1] == 'swarm' else swarm
    host.write(json.dumps([time.time(), links(), open('/proc/softnet_stat').read() if os.path.exists('/proc/softnet_stat') else open('/proc/net/softnet_stat').read(), open('/proc/stat').readline().split()[1:9]]) + '\n'); host.flush()
    if any('players are there' in l for l in said) or time.time() - began > 45:
        look = lambda m: (m, inside(m, 'cat', '/tmp/stuck', check=False).splitlines())
        found = [(l.split()[4], m, l) for m, ls in pool.map(look, [m for m in machines if m != swarm]) for l in ls if l and l[0] != 'a']
        if found: note(f'{len(found)} connections have been sent the same again four times or more')
        for _, m, l in sorted(found, reverse=True):
            if len(captured) < 3 and (m, int(l.split()[1].rsplit(':', 1)[1], 16)) not in captured: capture(m, l)
    if os.path.exists('/tmp/held') and ended is None: ended = time.time(); note('the run has its result')
    if ended and time.time() - ended > 25: break
    time.sleep(2)
note('collecting')
for m, (name, at, tap) in machines.items():
    open(f'{OUT}/{name}-{at}.txt', 'w').write(vx('machine', 'exec', m, '--', 'cat', '/tmp/lost.txt', check=False))
open(f'{OUT}/words.txt', 'w').write(vx('machine', 'exec', swarm, '--', 'sh', '-c', 'for f in /tmp/said*; do echo "== $f"; cat $f; done', check=False))
json.dump(machines, open(f'{OUT}/machines.json', 'w')); after = drops(); note("virtax's own drops, by map and reason:", {k: n - before.get(k, 0) for k, n in after.items() if n != before.get(k, 0)})
if os.path.exists('/tmp/held'): os.remove('/tmp/held')
sys.exit(run.wait())
