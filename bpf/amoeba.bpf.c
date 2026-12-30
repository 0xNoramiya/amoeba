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

struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 1024);
	__type(key, __u32);
	__type(value, struct member);
} MEMBERS SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 262144);
	__type(key, struct flow);
	__type(value, struct owner);
} OWNERS SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 4096);
	__type(key, struct port);
	__type(value, __u32);
} PORTS SEC(".maps");
// Not in MEMBERS: this one is written all the time, and a pointer into it may find another door's by then.
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 1024);
	__type(key, __u32);
	__type(value, struct homes);
} HOMES SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 1024);
	__type(key, __u32);
	__type(value, struct hearing);
} HEARING SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 65536);
	__uint(map_flags, BPF_F_NO_PREALLOC);
	__type(key, struct group);
	__type(value, __u32);
} GROUPS SEC(".maps");
// Callers who have said nothing yet. An LRU: whoever is pushed out of it is only read with less certainty, and a flood
// of callers fills nothing.
struct {
	__uint(type, BPF_MAP_TYPE_LRU_HASH);
	__uint(max_entries, 65536);
	__type(key, struct flow);
	__type(value, struct begins);
} BEGINS SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_RINGBUF);
	__uint(max_entries, 1 << 20);
} STRAYS SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_RINGBUF);
	__uint(max_entries, 1 << 24);
} HELD SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_PERCPU_ARRAY);
	__uint(max_entries, COUNTS);
	__type(key, __u32);
	__type(value, __u64);
} COUNTED SEC(".maps");

static __always_inline void counted(__u32 what)
{
	__u64 *count = bpf_map_lookup_elem(&COUNTED, &what);
	if (count)
		(*count)++;
}

struct heads {
	struct ethhdr *eth;
	struct iphdr *ip;
	struct tcphdr *tcp;
};

// The headers of a TCP packet, or nothing: IP options are followed, fragments are not TCP here.
static __always_inline int tcp_of(struct __sk_buff *skb, struct heads *h)
{
	void *at = (void *)(long)skb->data, *end = (void *)(long)skb->data_end;
	h->eth = at;
	h->ip = at + ETH_HLEN;
	if ((void *)(h->ip + 1) > end)
		return 0;
	if (h->eth->h_proto != bpf_htons(ETH_P_IP) || h->ip->protocol != IPPROTO_TCP)
		return 0;
	if (h->ip->ihl < 5 || h->ip->frag_off & bpf_htons(0x3fff))
		return 0;
	h->tcp = (void *)h->ip + h->ip->ihl * 4;
	return (void *)(h->tcp + 1) <= end;
}

// The member who gets the next newcomer of this door: whoever has the fewest callers. 0 when nobody is named.
static __always_inline __u32 home_of(__u32 door)
{
	struct homes *homes = bpf_map_lookup_elem(&HOMES, &door);
	if (!homes)
		return 0;
	__u32 least = 0;
	for (__u32 i = 1; i < MOST_HOMES && homes->of[i].tap; i++)
		if (homes->of[i].callers < homes->of[least].callers)
			least = i;
	struct home *home = &homes->of[least % MOST_HOMES];
	__u32 tap = home->tap;
	__sync_fetch_and_add(&home->callers, 1);
	struct member *member = bpf_map_lookup_elem(&MEMBERS, &tap);
	return member && member->door == door ? tap : 0;
}

// linux/icmp.h pulls in the C library's headers, which a BPF target does not have.
enum { ICMP_DEST_UNREACH = 3, ICMP_TIME_EXCEEDED = 11, ICMP_PARAMETERPROB = 12 };
struct icmp_head {
	__u8 type, code;
	__sum16 checksum;
	__be32 rest;
};

