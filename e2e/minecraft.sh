#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Downloads what e2e/minecraft.py needs into a directory outside this repository: the original Minecraft server from
# Mojang, a library for bots (mineflayer, MIT) and mc-router (MIT), which forwards players by the host name they dialed.
# We may not redistribute Minecraft. Each user has to download it and accept its licence: https://aka.ms/MinecraftEULA
#   I_ACCEPT_THE_MINECRAFT_EULA=yes bash e2e/minecraft.sh [DIRECTORY [VERSION]]     (~/minecraft, 26.1)
set -euo pipefail
to=${1:-$HOME/minecraft} version=${2:-26.1} router=1.58.8 mineflayer=4.39.1
[ "${I_ACCEPT_THE_MINECRAFT_EULA:-}" = yes ] || {
	echo "read https://aka.ms/MinecraftEULA, and say I_ACCEPT_THE_MINECRAFT_EULA=yes if you accept it" >&2
	exit 1
}
mkdir -p "$to"
cd "$to"
of=$(curl -fsS https://piston-meta.mojang.com/mc/game/version_manifest_v2.json |
	jq -er --arg v "$version" '.versions[] | select(.id == $v) | .url')
read -r url sha1 < <(curl -fsS "$of" | jq -er '.downloads.server | "\(.url) \(.sha1)"')
echo "$sha1  server.jar" | sha1sum -c --quiet 2>/dev/null || {
	curl -fsS -o server.jar "$url"
	echo "$sha1  server.jar" | sha1sum -c --quiet
}
name=mc-router_${router}_linux_amd64.tar.gz from=https://github.com/itzg/mc-router/releases/download/v$router
curl -fsSL -O "$from/$name"
curl -fsSL "$from/mc-router_${router}_checksums.txt" | grep " $name$" | sha256sum -c --quiet
tar xzf "$name" mc-router
[ -e bots.tgz ] || {
	mkdir -p bots
	(
		cd bots
		npm init -y >/dev/null
		npm install --ignore-scripts --no-audit --no-fund --silent mineflayer@$mineflayer
	)
	rm -rf bots/node_modules/minecraft-data/minecraft-data/data/bedrock/[0-9]*
	tar czf bots.tgz bots
}
echo "$version" >version
ls -la server.jar mc-router bots.tgz
