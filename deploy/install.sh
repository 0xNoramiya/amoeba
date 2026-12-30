#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Builds amoeba and runs it as a service on this worker. VIRTAX_API and VIRTAX_API_KEY must be set. With AMOEBA_DISH set
# to ADDRESS:PORT it also serves the dish there, a page that shows the families to anyone who can reach that address.
#   To undo it: sudo systemctl disable --now amoeba
#               sudo rm -rf /sys/fs/bpf/amoeba /run/amoeba /var/lib/amoeba /etc/amoeba \
#                 /etc/systemd/system/amoeba.service /usr/local/bin/amoeba
set -euo pipefail
cd "$(dirname "$0")/.."
: "${VIRTAX_API:?}" "${VIRTAX_API_KEY:?}"
# Not taken from the host module: when a new release brings no module, the one of an older release stays.
version=$(head -n 1 /var/lib/virtax/installed-server-version-worker 2>/dev/null || echo unknown)
[ "$version" = 0.1.27 ] || {
	echo "The worker's virtax here is $version. This Amoeba is tested with 0.1.27 only." \
		"For 0.1.24 take v0.4.1, for 0.1.23 take v0.3.0, for 0.1.21 v0.2.1" >&2
	exit 1
}
cargo build --release -p amoebad
sudo install -d -m 700 /etc/amoeba
printf 'VIRTAX_API=%s\nVIRTAX_API_KEY=%s\n%s' \
	"$VIRTAX_API" "$VIRTAX_API_KEY" "${AMOEBA_DISH:+AMOEBA_DISH=$AMOEBA_DISH$'\n'}" |
	sudo install -m 600 /dev/stdin /etc/amoeba/env
sudo install -m 755 "${CARGO_TARGET_DIR:-target}/release/amoeba" /usr/local/bin/.amoeba.new
sudo mv /usr/local/bin/.amoeba.new /usr/local/bin/amoeba
sudo install -m 644 deploy/amoeba.service /etc/systemd/system/amoeba.service
sudo systemctl daemon-reload
sudo systemctl enable -q amoeba
sudo systemctl restart amoeba
for _ in $(seq 100); do
	sudo amoeba family >/dev/null 2>&1 && exit 0
	sleep 0.1
done
sudo journalctl -u amoeba -n 20 --no-pager -o cat
exit 1
