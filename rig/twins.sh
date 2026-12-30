#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Builds the image that twins.py boots: an unmodified Node, already warm when the machine is copied.
set -euo pipefail
cd "$(dirname "$0")/.."
node=$(command -v node) || {
	echo "twins: no node here to copy"
	exit 1
}
gcc -O2 -static -o rig/wipes rig/wipes.c
gcc -O2 -static -o rig/reseed rig/reseed.c
gcc -O2 -static -o guest/newborn guest/newborn.c
o=rig/out/n
rm -rf $o
mkdir -p $o/{bin,proc,sys,dev,tmp,lib64,lib/x86_64-linux-gnu}
cp "$(command -v busybox)" $o/bin/busybox
cp -L "$node" $o/node
cp rig/wipes rig/reseed guest/newborn $o/
for l in $(ldd "$node" | awk '$2 == "=>" { print $3 }'); do cp -L "$l" $o/lib/x86_64-linux-gnu/; done
cp -L /lib64/ld-linux-x86-64.so.2 $o/lib64/
cat >$o/s.js <<'E'
const c = require('crypto'); c.randomUUID(); c.randomBytes(8);
require('net').createServer(s => {
  s.on('error', () => {}); s.end(c.randomBytes(16).toString('hex') + ' ' + c.randomUUID() + '\n');
}).listen(7001, '127.0.0.1', () => console.log('node', process.version, 'openssl', process.versions.openssl));
E
cat >$o/drain.js <<'E'
// Has a running Node draw its 128 cached UUIDs, through the inspector it opens on SIGUSR1, and closes it again.
// What it needs later it must take now: the console's require is gone once this returns, and a throw in the timer
// would end the program it was meant to help.
const pid = +process.argv[2]; process.kill(pid, 'SIGUSR1');
(async () => {
  let list;
  for (let i = 0; i < 100 && !list; i++) {
    try { list = await (await fetch('http://127.0.0.1:9229/json')).json(); }
    catch { await new Promise(r => setTimeout(r, 100)); }
  }
  const ws = new WebSocket(list[0].webSocketDebuggerUrl); await new Promise(r => ws.onopen = r);
  const expression = `{ const c = require("crypto"), i = require("inspector");
    for (let n = 0; n < 128; n++) c.randomUUID();
    setTimeout(() => i.close(), 50); "drained" }`;
  ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { includeCommandLineAPI: true, expression } }));
  const answer = await new Promise(r => ws.onmessage = m => r(m.data));
  console.log(JSON.parse(answer).result.result.value); ws.close();
})();
E
cat >$o/init <<'E'
#!/bin/busybox sh
/bin/busybox --install -s /bin
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev; ip link set lo up
/node /s.js > /tmp/node.log 2>&1 &
mkfifo /tmp/w; (sleep 100000 > /tmp/w &); /wipes < /tmp/w > /tmp/wipes.log &
echo > /tmp/w
stty -echo < /dev/ttyS0; exec sh </dev/ttyS0 >/dev/ttyS0 2>&1
E
chmod +x $o/init
(cd $o && find . | cpio -o -H newc 2>/dev/null | gzip -1) >rig/out/n.cpio.gz
ls -la rig/out/n.cpio.gz