// The connection an ICMP error is about: whoever sends one quotes the packet, which came from the machine. Without
// this a member never hears that her segments are too large for some link on the way, and a transfer stalls.
static __always_inline int quoted(struct __sk_buff *skb, struct heads *h, struct flow *flow)
{
	void *end = (void *)(long)skb->data_end;
	h->eth = (void *)(long)skb->data;
	h->ip = (void *)(h->eth + 1);
	if ((void *)(h->ip + 1) > end)
		return 0;
	if (h->eth->h_proto != bpf_htons(ETH_P_IP) || h->ip->protocol != IPPROTO_ICMP)
		return 0;
	if (h->ip->ihl < 5 || h->ip->frag_off & bpf_htons(0x3fff))
		return 0;
	struct icmp_head *icmp = (void *)h->ip + h->ip->ihl * 4;
	struct iphdr *about = (void *)(icmp + 1);
	if ((void *)(about + 1) > end)
		return 0;
	if (icmp->type != ICMP_DEST_UNREACH && icmp->type != ICMP_TIME_EXCEEDED && icmp->type != ICMP_PARAMETERPROB)
		return 0;
	if (about->protocol != IPPROTO_TCP || about->ihl < 5 || about->frag_off & bpf_htons(0x1fff))
		return 0;
	__be16 *ports = (void *)about + about->ihl * 4;
	if ((void *)(ports + 2) > end)
		return 0;
	*flow = (struct flow){ .at = about->saddr, .caller = about->daddr, .caller_port = ports[1], .port = ports[0] };
	return 1;
}

// Hands the daemon a packet the gate stops, to be played when it opens. One that finds no room is only lost: whoever
// said it says it again.
#define HOLD(SIZE) \
	do { \
		struct held *it = bpf_ringbuf_reserve(&HELD, sizeof *it + (SIZE), 0); \
		if (!it) \
			return; \
		it->flow = *flow; \
		it->length = length; \
		it->said_by = said_by; \
		if (bpf_skb_load_bytes(skb, 0, it->packet, length)) \
			bpf_ringbuf_discard(it, 0); \
		else \
			bpf_ringbuf_submit(it, 0); \
	} while (0)
static __always_inline void hold(struct __sk_buff *skb, struct flow *flow, __u32 said_by)
{
	// In 64 bits, and out of clang's sight: else it checks a copy, and the verifier knows no bounds of the
	// original.
	__u64 length = skb->len;
	asm volatile("" : "+r"(length));
	if (length < ETH_HLEN || length > HELD_LARGE)
		return;
	if (length <= HELD_SMALL)
		HOLD(HELD_SMALL);
	else
		HOLD(HELD_LARGE);
}

static __always_inline int asks(__u32 door, __be16 at)
{
	struct port port = { .door = door, .port = at };
	__u32 *named = bpf_map_lookup_elem(&PORTS, &port);
	return named && *named == ASKS;
}

// Whoever dials at a port that ASKS is heard by every member, each under her own hardware address. That is for the
// kernels in them: one that has made no cookie for two minutes believes in none.
static __always_inline int to_everybody(struct __sk_buff *skb, struct heads *h, struct flow *flow, struct member *door,
					__u32 here)
{
	struct hearing *all = bpf_map_lookup_elem(&HEARING, &here);
	// The acknowledgement and the first words may both get lost. What comes after them must not pass for the first.
	struct begins begins = { .dialed = bpf_ktime_get_ns(), .number = bpf_htonl(bpf_ntohl(h->tcp->seq) + 1) };
	int here_too = !all;
	bpf_map_update_elem(&BEGINS, flow, &begins, BPF_ANY);
	counted(DIALED);
	for (__u32 i = 0; all && i < MOST_HOMES; i++) {
		__u32 tap = all->tap[i];
		if (!tap)
			break;
		if (tap == here)
			here_too = 1;
		struct member *member = tap == here ? 0 : bpf_map_lookup_elem(&MEMBERS, &tap);
		if (!member || member->door != here)
			continue;
		if (!bpf_skb_store_bytes(skb, 0, member->hardware, ETH_ALEN, 0))
			bpf_clone_redirect(skb, tap, 0);
	}
	bpf_skb_store_bytes(skb, 0, door->hardware, ETH_ALEN, 0);
	return here_too ? TCX_NEXT : TCX_DROP;
}

// What a caller says at a port that ASKS, and is written down nowhere yet. Their first words are the daemon's to read.
// Until then no member has the connection, and one who heard an ACK would have it.
static __always_inline int first_words(struct __sk_buff *skb, struct heads *h, struct flow *flow)
{
	int said = bpf_ntohs(h->ip->tot_len) - h->ip->ihl * 4 - h->tcp->doff * 4;
	if (h->tcp->rst)
		return TCX_DROP;
	struct begins *known = bpf_map_lookup_elem(&BEGINS, flow);
	// What comes later than the first one counts their silence too.
	if (known && known->dialed && !known->way)
		known->way = (bpf_ktime_get_ns() - known->dialed) / 1000 ?: 1;
	if (!said && !h->tcp->fin) {
		// Only if their SYN's was pushed out. Who has said nothing for long may show that they are still there,
		// and that is an ACK of the number before.
		struct begins begins = { .number = h->tcp->seq };
		if (!known)
			bpf_map_update_elem(&BEGINS, flow, &begins, BPF_NOEXIST);
		return TCX_DROP;
	}
	hold(skb, flow, 0);
	return TCX_DROP;
}

