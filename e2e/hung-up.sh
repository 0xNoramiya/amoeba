#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# hung-up.sh PORT...: until its input ends, counts the incoming SYN and RST packets from these ports, by their time to
# live. All packets of one server arrive with the same time to live. A reset with a different one was sent by a device
# on the path.
set -u
ports=$(printf ' or src port %s' "$@")
said=$(mktemp)
trap 'rm -f "$said"' EXIT
sudo tcpdump -i any -Q in -nlv "tcp and (${ports# or }) and tcp[tcpflags] & (tcp-syn|tcp-rst) != 0" \
	>"$said" 2>/dev/null &
cat >/dev/null
sudo kill $!
wait
awk '/ ttl / { for (i = 1; i < NF; i++) if ($i == "ttl") { ttl = $(i + 1); sub(",", "", ttl) } }
	/Flags \[/ {
		from = $1; sub(/.*\./, "", from); at = index($0, "[")
		what = substr($0, at + 1, 1) == "S" ? "answers" : "resets"
		many[from " " what " with a time to live of " ttl]++
	}
	END { for (it in many) print "from port", it ":", many[it] }' "$said" | sort
