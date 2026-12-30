#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# The guest service for e2e/unreachable.py: newborn, with a loop beside it that makes the memory of the process `wipes`
# inaccessible to newborn, as the file /reach in the machine demands. "unwritable" mounts /dev/full over /proc/PID/mem,
# "unreadable" mounts /dev/null, anything else removes the mount. The loop then writes to /reached what it did.
# For the tests called "silent": while a file /silence exists in the machine, newborn is stopped and answers nothing.
# /silenced exists as long as it is stopped. A program in the machine cannot do this itself: it does not see newborn.
silent=
while :; do
	quiet=
	for p in /proc/[0-9]*; do [ -e "$p/root/silence" ] && quiet=$p; done
	# $$ is newborn's process id, because the last line replaces this shell with newborn.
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
# virtax starts a guest service with the machine's root file system, and mounts the service's image at this path.
exec /virtax/services/amoeba/newborn-itself "$@"
