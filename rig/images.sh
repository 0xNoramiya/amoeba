#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Builds the programs and the two small images the rig boots: a host and a guest.
# NEWBORN=PATH puts another newborn in the guest than the one in C, which stays the reference.
set -euo pipefail
cd "$(dirname "$0")/.."
INC=-I/usr/include/$(uname -m)-linux-gnu
clang -O2 -g -Wall -target bpf -mcpu=v3 $INC -Ibpf -c bpf/amoeba.bpf.c -o bpf/amoeba.bpf.o
clang -O2 -g -Wall -target bpf -mcpu=v3 $INC -c rig/standin.bpf.c -o rig/standin.bpf.o
for p in hostd late lossy; do gcc -O2 -static -o rig/$p rig/$p.c -lbpf -lelf -lz -lzstd 2>/dev/null; done
for p in server callers upstream bulk toobig layers find knock wipes asks flood ticks nth; do
	gcc -O2 -static -o rig/$p rig/$p.c
done
gcc -O2 -Wall -Wextra -static -o guest/newborn guest/newborn.c
out=rig/out
rm -rf $out/h $out/g # out/run belongs to root, and divide.py clears it
mkdir -p $out/{h,g}/{bin,proc,sys,dev,tmp}
for r in h g; do cp "$(command -v busybox)" $out/$r/bin/busybox; done
cp rig/hostd rig/callers rig/upstream rig/standin.bpf.o bpf/amoeba.bpf.o $out/h/
cp rig/server $out/g/
cp "${NEWBORN:-guest/newborn}" $out/g/newborn
common='#!/bin/busybox sh
/bin/busybox --install -s /bin
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev; mount -t bpf bpf /sys/fs/bpf 2>/dev/null
ulimit -n 65536; ip link set lo up'
cat >$out/h/init <<E
$common
sysctl -qw net.ipv4.conf.all.rp_filter=0 net.ipv4.conf.default.rp_filter=0
ip addr add 10.64.0.1/32 dev lo
for i in 0 1 2; do
  sysctl -qw net.ipv4.conf.eth\$i.rp_filter=0
  ip link set eth\$i address 02:00:0a:40:00:01; ip link set eth\$i up
  ip route add 10.64.0.\$((i+2))/32 dev eth\$i src 10.64.0.1
  arp -i eth\$i -s 10.64.0.\$((i+2)) 02:00:0a:40:00:0\$((i+2))
done
mkfifo /tmp/orders; (sleep 100000 > /tmp/orders &)
/hostd /standin.bpf.o /amoeba.bpf.o < /tmp/orders > /tmp/hostd.log 2>&1 &
/upstream > /tmp/upstream.log 2>&1 &
stty -echo < /dev/ttyS0; exec sh </dev/ttyS0 >/dev/ttyS0 2>&1
E
# The guest configures its network as virtax's init does: a /32, and the gateway on the link. It has no fixed ARP entry.
cat >$out/g/init <<E
$common
ip link set eth0 up; ip addr add 10.64.0.2/32 dev eth0
ip route add 10.64.0.1 dev eth0; ip route add default via 10.64.0.1 dev eth0
/server > /tmp/server.log 2>&1 &
stty -echo < /dev/ttyS0; exec sh </dev/ttyS0 >/dev/ttyS0 2>&1
E
chmod +x $out/{h,g}/init
for r in h g; do (cd $out/$r && find . | cpio -o -H newc 2>/dev/null | gzip -1) >$out/$r.cpio.gz; done
ls -la $out/*.gz
