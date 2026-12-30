#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# first-seq.sh PORT PORT: prints the initial sequence numbers of callers and server for the connections at these two
# ports, as this computer sees them, until its input ends. Run it at both ends of a path and compare: a device in
# between that terminates TCP uses initial sequence numbers of its own. It prints no address and keeps no packet.
seen=$(mktemp)
trap 'rm -f "$seen"' EXIT
sudo tcpdump -l -n -i any "tcp[tcpflags] & tcp-syn != 0 and (port $1 or port $2)" >"$seen" 2>/dev/null &
cat >/dev/null
sudo kill $!
wait
begun() { sed -nE "s/.* Flags \[$1\], seq ([0-9]+),.*/\1/p" "$seen" | sort -nu; }
echo "the callers begin at" $(begun 'S[EW]*')
echo "the server begins at" $(begun 'S\.E?')
