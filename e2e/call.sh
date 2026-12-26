#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# call.sh [ADDRESS TALKING QUIET [SECONDS]]: the callers of e2e/outside.py, on another computer. TALKING and QUIET are the
# public ports that lead to ports 30000 and 30002 of the server. 80 callers talk, and 20 say nothing until the end.
# Without an address they call a server on this computer, to see that all of this works.
set -u; cd "$(dirname "$0")/.."
address=${1:-127.0.0.1} talking=${2:-7000} quiet=${3:-7002} seconds=${4:-60}; said=$(mktemp -d); trap 'rm -rf "$said"; kill $(jobs -p) 2> /dev/null' EXIT
for p in callers server; do gcc -O2 -static -o rig/$p rig/$p.c || exit 1; done

# A network that ends TCP itself answers for everybody, and then it is not our callers' connections that move.
opens() { timeout 10 bash -c ": < /dev/tcp/$1/$2" 2> /dev/null; }
opens github.com 443 || { echo 'FAIL: this network lets nobody out'; exit 1; }
opens 192.0.2.1 4242; how=$?
[ $how != 0 ] || { echo 'FAIL: 192.0.2.1:4242 answers, an address nobody has: this network ends TCP itself'; exit 1; }
echo "pass: 192.0.2.1:4242, an address nobody has, does not answer ($([ $how = 124 ] && echo 'nothing in 10 s' || echo 'refused'))"

[ -n "${1:-}" ] || { echo 'no address given: the server is on this computer'; rig/server - > /dev/null & sleep 1; }
sleep "$seconds" | bash e2e/first-seq.sh "$talking" "$quiet" > "$said/first" & first=$!
sleep 3
rig/callers 80 0 "$seconds" "$address" "$talking" > "$said/talking" & a=$!
rig/callers 0 20 "$seconds" "$address" $((quiet - 2)) > "$said/quiet" & b=$!  # they call two above the port they are given
wait $a $b $first; cat "$said/talking" "$said/quiet" "$said/first"
[ "$(cat "$said/talking" "$said/quiet" | grep -c 'FINAL .* lost=0 hung=0 wrong=0 quiet_unanswered=0 ')" = 2 ] || { echo 'FAIL: not all callers are well'; exit 1; }
echo pass
