// SPDX-License-Identifier: Apache-2.0
// hostd STANDIN.o|- AMOEBA.o: Amoeba's host side for use by hand. It loads the eBPF programs, takes orders on stdin,
// and resets every stray the programs report. The rig drives it, and it can also be used on a real worker. In the
// product this is done in Rust.
//
//   hostd STANDIN.o AMOEBA.o    in the rig: the stand-in is attached last at each tap, as virtax's own program is
//   hostd - AMOEBA.o            on a virtax worker, where virtax's own program is already attached
//
//   tap TAP OWN                               attach the stand-in to a tap (rig only)
//   member TAP OWN DOOR FAMILY                add a machine to a family; the first machine is its own door
//   gate|own|free TAP IP:PORT:LOCALPORT AT    a caller's connection: shut its gate, give it to a member, or forget it
//   provoke TAP IP:PORT:LOCALPORT AT          make a silent copy send a packet, so that it can be reset
//   newcomers TAP DOOR                        newcomers on ports 7000 to 7003 go to this member
//   stat                                      print the counters
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <poll.h>
#include <errno.h>
#include <net/if.h>
#include <arpa/inet.h>
#include <sys/socket.h>
#include <linux/if_packet.h>
#include <linux/if_ether.h>
#include <linux/ip.h>
#include <linux/tcp.h>
#include <bpf/libbpf.h>
#include <bpf/bpf.h>
#include "../bpf/amoeba.h"
static struct bpf_object *ours, *theirs;
static int members, owners, resets_sent, provoked, packet;
static int map(struct bpf_object *o, const char *n)
{
	return bpf_object__find_map_fd_by_name(o, n);
}
static __u16 sum(const void *p, int l)
{
	const __u8 *b = p;
	__u32 s = 0;
	for (int i = 0; i + 1 < l; i += 2)
		s += b[i] << 8 | b[i + 1];
	while (s >> 16)
		s = (s & 0xffff) + (s >> 16);
	return htons(~s & 0xffff);
}
// Sends one bare segment as if from a caller, straight into the tap of a member.
static void say(__u32 tap, const struct flow *f, __u32 seq, int rst)
{
	struct member m;
	if (bpf_map_lookup_elem(members, &tap, &m))
		return;
	__u8 b[54] = { 0 };
	memcpy(b, m.hardware, 6);
	__u8 gw[6] = { 2, 0, 10, 64, 0, 1 };
	memcpy(b + 6, gw, 6);
	b[12] = 8;
	struct iphdr *i = (void *)(b + 14);
	struct tcphdr *t = (void *)(b + 34);
	i->version = 4;
	i->ihl = 5;
	i->ttl = 64;
	i->protocol = 6;
	i->tot_len = htons(40);
	i->saddr = f->caller;
	i->daddr = f->at;
	i->check = sum(i, 20);
	t->source = f->caller_port;
	t->dest = f->port;
	t->seq = seq;
	t->doff = 5;
	t->rst = rst;
	t->ack = !rst;
	__u8 p[32];
	memcpy(p, &i->saddr, 8);
	p[8] = 0;
	p[9] = 6;
	p[10] = 0;
	p[11] = 20;
	memcpy(p + 12, t, 20);
	t->check = sum(p, 32);
	struct sockaddr_ll a = { .sll_family = AF_PACKET, .sll_ifindex = tap, .sll_halen = 6 };
	sendto(packet, b, 54, 0, (void *)&a, sizeof a);
}
static int stray(void *x, void *d, size_t n)
{
	struct stray *o = d;
	say(o->member, &o->flow, o->acknowledged, 1);
	resets_sent++;
	return 0;
}
static int attach(struct bpf_object *o, const char *p, int ifi, enum bpf_attach_type t, __u32 where)
{
	struct bpf_program *g = bpf_object__find_program_by_name(o, p);
	LIBBPF_OPTS(bpf_link_create_opts, op, .flags = where);
	int fd = bpf_link_create(bpf_program__fd(g), ifi, t, &op);
	if (fd < 0)
		printf("attach %s: %s\n", p, strerror(errno));
	return fd;
}
static struct bpf_object *load(const char *f)
{
	struct bpf_object *o = bpf_object__open_file(f, 0);
	if (!o) {
		printf("open %s\n", f);
		exit(1);
	}
	struct bpf_program *p;
	bpf_object__for_each_program(p, o) bpf_program__set_expected_attach_type(p, BPF_TCX_INGRESS);
	if (bpf_object__load(o)) {
		printf("load %s failed\n", f);
		exit(1);
	}
	return o;
}
int main(int c, char **v)
{
	setvbuf(stdout, 0, _IOLBF, 0);
	if (c != 3)
		return 2;
	if (strcmp(v[1], "-"))
		theirs = load(v[1]);
	ours = load(v[2]);
	members = map(ours, "MEMBERS");
	owners = map(ours, "OWNERS");
	struct ring_buffer *rb = ring_buffer__new(map(ours, "STRAYS"), stray, 0, 0);
	packet = socket(AF_PACKET, SOCK_RAW, htons(ETH_P_IP));
	__u32 mk = MARK_DAEMON;
	setsockopt(packet, SOL_SOCKET, SO_MARK, &mk, 4);
	printf("loaded\n");
	struct pollfd f[2] = { { 0, POLLIN }, { ring_buffer__epoll_fd(rb), POLLIN } };
	static char ln[1 << 16];
	int hl = 0;
	for (;;) {
		poll(f, 2, -1);
		if (f[1].revents)
			ring_buffer__consume(rb);
		if (!f[0].revents)
			continue;
		int l = read(0, ln + hl, sizeof ln - hl - 1);
		if (l <= 0)
			return 0;
		hl += l;
		ln[hl] = 0;
		char *s = ln, *n;
		while ((n = strchr(s, '\n'))) {
			*n = 0;
			char w[16] = "", a[32] = "", b[32] = "", d[32] = "", e[32] = "";
			sscanf(s, "%15s %31s %31s %31s %31s", w, a, b, d, e);
			s = n + 1;
			__u32 k = if_nametoindex(a);
			if (!strcmp(w, "tap") && theirs) {
				__u32 own = inet_addr(b);
				bpf_map_update_elem(map(theirs, "TAPS"), &k, &own, 0);
				attach(theirs, "at_the_machine", k, BPF_TCX_INGRESS, BPF_F_AFTER);
				printf("tap %s %s\n", a, b);
			} else if (!strcmp(w, "member")) {
				__u32 own = inet_addr(b);
				struct member m = { .door = if_nametoindex(d),
						    .family = inet_addr(e),
						    .own = own,
						    .hardware = { 2, 0 } };
				memcpy(m.hardware + 2, &own, 4);
				bpf_map_update_elem(members, &k, &m, 0);
				attach(ours, "to_guest", k, BPF_TCX_EGRESS, BPF_F_BEFORE);
				attach(ours, "from_guest", k, BPF_TCX_INGRESS, BPF_F_BEFORE);
				printf("member %s\n", a);
			} else if (!strcmp(w, "newcomers")) {
				__u32 dr = if_nametoindex(b);
				struct member m;
				bpf_map_lookup_elem(members, &dr, &m);
				struct homes hs = { { { k, 0 } } };
				bpf_map_update_elem(map(ours, "HOMES"), &dr, &hs, 0);
				for (int q = 7000; q < 7004; q++) {
					struct port pt = { .door = dr, .port = htons(q) };
					__u32 y = ANYBODY;
					bpf_map_update_elem(map(ours, "PORTS"), &pt, &y, 0);
				}
				bpf_map_update_elem(members, &dr, &m, 0);
				printf("newcomers go to %s\n", a);
			} else if (!strcmp(w, "own") || !strcmp(w, "gate") || !strcmp(w, "free") ||
				   !strcmp(w, "provoke")) {
				__u32 ip;
				int cp, sp;
				char ips[32];
				sscanf(b, "%31[^:]:%d:%d", ips, &cp, &sp);
				ip = inet_addr(ips);
				struct flow fl = {
					.at = inet_addr(d), .caller = ip, .caller_port = htons(cp), .port = htons(sp)
				};
				if (!strcmp(w, "provoke")) {
					say(k, &fl, htonl(0x11223344), 0);
					provoked++;
				} else if (!strcmp(w, "free"))
					bpf_map_delete_elem(owners, &fl);
				else {
					struct owner o = { .member = k, .state = w[0] == 'g' };
					bpf_map_update_elem(owners, &fl, &o, 0);
				}
			} else if (!strcmp(w, "stat")) {
				__u64 per[64];
				printf("STAT");
				const char *nm[] = { "gated_in",  "gated_out", "steered_in", "steered_out", "strayed",
						     "no_member", "kept_in",   "no_room",    "dialed" };
				for (__u32 q = 0; q < COUNTS; q++) {
					__u64 t = 0;
					bpf_map_lookup_elem(map(ours, "COUNTED"), &q, per);
					for (int z = 0; z < libbpf_num_possible_cpus(); z++)
						t += per[z];
					printf(" %s=%llu", nm[q], t);
				}
				__u64 dr[2] = { 0 };
				if (theirs)
					for (__u32 q = 0; q < 2; q++)
						bpf_map_lookup_elem(map(theirs, "DROPS"), &q, &dr[q]);
				printf(" provoked=%d resets=%d standin_spoofed=%llu standin_arp_refused=%llu\n",
				       provoked, resets_sent, dr[0], dr[1]);
			} else if (!strcmp(w, "mark"))
				printf("%s\n", a);
		}
		hl -= s - ln;
		memmove(ln, s, hl);
	}
}
