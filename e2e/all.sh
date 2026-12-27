#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Every test of a family against the virtax on this server. Those that need nothing but a family of their own run side
# by side. Those that load or fill the server, or kill or stop something on it, have it for themselves.
set -uo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp -d); trap 'rm -r "$out"' EXIT; bad=0
one() { echo "== $*"; python3 "e2e/$1.py" "${@:2}"; }
lane() { for test in "$@"; do one $test || return 1; done; }
lane "family newcomers" "family slow" > "$out/1" 2>&1 & first=$!
lane "family again" "family drain" "rooms split" > "$out/2" 2>&1 & second=$!
lane "divide plain" "divide gone" "divide removed" > "$out/3" 2>&1 & third=$!
wait $first || bad=1; wait $second || bad=1; wait $third || bad=1
# These take minutes, because a SYN cookie holds the minute it was made in.
if [ $bad = 0 ]; then
	lane "asked minutes" > "$out/4" 2>&1 & first=$!
	lane "asked words" "asked isolate" "one-port cold" "one-port again" "one-port two" > "$out/5" 2>&1 & second=$!
	lane "helped pinned" "helped dial" > "$out/6" 2>&1 & third=$!
	wait $first || bad=1; wait $second || bad=1; wait $third || bad=1
fi
cat "$out"/[1-6]; [ $bad = 0 ] || exit 1
lane "service" "family grow" "family watch" "rooms grow" "divide no-room" "state lost" "state kept" "divide killed" "divide stalled" "divide frozen" "rooms trouble" "asked grow" "asked flood" "asked trouble" "asked lossy" "asked hard" "asked before" "helped hooks" "helped captured" "helped slow" "helped moved" "postgres follow 2" "postgres clock" "postgres gone" "watched" "one_world trouble" "isolate" "alone" || exit 1
echo "all of them pass"
