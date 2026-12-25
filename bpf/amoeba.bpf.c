// SPDX-License-Identifier: GPL-2.0-only
//
// Amoeba: one owner for every live TCP connection of a family of machines.
//
// A family is a machine and everything it has divided into. All of them hold the
// family's address, the address the first machine had, so a socket that was copied
// into a daughter is still a valid socket there. Callers only ever talk to the first
// machine's tap, the door. These programs sit on every member's tap, in front of
// virtax's own, and see to it that each connection is answered by exactly one member.
//
//   to_guest    tcx egress  (host -> machine)  only the door ever sees callers' packets
//   from_guest  tcx ingress (machine -> host)
//
// They only ever change hardware addresses, so segments still to be cut or summed by
// the host (GSO, partial checksums) pass through as they are.
#include <linux/bpf.h>
#include <linux/if_ether.h>
#include <linux/in.h>
#include <linux/ip.h>
#include <linux/tcp.h>
#include <linux/pkt_cls.h>
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_endian.h>
#include "amoeba.h"

struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 1024);
         __type(key, __u32); __type(value, struct member); } MEMBERS SEC(".maps");
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 262144);
         __type(key, struct flow); __type(value, struct owner); } OWNERS SEC(".maps");
struct { __uint(type, BPF_MAP_TYPE_RINGBUF); __uint(max_entries, 1 << 20); } STRAYS SEC(".maps");
struct { __uint(type, BPF_MAP_TYPE_PERCPU_ARRAY); __uint(max_entries, COUNTS);
         __type(key, __u32); __type(value, __u64); } COUNTED SEC(".maps");

static __always_inline void counted(__u32 what)
{
	__u64 *count = bpf_map_lookup_elem(&COUNTED, &what);
	if (count) (*count)++;
}

struct heads { struct ethhdr *eth; struct iphdr *ip; struct tcphdr *tcp; };

// The headers of a TCP packet, or nothing: IP options are followed, fragments are not TCP here.
static __always_inline int tcp_of(struct __sk_buff *skb, struct heads *h)
{
	void *at = (void *)(long)skb->data, *end = (void *)(long)skb->data_end;
	h->eth = at;
	h->ip = at + ETH_HLEN;
	if ((void *)(h->ip + 1) > end) return 0;
	if (h->eth->h_proto != bpf_htons(ETH_P_IP) || h->ip->protocol != IPPROTO_TCP) return 0;
	if (h->ip->ihl < 5 || h->ip->frag_off & bpf_htons(0x3fff)) return 0;
	h->tcp = (void *)h->ip + h->ip->ihl * 4;
	return (void *)(h->tcp + 1) <= end;
}

SEC("classifier") int to_guest(struct __sk_buff *skb)
{
	__u32 here = skb->ifindex;
	struct member *door = bpf_map_lookup_elem(&MEMBERS, &here);
	struct heads h;
	// What the daemon itself says to a guest goes straight in.
	if (!door || skb->mark == MARK_DAEMON) return TCX_NEXT;
	if (bpf_skb_pull_data(skb, 0) || !tcp_of(skb, &h) || h.ip->daddr != door->family) return TCX_NEXT;

	struct flow flow = { .at = door->family, .caller = h.ip->saddr,
			     .caller_port = h.tcp->source, .port = h.tcp->dest };
	struct owner *owner = bpf_map_lookup_elem(&OWNERS, &flow);
	if (!owner) {
		// A new caller goes to the member the daemon last named; the door's own machine otherwise.
		if (!h.tcp->syn || h.tcp->ack || !door->newcomers || door->newcomers == here) return TCX_NEXT;
		struct owner fresh = { .member = door->newcomers, .state = LIVE };
		bpf_map_update_elem(&OWNERS, &flow, &fresh, BPF_ANY);
		owner = bpf_map_lookup_elem(&OWNERS, &flow);
		if (!owner) return TCX_NEXT;
	}
	if (owner->state == GATED) { counted(GATED_IN); return TCX_DROP; }
	__u32 to = owner->member;
	if (to == here) return TCX_NEXT;
	struct member *there = bpf_map_lookup_elem(&MEMBERS, &to);
	if (!there) { counted(NO_MEMBER); return TCX_DROP; }
	__builtin_memcpy(h.eth->h_dest, there->hardware, ETH_ALEN);
	counted(STEERED_IN);
	return bpf_redirect(to, 0);
}

SEC("classifier") int from_guest(struct __sk_buff *skb)
{
	__u32 here = skb->ifindex;
	struct member *self = bpf_map_lookup_elem(&MEMBERS, &here);
	struct heads h;
	if (!self) return TCX_NEXT;
	// A daughter's answer, already judged at her own tap, on its way out through the door.
	// No machine can set a mark, so none can pass for one.
	if (skb->mark == MARK_HANDED) { skb->mark = 0; return TCX_NEXT; }
	int at_the_door = self->door == here;
	if (bpf_skb_pull_data(skb, 0) || !tcp_of(skb, &h)) return TCX_NEXT;
	// What she says in her own name is hers, and so is whatever the first machine says that is not judged below.
	int in_the_familys = h.ip->saddr == self->family;
	if (!in_the_familys && (at_the_door || h.ip->saddr == self->own)) return TCX_NEXT;

	struct flow flow = { .at = h.ip->saddr, .caller = h.ip->daddr,
			     .caller_port = h.tcp->dest, .port = h.tcp->source };
	// Neither name: an address only her mother has, on a copy of a call her mother made. Always a stray.
	struct owner *owner = in_the_familys ? bpf_map_lookup_elem(&OWNERS, &flow) : 0;
	// The first machine keeps whatever nobody was given: its calls out, and callers never moved.
	if (!owner && at_the_door) return TCX_NEXT;
	if (owner && owner->state == GATED) { counted(GATED_OUT); return TCX_DROP; }
	if (owner && owner->member == here) {
		if (at_the_door) return TCX_NEXT;
		__u32 door = self->door;
		struct member *mother = bpf_map_lookup_elem(&MEMBERS, &door);
		if (!mother) { counted(NO_MEMBER); return TCX_DROP; }
		__builtin_memcpy(h.eth->h_source, mother->hardware, ETH_ALEN);
		skb->mark = MARK_HANDED;
		counted(STEERED_OUT);
		return bpf_redirect(door, BPF_F_INGRESS);
	}
	// A copy of a connection another member has. Nothing it says may reach the caller. What it
	// acknowledges is the one number a reset must carry to be believed: the daemon is told it.
	counted(STRAYED);
	if (h.tcp->rst || !h.tcp->ack) return TCX_DROP;
	struct stray *said = bpf_ringbuf_reserve(&STRAYS, sizeof *said, 0);
	if (said) {
		said->flow = flow;
		said->member = here;
		said->acknowledged = h.tcp->ack_seq;
		bpf_ringbuf_submit(said, 0);
	}
	return TCX_DROP;
}

char LICENSE[] SEC("license") = "GPL";
