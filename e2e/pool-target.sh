#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Run on a server: sets up a pool for virtax that other servers can reach too, an NVMe namespace over TCP, backed by a
# file on this server's disk. The kernels of boxd's machines have no NVMe target, so this uses SPDK's, a user-space
# program. It keeps one processor busy all the time. The pool depends on one server and one disk: use it for tests, not
# to keep data.
#   pool-target.sh ADDRESS [GIB]     prints what cluster.toml needs
# SPDK v25.09 is expected built in ~/spdk:
#   sudo scripts/pkgdep.sh; sudo apt-get install meson ninja-build python3-pyelftools
#   ./configure --disable-tests --disable-unit-tests --without-vhost --without-crypto --without-vfio-user
#   make -j$(nproc)
set -euo pipefail
address=$1 size=${2:-70} core=$(($(nproc) - 1))
spdk=$HOME/spdk
nqn=nqn.2026-12.example:amoeba-pool nguid=a0eba000000040008000000000000001
[ -x "$spdk/build/bin/nvmf_tgt" ] || {
	echo "no SPDK in $spdk" >&2
	exit 1
}
sudo mkdir -p /srv/amoeba-pool
[ -e /srv/amoeba-pool/pool.img ] || sudo truncate -s "${size}G" /srv/amoeba-pool/pool.img
sudo tee /srv/amoeba-pool/target.json >/dev/null <<J
{"subsystems": [
 {"subsystem": "bdev", "config": [
  {"method": "bdev_aio_create", "params": {
    "name": "pool", "filename": "/srv/amoeba-pool/pool.img", "block_size": 4096}}]},
 {"subsystem": "nvmf", "config": [
  {"method": "nvmf_create_transport", "params": {"trtype": "TCP"}},
  {"method": "nvmf_create_subsystem", "params": {"nqn": "$nqn", "allow_any_host": true, "serial_number": "AMOEBA1"}},
  {"method": "nvmf_subsystem_add_ns", "params": {
    "nqn": "$nqn", "namespace": {"bdev_name": "pool", "nsid": 1, "nguid": "${nguid^^}"}}},
  {"method": "nvmf_subsystem_add_listener", "params": {
    "nqn": "$nqn",
    "listen_address": {"trtype": "TCP", "adrfam": "IPv4", "traddr": "$address", "trsvcid": "4420"}}}]}]}
J
sudo tee /etc/systemd/system/amoeba-pool.service >/dev/null <<U
[Unit]
Description=A pool for virtax over the network, to try things out
Before=virtax-storage.service
[Service]
ExecStartPre=/bin/sh -c 'echo 1024 > /proc/sys/vm/nr_hugepages'
ExecStart=$spdk/build/bin/nvmf_tgt -m [$core] -s 1024 -c /srv/amoeba-pool/target.json
Restart=on-failure
LimitMEMLOCK=infinity
[Install]
WantedBy=multi-user.target
U
sudo systemctl daemon-reload
sudo systemctl enable -q amoeba-pool
sudo systemctl restart amoeba-pool
for _ in $(seq 100); do
	ss -tln | grep -q "$address:4420 " && break
	sleep 0.1
done
ss -tln | grep -q "$address:4420 " || {
	sudo journalctl -u amoeba-pool -n 20 --no-pager >&2
	exit 1
}
cat <<T
[worker.storage.target]
paths = ["$address:4420"]
subsystem = "$nqn"
host_nqn = "nqn.2014-08.example:$(hostname)"
host_id = "$(cat /proc/sys/kernel/random/uuid)"

[worker.storage.pools.shared]
nguid = "$nguid"
T
