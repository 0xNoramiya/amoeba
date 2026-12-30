#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Shows from which address a UDP server in a daughter answers. The daughter's own address is on eth0, the family address
# on lo, and the caller asks at the family address. There are three servers: one bound to every address, one that
# answers from the address it was asked at (IP_PKTINFO), and one bound to the family address. Then the same with a
# routing rule for what they send from their ports.
#   sudo unshare --net --mount bash rig/udp-source.sh
set -eu
mount -t tmpfs none /run
mkdir /run/netns
ip netns add out
ip link set lo up
ip link add eth0 type veth peer name caller netns out
ip addr add 10.64.0.6/32 dev eth0
ip addr add 10.64.0.3/32 dev lo
ip link set eth0 up
ip route add default dev eth0
ip -n out addr add 10.64.0.9/32 dev caller
ip -n out link set caller up
ip -n out route add default dev caller
python3 -c '
import socket, struct, threading, time
PKTINFO = 8
def plain(where, port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind((where, port))
    while True: said, caller = s.recvfrom(100); s.sendto(said, caller)
def asked():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.IPPROTO_IP, PKTINFO, 1)
    s.bind(("", 5002))
    while True:
        said, more, _, caller = s.recvmsg(100, 100)
        at = struct.unpack("I4s4s", more[0][2])[2]
        s.sendmsg([said], [(socket.IPPROTO_IP, PKTINFO, struct.pack("I4s4s", 0, at, bytes(4)))], 0, caller)
for run, words in ((plain, ("", 5001)), (asked, ()), (plain, ("10.64.0.3", 5003))):
    threading.Thread(target=run, args=words, daemon=True).start()
time.sleep(60)' &
trap 'kill %1' EXIT
sleep 1
callers() {
	ip netns exec out python3 -c '
import socket
names = {
    5001: "bound to every address",
    5002: "answers from where it was asked",
    5003: "bound to the address of the family",
}
for port, name in names.items():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(1); s.sendto(b"hello", ("10.64.0.3", port))
    print(f"  {name}: asked at 10.64.0.3, answers from {s.recvfrom(100)[1][0]}")'
}
echo "as it is:"
callers
ip route add default dev eth0 src 10.64.0.3 table 99
ip rule add ipproto udp sport 5001-5003 lookup 99
echo "with a rule for these ports, whose route has the family's address as its own:"
callers
echo "anything else she says to the same caller: $(ip route get 10.64.0.9 | head -1)"
