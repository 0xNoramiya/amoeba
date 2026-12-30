#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Turns a runner of GitHub Actions into the server that "Run it" in the README asks for, then installs virtax, the tools
# and our guest service with the README's own commands. Only for a runner, or another server that nobody else needs: it
# stops Docker, deletes tool collections, and lets this user log in to the server itself over SSH.
#   bash e2e/runner.sh
set -euo pipefail
cd "$(dirname "$0")/.."
[ "${GITHUB_ACTIONS:-}" = true ] || {
	echo "This is not a runner of GitHub Actions" >&2
	exit 1
}
say() { printf '\n== %s\n' "$*"; }

say "The server: $(nproc) processors, $(free -g | awk '/^Mem/{print $2}') GiB, Linux $(uname -r)"
sudo test -c /dev/kvm || {
	echo "This runner has no /dev/kvm, so it can start no virtual machine" >&2
	exit 1
}

say "Room on the disk"
free() { df --output=avail -BG "$1" | tail -1 | tr -dc 0-9; }
# Some runners have a second, empty disk.
if mountpoint -q /mnt && [ "$(free /mnt)" -ge 60 ]; then
	sudo mkdir -p /mnt/virtax /var/lib/virtax
	sudo mount --bind /mnt/virtax /var/lib/virtax
else
	sudo mkdir -p /var/lib/virtax
	sudo rm -rf /usr/local/lib/android /usr/share/dotnet /opt/ghc /usr/local/.ghcup /usr/share/swift \
		/opt/hostedtoolcache/CodeQL
fi
df -h / /var/lib/virtax

say "Nothing in the way of the machines' packets"
sudo systemctl stop docker.socket docker || true
sudo iptables -P FORWARD ACCEPT

say "SSH from this server to itself, as virtax's installer works over SSH"
mkdir -p -m 700 ~/.ssh
[ -f ~/.ssh/id_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -f ~/.ssh/id_ed25519
cat ~/.ssh/id_ed25519.pub >>~/.ssh/authorized_keys
printf 'Host 127.0.0.1\n\tStrictHostKeyChecking accept-new\n' >>~/.ssh/config
chmod 600 ~/.ssh/authorized_keys ~/.ssh/config
chmod go-w ~
sudo mkdir -p /run/sshd
sudo systemctl start ssh
ssh -o BatchMode=yes "$USER@127.0.0.1" sudo -n true

say "Blocks 1 to 3 of \"Run it\" in the README, word for word"
# The repository is cloned from the copy that this run has checked out, so that it is the same commit.
git config --global "url.$PWD.insteadOf" https://github.com/0xNoramiya/amoeba
git config --global --add safe.directory '*'
all=$(mktemp)
{
	bash e2e/first-run.sh 1 | sed "s/^SERVER=.*/SERVER=$USER@127.0.0.1/"
	echo "bash <(bash $PWD/e2e/first-run.sh 2) < /dev/null"
	bash e2e/first-run.sh 3
} >"$all"
bash "$all"