SEC("classifier") int to_guest(struct __sk_buff *skb)
{
	__u32 here = skb->ifindex;
	struct member *door = bpf_map_lookup_elem(&MEMBERS, &here);
	struct heads h;
	// What the daemon itself says to a guest goes straight in.
	if (!door || skb->mark == MARK_DAEMON)
		return TCX_NEXT;
	if (bpf_skb_pull_data(skb, 0))
		return TCX_NEXT;
	struct flow flow = { 0 };
	int error = 0;
	if (tcp_of(skb, &h))
		flow = (struct flow){
			.at = h.ip->daddr, .caller = h.ip->saddr, .caller_port = h.tcp->source, .port = h.tcp->dest
		};
	else if (!(error = quoted(skb, &h, &flow)))
		return TCX_NEXT;
	if (flow.at != door->family || h.ip->daddr != door->family)
		return TCX_NEXT;

	struct owner *owner = bpf_map_lookup_elem(&OWNERS, &flow);
	int dials = !error && h.tcp->syn && !h.tcp->ack;
	if (!error && (dials || !owner) && asks(here, flow.port)) {
		if (!owner)
			return dials ? to_everybody(skb, &h, &flow, door, here) : first_words(skb, &h, &flow);
		// Whether the connection they had from this port is over, the daemon has to find out.
		hold(skb, &flow, 0);
		return TCX_DROP;
	}
	if (!owner && !dials)
		return TCX_NEXT;
	if (dials) {
		struct port port = { .door = here, .port = flow.port };
		__u32 *named = bpf_map_lookup_elem(&PORTS, &port), home = named ? *named : ANYBODY;
		if (!owner && !named)
			return TCX_NEXT;
		if (home == WAIT) {
			hold(skb, &flow, 0);
			counted(GATED_IN);
			return TCX_DROP;
		}
		if (owner && (home == ANYBODY || home == owner->member || owner->state == GATED)) {
			// The entry may be of an earlier connection from the same port, and about to be forgotten.
			owner->dialed = bpf_ktime_get_ns();
		} else {
			// An entry that sends a newcomer elsewhere than to the group is of such an earlier one: the
			// group has moved since.
			int in_a_group = home != ANYBODY;
			if (!in_a_group && !(home = home_of(here)))
				return TCX_NEXT;
			// Written down for the door's own machine too: one who asks again must not be sent to another.
			struct owner fresh = { .member = home, .state = LIVE, .dialed = bpf_ktime_get_ns() };
			bpf_map_update_elem(&OWNERS, &flow, &fresh, owner ? BPF_ANY : BPF_NOEXIST);
			owner = bpf_map_lookup_elem(&OWNERS, &flow);
			if (!owner) {
				// The table is full. Who is written down nowhere is the first machine's, and there a
				// caller of a group that lives elsewhere would be parted from it. Dropped, they dial
				// again.
				if (!in_a_group || home == here)
					return TCX_NEXT;
				counted(NO_ROOM);
				return TCX_DROP;
			}
		}
	}
	if (owner->state != LIVE) {
		if (!error)
			hold(skb, &flow, 0);
		counted(GATED_IN);
		return TCX_DROP;
	}
	__u32 to = owner->member;
	if (to == here)
		return TCX_NEXT;
	struct member *there = bpf_map_lookup_elem(&MEMBERS, &to);
	if (!there) {
		counted(NO_MEMBER);
		return TCX_DROP;
	}
	__builtin_memcpy(h.eth->h_dest, there->hardware, ETH_ALEN);
	counted(STEERED_IN);
	return bpf_redirect(to, 0);
}

// What we do not judge is virtax's to judge. Its egress rules are about the outside, and other machines on the network
// are not outside: one who is isolated is kept from both here. Without ARP she could not answer her own caller.
static __always_inline int not_ours(struct __sk_buff *skb, struct member *self)
{
	if (!self->isolated || skb->protocol == bpf_htons(ETH_P_ARP))
		return TCX_NEXT;
	counted(KEPT_IN);
	return TCX_DROP;
}

