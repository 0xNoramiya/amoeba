#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Has TLC visit every state of the model, once for each .cfg. The first comment of a .cfg after the licence states the
# expected result. Needs Java 11 or later.
set -eu
cd "$(dirname "$0")"
JAR=${TLA_JAR:-${XDG_CACHE_HOME:-$HOME/.cache}/amoeba/tla2tools-1.7.4.jar}
SUM=936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88
if [ ! -e "$JAR" ]; then
	mkdir -p "$(dirname "$JAR")"
	curl -fsSL -o "$JAR.part" https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar
	echo "$SUM  $JAR.part" | sha256sum -c --quiet
	mv "$JAR.part" "$JAR"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp Division.tla ./*.cfg "$work"
cd "$work"
failed=0
# The first line that is not the licence is the name of the case.
name() { grep -vm1 SPDX "$1.cfg" | cut -c4-; }
twice=$(for it in *.cfg; do name "${it%.cfg}"; done | sort | uniq -d)
if [ -n "$twice" ]; then
	echo "FAIL: several cases have the name \"$twice\""
	exit 1
fi
check() { # CONFIG EXPECTED
	java -XX:+UseParallelGC -cp "$JAR" tlc2.TLC -workers auto -config "$1.cfg" Division.tla >"$1.txt" 2>&1 || true
	if grep -q "$2" "$1.txt"; then said=pass; else
		said=FAIL
		failed=1
	fi
	echo "$said: $(name "$1") $(grep -o '[0-9]* distinct states found' "$1.txt" | tail -1)"
	if [ $said = FAIL ]; then
		cat "$1.txt"
	elif [ "$1" = NoGate ]; then
		sed -n '/^State 1:/,/^[0-9]* states generated/p' "$1.txt" >trace.txt
	fi
}
check Gate 'No error has been found'
check OnlyOut 'No error has been found'
check OnlyIn 'Invariant Believed is violated'
check NoGate 'Invariant Believed is violated'
if [ -n "${TRACE:-}" ]; then cat trace.txt; fi
exit $failed
