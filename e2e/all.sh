#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Every test of a family against the virtax on this server. Those that need nothing but a family of their own run side
# by side. Those that load or fill the server, or kill or stop something on it, have it for themselves.
# One that fails stops none of the others. How each ended is at the end, and the whole has failed if one has. Beside it is
# how many processors the server's host kept to itself meanwhile (steal), on average.
set -uo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp -d); trap 'rm -r "$out"' EXIT
stolen() { awk '/^cpu /{print $9}' /proc/stat; }
one() {
	echo "== $*"; local since=$SECONDS before=$(stolen) code=0; python3 "e2e/$1.py" "${@:2}" || code=$?
	local took=$((SECONDS - since)); local missing=$(awk "BEGIN{printf \"%.2f\", ($(stolen) - $before) / $(getconf CLK_TCK) / ($took ? $took : 1)}")
	echo "$([ $code = 0 ] && echo pass || echo "FAIL, exit $code"), $took s, $missing of $(nproc) processors missing: $*" >> "$out/ended"
}
lane() { for test in "$@"; do one $test; done; }
# First those that need a disk that is fast, for it was measured just now, and it may not stay so.
lane "much" "disk fast" "disk slow" "disk sudden" "disk changes" "disk watch"
lane "family newcomers" "family slow" > "$out/1" 2>&1 &
lane "family again" "family drain" "rooms split" > "$out/2" 2>&1 &
lane "divide plain" "divide gone" "divide removed" > "$out/3" 2>&1 &
wait; cat "$out"/[1-3]
# These take minutes, because a SYN cookie holds the minute it was made in.
lane "asked minutes" > "$out/4" 2>&1 &
lane "asked words" "asked isolate" "one-port cold" "one-port again" "one-port two" > "$out/5" 2>&1 &
lane "helped pinned" "helped dial" > "$out/6" 2>&1 &
wait; cat "$out"/[4-6]
lane "service" "family grow" "family watch" "rooms grow" "divide no-room" "room" "room later" "state lost" "state kept" "divide killed" "divide stalled" "divide waits" "divide frozen" "address" "rooms trouble" "asked grow" "asked flood" "asked trouble" "asked lossy" "asked hard" "asked before" "asked turn" "asked late" "asked paused" "asked hibernated" "helped hooks" "helped captured" "helped slow" "helped moved" "postgres follow 2" "postgres clock" "postgres gone" "watched" "one_world trouble" "isolate" "alone"
echo; echo "== how each ended"; cat "$out/ended"; failed=$(grep -c ^FAIL "$out/ended")
[ "$failed" = 0 ] || { echo "$failed of $(wc -l < "$out/ended") failed"; exit 1; }
echo "all $(wc -l < "$out/ended") of them pass"
