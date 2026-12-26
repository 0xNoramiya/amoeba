#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# The guest service for e2e/unreachable.py: newborn, and beside it something that takes the memory of the process `wipes` out
# of newborn's reach, as the file /reach in the machine says. "unwritable" puts /dev/full in place of /proc/PID/mem,
# "unreadable" /dev/null, anything else takes them away again. What was done is written to /reached.
mknod /full c 1 7; mknod /null c 1 3
while :; do
	for p in /proc/[0-9]*; do
		[ "$(cat "$p/comm" 2> /dev/null)" = wipes ] || continue
		want=$(cat "$p/root/reach" 2> /dev/null); [ "$want" != "$(cat "$p/root/reached" 2> /dev/null)" ] || continue
		umount "$p/mem" 2> /dev/null
		case $want in unwritable) mount --bind /full "$p/mem" ;; unreadable) mount --bind /null "$p/mem" ;; esac && echo "$want" > "$p/root/reached"
	done
	sleep 0.1
done &
exec /newborn-itself "$@"
