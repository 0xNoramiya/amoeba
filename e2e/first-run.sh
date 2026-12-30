#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Prints the given command blocks of the section "Run it" in the README, so that they can be run exactly as written:
#   bash <(bash e2e/first-run.sh 4 5)     blocks 4 and 5 in one shell
# The shell prints each line as it reads it (set -v), except for the file with the API key.
set -eu
cd "$(dirname "$0")/.."
echo 'set -euv'
awk -v wanted=" $* " '
	/^## / { here = /^## Run it$/ }
	!here { next }
	/^```sh$/ { n++; on = index(wanted, " " n " "); next }
	/^```$/ { on = 0 }
	on && /^\. .*virtax\.env/ { print "set +v"; print; print "set -v"; next }
	on
' README.md
