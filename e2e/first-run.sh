#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Prints the commands of "Run it" in the README, block by block, so that they can be run as they are written there:
#   bash <(bash e2e/first-run.sh 4 5)     blocks 4 and 5 in one shell
# The shell says each line as it reads it, but not the file with the API key.
set -eu
cd "$(dirname "$0")/.."
echo 'set -euv'
awk -v wanted=" $* " '/^## /{here = /^## Run it$/} !here{next} /^```sh$/{n++; on = index(wanted, " " n " "); next} /^```$/{on = 0} on && /^\. .*virtax\.env/{print "set +v"; print; print "set -v"; next} on' README.md
