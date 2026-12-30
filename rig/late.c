// SPDX-License-Identifier: Apache-2.0
// late LINK MS: delays every packet to the machine behind this tap by MS milliseconds, until this program ends. For
// kernels without netem. An eBPF program at the front of the tap redirects each packet into a pair of links, and this
// program holds it there. It then goes back to the tap with the daemon's mark, which every program lets through.
#include <arpa/inet.h>
#include <bpf/bpf.h>
#include <linux/bpf.h>
#include <linux/if_ether.h>
#include <linux/if_packet.h>
#include <net/if.h>
#include <poll.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include "../bpf/amoeba.h"
#define MOST 65536
static double now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}
// What a machine sends at once may be 64 KB, which is cut into packets only on its way out.
static struct {
	double due;
	int length;
	unsigned char *bytes;
} waiting[MOST];
static unsigned char heard[1 << 17];
int main(int count, char **words)
{
	if (count != 3)
		return 2;
	int tap = if_nametoindex(words[1]);
	double late = atof(words[2]) / 1000;
	char way[24], pair[256];
	if (!tap)
		return 1;
	snprintf(way, sizeof way, "late%d", tap);
	snprintf(pair, sizeof pair,
		 "ip link del %s 2>/dev/null; ip link add %s mtu 65535 type veth peer name %sr mtu 65535 && ip link "
		 "set %s up && ip link set %sr up",
		 way, way, way, way, way);
	if (system(pair))
		return 1;
	int in = if_nametoindex(way);
	snprintf(way, sizeof way, "late%dr", tap);
	int out = if_nametoindex(way);
	struct bpf_insn program[] = {
		{ .code = BPF_LDX | BPF_MEM | BPF_W,
		  .dst_reg = 2,
		  .src_reg = 1,
		  .off = offsetof(struct __sk_buff, mark) },
		{ .code = BPF_JMP32 | BPF_JEQ | BPF_K, .dst_reg = 2, .off = 4, .imm = MARK_DAEMON },
		{ .code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = 1, .imm = in },
		{ .code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = 2, .imm = 0 },
		{ .code = BPF_JMP | BPF_CALL, .imm = BPF_FUNC_redirect },
		{ .code = BPF_JMP | BPF_EXIT },
		{ .code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = 0, .imm = TCX_NEXT },
		{ .code = BPF_JMP | BPF_EXIT },
	};
	int it = bpf_prog_load(BPF_PROG_TYPE_SCHED_CLS, "late", "GPL", program, sizeof program / sizeof *program, 0);
	LIBBPF_OPTS(bpf_link_create_opts, front, .flags = BPF_F_BEFORE);
	int s = socket(AF_PACKET, SOCK_RAW, htons(ETH_P_ALL)), mark = MARK_DAEMON, one = 1;
	struct sockaddr_ll at = { .sll_family = AF_PACKET, .sll_protocol = htons(ETH_P_ALL), .sll_ifindex = out },
			   to = { .sll_family = AF_PACKET, .sll_ifindex = tap };
	setsockopt(s, SOL_SOCKET, SO_MARK, &mark, sizeof mark);
	// Before each packet comes a header with what is still to be done to it: a guest leaves its checksums to the
	// sending device.
	setsockopt(s, SOL_PACKET, PACKET_VNET_HDR, &one, sizeof one);
	if (it < 0 || bind(s, (void *)&at, sizeof at) || bpf_link_create(it, tap, BPF_TCX_EGRESS, &front) < 0) {
		perror("late");
		return 1;
	}
	printf("late\n");
	fflush(stdout);
	for (unsigned first = 0, next = 0; if_nametoindex(words[1]) == (unsigned)tap;) {
		struct pollfd p = { .fd = s, .events = next - first < MOST ? POLLIN : 0 };
		poll(&p, 1, 1);
		while (next - first < MOST) {
			struct sockaddr_ll from;
			socklen_t l = sizeof from;
			int r = recvfrom(s, heard, sizeof heard, MSG_DONTWAIT, (void *)&from, &l);
			if (r <= 0)
				break;
			if (from.sll_pkttype == PACKET_OUTGOING)
				continue;
			unsigned char *kept = malloc(r);
			if (!kept)
				return 1;
			waiting[next % MOST].bytes = memcpy(kept, heard, r);
			waiting[next % MOST].length = r;
			waiting[next++ % MOST].due = now() + late;
		}
		for (; first != next && waiting[first % MOST].due <= now(); first++)
			sendto(s, waiting[first % MOST].bytes, waiting[first % MOST].length, 0, (void *)&to, sizeof to),
				free(waiting[first % MOST].bytes);
	}
	snprintf(pair, sizeof pair, "ip link del late%d", tap);
	return system(pair) != 0; // this removes its other end too
}
