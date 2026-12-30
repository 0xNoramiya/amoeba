#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# The guest service for e2e/unreachable.py: newborn, and beside it something that takes the memory of the process
# `wipes` out of newborn's reach, as the file /reach in the machine says. "unwritable" puts /dev/full in place of
# /proc/PID/mem, "unreadable" /dev/null, anything else takes them away again. What was done is written to /reached.
# And for the tests called "silent": while there is a file /silence in the machine newborn is stopped, and answers
# nobody.
# /silenced is there as long as that is so. A program cannot do that itself: it does not see newborn.
silent=
while :; do
	quiet=
	for p in /proc/[0-9]*; do [ -e "$p/root/silence" ] && quiet=$p; done
	# This shell's own number is newborn's: see the last line.
	if [ -n "$quiet" ] && [ -z "$silent" ]; then
		kill -STOP $$
		: >"$quiet/root/silenced"
		silent=1
	fi
	if [ -z "$quiet" ] && [ -n "$silent" ]; then
		kill -CONT $$
		rm -f /proc/[0-9]*/root/silenced
		silent=
	fi
	for p in /proc/[0-9]*; do
		[ "$(cat "$p/comm" 2>/dev/null)" = wipes ] || continue
		want=$(cat "$p/root/reach" 2>/dev/null)
		[ "$want" != "$(cat "$p/root/reached" 2>/dev/null)" ] || continue
		umount "$p/mem" 2>/dev/null
		case $want in
		unwritable) mount --bind /dev/full "$p/mem" ;;
		unreadable) mount --bind /dev/null "$p/mem" ;;
		esac && echo "$want" >"$p/root/reached"
	done
	sleep 0.1
done &
# virtax starts a guest service in the machine's own files, and has the image here.
exec /virtax/services/amoeba/newborn-itself "$@"
