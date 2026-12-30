#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# call.sh [ADDRESS TALKING QUIET [SECONDS]]: the callers for e2e/outside.py, run on another computer. TALKING and QUIET
# are the public ports that lead to ports 30000 and 30002 of the server. 80 callers talk, 20 are silent until the end.
# Without an address they call a server on this computer, to check that the script itself works.
# call.sh ADDRESS TALKING QUIET rooms [SECONDS [PLAIN [FIRST LATER]]]: the callers for `e2e/outside.py rooms`. TALKING
# leads to the arena, where FIRST players arrive at once and LATER one after the other (default 320 and 740), and stay.
# QUIET leads to rig/asks, which gets 10 requests a second. PLAIN leads to another rig/asks, on the server itself, with
# neither a machine nor Amoeba in front. It gets as many requests, and shows what the network path alone does to them.
# The two get no more than 20 a second together: all connections from a GitHub runner through the raw port forward of
# our server shared 4096 ports, and more requests use them up.
set -u
cd "$(dirname "$0")/.."
address=${1:-127.0.0.1} talking=${2:-7000} quiet=${3:-7002} seconds=${4:-60}
[ "$seconds" = rooms ] &&
	rooms=1 seconds=${5:-370} plain=${6:-} first_players=${7:-320} later_players=${8:-740} ||
	rooms=
said=$(mktemp -d)
trap 'rm -rf "$said"; kill $(jobs -p) 2> /dev/null' EXIT
for p in callers server; do gcc -O2 -static -o rig/$p rig/$p.c || exit 1; done

# A network that terminates TCP itself answers for every address. The connections that move are then not the callers'.
opens() { timeout 10 bash -c ": < /dev/tcp/$1/$2" 2>/dev/null; }
opens github.com 443 || {
	echo 'FAIL: this network lets nobody out'
	exit 1
}
opens 192.0.2.1 4242
how=$?
[ $how != 0 ] || {
	echo 'FAIL: 192.0.2.1:4242 answers, an address nobody has: this network ends TCP itself'
	exit 1
}
echo "pass: 192.0.2.1:4242, an address nobody has, does not answer" \
	"($([ $how = 124 ] && echo 'nothing in 10 s' || echo 'refused'))"

if [ -n "$rooms" ]; then
	cargo build -q --release -p swarm || exit 1
	swarm=${CARGO_TARGET_DIR:-target}/release/swarm
	if [ -z "${1:-}" ]; then
		echo 'no address given: the arena is on this computer'
		plain=$((quiet + 2))
		gcc -O2 -static -o rig/asks rig/asks.c || exit 1
		node demo/arena/arena.js "$talking" 1 >/dev/null &
		rig/asks "$quiet" "$plain" >/dev/null &
		sleep 1
	fi
	sleep 20 | bash e2e/first-seq.sh "$talking" "$quiet" >"$said/first" &
	first=$!
	sleep "$seconds" | bash e2e/hung-up.sh "$talking" "$quiet" >"$said/ends" &
	ends=$!
	sleep 3
	play() { timeout $((seconds + 90)) "$swarm" "$address:$talking" --rooms 16 --by-name "$@"; }
	# The last of the LATER players arrives after $seconds, and all players stay for half a minute more.
	began=$(date +%s)
	play --players "$first_players" --seconds $((seconds + 50)) >"$said/early" &
	a=$!
	play --players "$later_players" --ramp "$(jq -n "$later_players / $seconds")" --seconds 45 >"$said/late" &
	b=$!
	ask() { node e2e/words.mjs "$address" "$1" steady 10 "$seconds"; }
	ask "$quiet" >"$said/steady" &
	c=$!
	{ [ -z "$plain" ] || ask "$plain"; } >"$said/plain" &
	d=$!
	wait $a $b $c $d $first $ends
	for one in early late; do
		echo "$one: $(tail -1 "$said/$one")"
		jq -rs --argjson began "$began" '
			[.[:-1][] | select(.silence > 0)] | sort_by(-.silence)[:8] | sort_by(.second)
			| map("\(.second + $began | strftime("%T")) \(.silence)")
			| "  the seconds in which somebody had heard nothing for the longest, UTC, and how many ms: "
				+ join(", ")
			' "$said/$one"
	done
	echo "steady: $(cat "$said/steady")"
	echo "plain, by the same way: $(cat "$said/plain")"
	cat "$said/first" "$said/ends"
	well() {
		tail -1 "$said/$1" | jq -e ".players == $2 and .lost == 0 and .wrong == 0 and .apart == 0" >/dev/null
	}
	well early "$first_players" && well late "$later_players" &&
		jq -e '.calls > 0 and .served == .calls' "$said/steady" >/dev/null || {
		echo 'FAIL: not all callers are well'
		exit 1
	}
	echo pass
	exit
fi

[ -n "${1:-}" ] || {
	echo 'no address given: the server is on this computer'
	rig/server - >/dev/null &
	sleep 1
}
sleep "$seconds" | bash e2e/first-seq.sh "$talking" "$quiet" >"$said/first" &
first=$!
sleep 3
rig/callers 80 0 "$seconds" "$address" "$talking" >"$said/talking" &
a=$!
rig/callers 0 20 "$seconds" "$address" $((quiet - 2)) >"$said/quiet" &
b=$! # silent callers dial the given port plus two
wait $a $b $first
cat "$said/talking" "$said/quiet" "$said/first"
[ "$(cat "$said/talking" "$said/quiet" | grep -c 'FINAL .* lost=0 hung=0 wrong=0 quiet_unanswered=0 ')" = 2 ] || {
	echo 'FAIL: not all callers are well'
	exit 1
}
echo pass
