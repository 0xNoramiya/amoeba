#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Downloads Caddy (Apache-2.0), the proxy that `e2e/pads.py pages` puts in front of Etherpad, into a directory outside
# this repository.
#   bash e2e/pads.sh [DIRECTORY]     (~/etherpad)
set -euo pipefail
to=${1:-$HOME/etherpad} caddy=2.11.9
mkdir -p "$to"
cd "$to"
name=caddy_${caddy}_linux_amd64.tar.gz from=https://github.com/caddyserver/caddy/releases/download/v$caddy
curl -fsSLO "$from/$name"
curl -fsSL "$from/caddy_${caddy}_checksums.txt" | grep " $name$" | sha512sum -c --quiet
tar xzf "$name" caddy
ls -la caddy
