#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Tests the minimum that Amoeba needs of real virtax: a busybox machine, a public port, a fork. Removes what it creates.
#   . ~/virtax-one/env; bash e2e/smoke.sh
set -euo pipefail
L=(--label amoeba.family=smoke)
t0=$(date +%s.%N)
say() { printf '%6.2fs  %s\n' "$(echo "$(date +%s.%N) - $t0" | bc)" "$*"; }
id() { jq -r '.id // .machine.id // .port.id'; }
# Everything this script creates carries the label, so removing what has the label removes everything.
ours() { vx "$1" list --label amoeba.family=smoke --json | jq -r ".${1}s[].id"; }
clean() {
	set +e
	{
		for p in $(ours port); do vx port release "$p"; done
		for m in $(ours machine); do
			vx machine stop --force --wait "$m"
			vx machine remove "$m"
		done
		for p in $(ours point); do vx point remove "$p"; done
		for d in $(ours disk); do vx disk remove "$d"; done
		for n in $(ours network); do vx network remove "$n"; done
	} >"$log" 2>&1
	say "left behind: $(ours machine | wc -l) machines, $(ours point | wc -l) points," \
		"$(ours disk | wc -l) disks, $(ours port | wc -l) ports"
	rm -f "$log"
}
log=$(mktemp)
trap clean EXIT
net=$(vx network create --name smoke "${L[@]}" --json | id)
say "network $net"
disk=$(vx disk from-image public.ecr.aws/docker/library/busybox:1.37 "${L[@]}" --json | id)
say "disk $disk"
vx disk wait "$disk" >/dev/null 2>&1 || true
m=$(vx machine create "$disk" --name smoke "${L[@]}" --net "eth0=$net" --json -- \
	sh -c 'mkdir -p /w; date > /w/index.html; echo $$ > /w/pid; exec httpd -f -p 8080 -h /w' | id)
say "machine $m asked for"
vx machine wait "$m" running >/dev/null 2>&1
say "running"
vx machine exec "$m" -- sh -c 'uname -r; cat /w/index.html; ip -4 addr show eth0 | grep inet'
port=$(vx port allocate ports tcp --port 30000 --to "$m:eth0:8080" "${L[@]}" --json | id)
say "port 30000 to it"
# The host cannot connect to its own public address, because the ingress node takes packets off the network card. A
# machine can, and goes through the ingress node like a caller from outside. It has to be on the same network
# (docs/virtax-notes.md).
cdisk=$(vx disk copy "$disk" "${L[@]}" --json | id)
vx disk wait "$cdisk" >/dev/null 2>&1
c=$(vx machine create "$cdisk" --name smoke-caller "${L[@]}" --net "eth0=$net" --json -- sleep 600 | id)
vx machine wait "$c" running >/dev/null 2>&1
said=$(vx machine exec "$c" -- wget -T 5 -qO- http://${VIRTAX_API%%:*}:30000/)
say "through the ingress node, from another machine: $said"
[ -n "$said" ]
point=$(vx machine capture "$m" --name smoke "${L[@]}" --json | id)
say "captured $point"
vx point wait "$point" >/dev/null 2>&1
say "point ready"
copy=$(vx disk copy "$(vx point get "$point" --json | jq -r '.. | .disk? // empty' | head -1)" "${L[@]}" --json | id)
vx disk wait "$copy" >/dev/null 2>&1
say "disk copied $copy"
f=$(vx machine create "$copy" --point "$point" --name smoke-fork "${L[@]}" --net "eth0=$net" --json | id)
vx machine wait "$f" running >/dev/null 2>&1
say "the fork $f runs"
vx machine exec "$f" -- sh -c 'cat /w/index.html; ip -4 addr show eth0 | grep inet; wget -qO- http://127.0.0.1:8080/'
say "RESULT smoke: pass"
