#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Runs every test against the virtax on this server. Tests that need nothing but a family of their own run side by side.
# Tests that load or fill the server, or kill or stop something on it, run alone. So does every test that waits for a
# step in the daemon's log (at_the_gate in lab.py): the log does not say to which division a step belongs.
# A failed test does not stop the others. The results are listed at the end, and this script fails if one test has
# failed, or has ended with 77, which means that it could not test what it is for. Each result shows how many processors
# the server's host withheld during the test (steal), on average.
set -uo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp -d)
trap 'rm -r "$out"' EXIT
stolen() { awk '/^cpu /{print $9}' /proc/stat; }
one() {
	echo "== $*"
	local since=$SECONDS before=$(stolen) code=0
	python3 "e2e/$1.py" "${@:2}" || code=$?
	local took=$((SECONDS - since))
	local missing=$(awk "BEGIN{printf \"%.2f\", ($(stolen) - $before) / $(getconf CLK_TCK) / ($took ? $took : 1)}")
	local how="FAIL, exit $code"
	[ $code != 0 ] || how=pass
	[ $code != 77 ] || how="not tested"
	echo "$how, $took s, $missing of $(nproc) processors missing: $*" >>"$out/ended"
}
lane() { for test in "$@"; do one $test; done; }
# The tests that need a fast disk come first: its speed has just been measured, and may not stay the same.
lane "much" "disk fast" "disk slow" "disk sudden" "disk changes" "disk watch"
lane "family newcomers" "family slow" >"$out/1" 2>&1 &
lane "family again" "family drain" "rooms split" >"$out/2" 2>&1 &
lane "divide plain" "divide gone" >"$out/3" 2>&1 &
wait
cat "$out"/[1-3]
# These take minutes, because a SYN cookie contains the minute in which it was made.
lane "asked minutes" >"$out/4" 2>&1 &
lane "asked words" "asked isolate" "one-port cold" "one-port again" "one-port two" >"$out/5" 2>&1 &
lane "helped pinned" "helped dial" >"$out/6" 2>&1 &
wait
cat "$out"/[4-6]
lane "service" "family grow" "family watch" "rooms grow" "divide no-room" "room" "room later" \
	"state lost" "state kept" "state died" \
	"deaths daemon 3 60" "deaths command 5 100" "deaths daughter 90 40" "deaths both 90 40" "deaths late 90 40" \
	"broken shut" "broken shut some" "broken deaf" "broken often" \
	"divide removed" "divide killed" "divide stalled" "divide waits" "divide frozen" "address" "rooms trouble" \
	"asked grow" "asked flood" "asked trouble" "asked lossy" "asked hard" "asked before" "asked turn" "asked late" \
	"asked paused" "asked hibernated" \
	"helped hooks" "helped captured" "helped slow" "helped moved" \
	"postgres follow 2" "postgres clock" "postgres gone" "watched" "one_world trouble" "isolate" "alone"
echo
echo "== how each ended"
cat "$out/ended"
failed=$(grep -c ^FAIL "$out/ended")
untested=$(grep -c "^not tested" "$out/ended")
[ "$failed $untested" = "0 0" ] || {
	echo "$failed of $(wc -l <"$out/ended") failed, $untested not tested"
	exit 1
}
echo "all $(wc -l <"$out/ended") of them pass"
