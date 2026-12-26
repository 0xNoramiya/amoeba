#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Puts newborn as an image in a small registry on this server and prints its name for cluster.toml.
# The registry (crane from go-containerregistry) listens on the address virtax's single node has for itself, which
# nothing outside this server can reach. It keeps manifests in memory: run this again after it restarts.
# UNREACHABLE=1 makes the image e2e/unreachable.py needs instead.
#   Undo: sudo systemctl stop amoeba-registry
set -euo pipefail
cd "$(dirname "$0")/.."
crane=${CRANE:-$HOME/tools/crane}; at=${REGISTRY:-10.255.255.249:5000}; program=target/x86_64-unknown-linux-musl/release/newborn
[ -x "$crane" ] || GOBIN=$(dirname "$crane") CGO_ENABLED=0 go install github.com/google/go-containerregistry/cmd/crane@v0.20.2
cargo build -q --release --target x86_64-unknown-linux-musl -p newborn
if ! systemctl is-active -q amoeba-registry; then
	sudo systemd-run -q --unit amoeba-registry --uid "$(id -u)" "$crane" registry serve --address "$at" --disk "$(mktemp -d)"
	for _ in $(seq 50); do curl -sf "http://$at/v2/" > /dev/null && break; sleep 0.1; done
fi
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir "$work/root"; cp "$program" "$work/root/newborn"; base=() kind=
if [ -n "${UNREACHABLE:-}" ]; then
	mv "$work/root/newborn" "$work/root/newborn-itself"; install -m 755 e2e/unreachable.sh "$work/root/newborn"; base=(-b docker.io/library/busybox:1.37) kind=-unreachable
fi
tar -C "$work/root" --sort=name --mtime=@0 --owner=0 --group=0 -cf "$work/newborn.tar" .
tag=$(sha256sum "$program" | cut -c1-12)$kind; name=$at/amoeba/newborn:$tag
"$crane" append --insecure "${base[@]}" -f "$work/newborn.tar" -t "$name" > /dev/null 2>&1
"$crane" mutate --insecure "$name" --entrypoint=/newborn > /dev/null 2>&1
echo "$name@$("$crane" digest --insecure "$name")"
