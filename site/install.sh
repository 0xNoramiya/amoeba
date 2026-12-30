#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Puts the site on this server: bash site/install.sh. It needs virtax and Amoeba installed, a boxd machine, and node.
# Run it again after a change. Everybody who plays at that moment is cut off.
# `bash site/install.sh old` brings the page back that was there before the one in front/.
set -euo pipefail
cd "$(dirname "$0")"
page=${1:-front}
[ "$page" = front ] || [ "$page" = old ] || { echo "usage: install.sh [old]" >&2; exit 1; }
[ "$(id -u)" != 0 ] || { echo "run it as the user who has virtax's key, not as root" >&2; exit 1; }
keys=${SITE_ENV:-$HOME/virtax-one/env}
[ -r "$keys" ] || { echo "no file with virtax's key at $keys" >&2; exit 1; }
sudo systemctl stop amoeba-site-door amoeba-site-programs amoeba-site 2>/dev/null || true
sudo rm -rf /opt/amoeba-site/front
sudo install -d /opt/amoeba-site/fonts /opt/amoeba-site/front/fonts
sudo install -m 755 "$(readlink -f "$(command -v node)")" /opt/amoeba-site/node
sudo install -m 644 cell.mjs world.mjs socket.mjs web.mjs page.mjs page.html rules.mjs keeper.mjs door.mjs programs.mjs /opt/amoeba-site/
sudo install -m 644 fonts/* /opt/amoeba-site/fonts/
sudo install -m 644 front/*.* /opt/amoeba-site/front/
sudo install -m 644 front/fonts/* /opt/amoeba-site/front/fonts/

# What talks to the world, or only to the machines, is a user of its own that exists while it runs and may do nothing.
harmless='DynamicUser=yes
NoNewPrivileges=yes
CapabilityBoundingSet=
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectProc=invisible
ProcSubset=pid
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictAddressFamilies=AF_INET
RestrictNamespaces=yes
RestrictSUIDSGID=yes
LockPersonality=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallFilter=~@privileged @resources
SystemCallErrorNumber=EPERM
InaccessiblePaths=-/run/amoeba -/run/virtax -/var/run/docker.sock
MemoryMax=300M
TasksMax=40
CPUQuota=100%
Restart=always
RestartSec=1'

sudo tee /etc/systemd/system/amoeba-site.service >/dev/null <<UNIT
# SPDX-License-Identifier: Apache-2.0
[Unit]
Description=Amoeba's site: the keeper, which makes, divides and removes the machines
StartLimitIntervalSec=0
[Service]
User=$(id -un)
Environment=NODE_ENV=production SITE_PAGE=$page SITE_WHOLE_DAY=${SITE_WHOLE_DAY:-}
ExecStart=/bin/bash -c '. $keys; exec /opt/amoeba-site/node /opt/amoeba-site/keeper.mjs'
RuntimeDirectory=amoeba-site
RuntimeDirectoryPreserve=yes
StateDirectory=amoeba-site
KillMode=mixed
TimeoutStopSec=60
Restart=always
RestartSec=2
[Install]
WantedBy=multi-user.target
UNIT
sudo tee /etc/systemd/system/amoeba-site-door.service >/dev/null <<UNIT
# SPDX-License-Identifier: Apache-2.0
[Unit]
Description=Amoeba's site: the page while there is no machine
[Service]
Environment=SITE_PAGE=$page
ExecStart=/opt/amoeba-site/node /opt/amoeba-site/door.mjs 30000
RuntimeDirectory=amoeba-site-door
$harmless
[Install]
WantedBy=multi-user.target
UNIT
# The programs call from an address that nobody outside can have, and that comes before all of theirs (world.mjs).
sudo tee /etc/systemd/system/amoeba-site-programs.service >/dev/null <<UNIT
# SPDX-License-Identifier: Apache-2.0
[Unit]
Description=Amoeba's site: the programs that play along
[Service]
ExecStartPre=+/bin/sh -c 'ip link show site0 >/dev/null 2>&1 || ip link add site0 type dummy; ip addr replace 10.9.9.9/32 dev site0; ip link set site0 up'
ExecStart=/opt/amoeba-site/node /opt/amoeba-site/programs.mjs /run/amoeba-site/programs.json 10.9.9.9
IPAddressDeny=any
IPAddressAllow=10.64.0.0/10
IPAddressAllow=10.9.9.9
$harmless
[Install]
WantedBy=multi-user.target
UNIT
sudo systemctl daemon-reload
sudo systemctl enable --quiet amoeba-site amoeba-site-door amoeba-site-programs
sudo systemctl start amoeba-site amoeba-site-door amoeba-site-programs
systemctl --no-pager --lines=0 status amoeba-site amoeba-site-door amoeba-site-programs | grep -E 'service|Active'
