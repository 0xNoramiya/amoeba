#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Takes the site off this server again, with its machines and the disk they are copied from. Its log stays in
# /var/lib/amoeba-site.
set -euo pipefail
sudo systemctl disable --now amoeba-site-door amoeba-site-programs amoeba-site 2>/dev/null || true
sudo rm -f /etc/systemd/system/amoeba-site.service /etc/systemd/system/amoeba-site-door.service \
	/etc/systemd/system/amoeba-site-programs.service
sudo rm -rf /opt/amoeba-site
sudo systemctl daemon-reload
sudo ip link del site0 2>/dev/null || true
. "${SITE_ENV:-$HOME/virtax-one/env}"
vx disk list --label amoeba.site=base --json |
	python3 -c 'import json, sys; [print(it["id"]) for it in json.load(sys.stdin)["disks"]]' |
	while read -r disk; do vx disk remove "$disk"; done
vx machine list