// What a daughter says to a caller of hers goes out at the door, as if the first machine said it.
static __always_inline int out_at_the_door(struct __sk_buff *skb, struct heads *h, __u32 door)
{
	struct member *mother = bpf_map_lookup_elem(&MEMBERS, &door);
	if (!mother) {
		counted(NO_MEMBER);
		return TCX_DROP;
	}
	__builtin_memcpy(h->eth->h_source, mother->hardware, ETH_ALEN);
	skb->mark = MARK_HANDED;
	counted(STEERED_OUT);
	return bpf_redirect(door, BPF_F_INGRESS);
}

SEC("classifier") int from_guest(struct __sk_buff *skb)
{
	__u32 here = skb->ifindex;
	struct member *self = bpf_map_lookup_elem(&MEMBERS, &here);
	struct heads h;
	if (!self)
		return TCX_NEXT;
	// A daughter's answer, already judged at her own tap, on its way out through the door.
	// No machine can set a mark, so none can pass for one.
	if (skb->mark == MARK_HANDED) {
		skb->mark = 0;
		return TCX_NEXT;
	}
	int at_the_door = self->door == here;
	if (bpf_skb_pull_data(skb, 0) || !tcp_of(skb, &h))
		return not_ours(skb, self);
	// What she says in her own name is hers, and so is whatever the first machine says that is not judged below.
	int in_the_familys = h.ip->saddr == self->family;
	if (!in_the_familys && (at_the_door || h.ip->saddr == self->own))
		return not_ours(skb, self);

	struct flow flow = {
		.at = h.ip->saddr, .caller = h.ip->daddr, .caller_port = h.tcp->dest, .port = h.tcp->source
	};
	// Neither name: an address only her mother has, on a copy of a call her mother made. Always a stray.
	struct owner *owner = in_the_familys ? bpf_map_lookup_elem(&OWNERS, &flow) : 0;
	if (!owner && in_the_familys && h.tcp->ack && (h.tcp->syn || h.tcp->rst) && asks(self->door, flow.port)) {
		// Every member answers who dials here, and all but for the clock with the same number. The caller hears
		// one.
		__u32 door = self->door;
		struct hearing *all = bpf_map_lookup_elem(&HEARING, &door);
		if ((all ? all->tap[0] : door) != here)
			return TCX_DROP;
		return at_the_door ? TCX_NEXT : out_at_the_door(skb, &h, door);
	}
	// The first machine keeps whatever nobody was given: its calls out, and callers never moved.
	if (!owner && at_the_door)
		return TCX_NEXT;
	if (owner && owner->state == GATED) {
		// The mother's are never said: her daughter says all of it herself. She does so as soon as she lives,
		// and repeats it only much later.
		if (owner->member != here)
			hold(skb, &flow, here);
		counted(GATED_OUT);
		return TCX_DROP;
	}
	if (owner && owner->member == here) {
		// Before she has the connection she refuses whatever is not the beginning of it, and that may have got
		// lost.
		if (owner->state == COMING && h.tcp->rst) {
			hold(skb, &flow, here);
			return TCX_DROP;
		}
		// One who was held still hears the SYN only now. Another has answered it, and by another clock.
		if (owner->state == COMING && h.tcp->syn)
			return TCX_DROP;
		// Her first answer says that she has it. In one step: the entry may be another's by now, and a gate
		// that has just shut must not be opened here.
		if (owner->state == COMING)
			__sync_val_compare_and_swap(&owner->state, COMING, LIVE);
		return at_the_door ? TCX_NEXT : out_at_the_door(skb, &h, self->door);
	}
	// A copy of a connection another member has. Nothing it says may reach the caller. What it
	// acknowledges is the one number a reset must carry to be believed: the daemon is told it.
	counted(STRAYED);
	if (h.tcp->rst || !h.tcp->ack)
		return TCX_DROP;
	struct stray *said = bpf_ringbuf_reserve(&STRAYS, sizeof *said, 0);
	if (said) {
		said->flow = flow;
		said->member = here;
		said->acknowledged = h.tcp->ack_seq;
		bpf_ringbuf_submit(said, 0);
	}
	return TCX_DROP;
}

// Attached nowhere. The daemon has the kernel run it on a packet as if that came in at a member's tap, and it goes on
// from there: past from_guest and virtax's own program, like everything she says.
SEC("xdp") int as_she_would(struct xdp_md *packet)
{
	(void)packet;
	return XDP_PASS;
}

char LICENSE[] SEC("license") = "GPL";
