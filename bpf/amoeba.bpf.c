// SPDX-License-Identifier: GPL-2.0-only
//
// Amoeba: one owner for every live TCP connection of a family of machines.
//
// A family is a machine and all that descend from it by division. All of them hold the
// family address, that of the first machine, so a socket that was copied into a daughter
// is still valid there. Callers' packets arrive only at the first machine's tap, the
// door. These programs sit on every member's tap, in front of virtax's own, and make sure
// that exactly one member answers on each connection.
//
//   to_guest    tcx egress  (host -> machine)  callers' packets enter only at the door
//   from_guest  tcx ingress (machine -> host)
//
// They change nothing but hardware addresses, so packets that the host has yet to segment
// or checksum (GSO, partial checksums) pass through as they are.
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
// Not part of MEMBERS: these entries are rewritten all the time, and a pointer to one may lead to another door's by the
// time it is used.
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
// Callers that have sent no data yet. LRU, so that a flood of callers cannot fill it. Of an evicted caller the daemon
// only knows less surely where its data begins.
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

// Finds the headers of a TCP packet, or returns 0. IP options are skipped, and fragments do not count as TCP.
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

// Picks the member for this door's next newcomer, the one with the fewest callers, and counts it there. 0 if there is
// none.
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

// Finds the connection an ICMP error is about. The error quotes the packet that caused it, which the machine had sent.
// Without this a member never learns that its segments are too large for some link on the path, and a transfer stalls.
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

// Hands a stopped packet to the daemon, which delivers it when the gate opens. If there is no room for it, it is only
// lost: its sender retransmits it.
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
	// 64 bits wide, and hidden from clang by the asm: otherwise clang checks a copy, and the verifier knows no
	// bounds of the original.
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

// Sends a SYN to a port with ASKS to every member, each under its own hardware address. The kernels of all members need
// it: one that has made no SYN cookie for two minutes accepts none.
static __always_inline int to_everybody(struct __sk_buff *skb, struct heads *h, struct flow *flow, struct member *door,
					__u32 here)
{
	struct hearing *all = bpf_map_lookup_elem(&HEARING, &here);
	// The ACK and the first data may both get lost. What comes after them must not be taken for the first.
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

// A packet at a port with ASKS from a caller without an entry. The daemon reads the caller's first data. Until then no
// member may have the connection, and a member that received an ACK would have it.
static __always_inline int first_words(struct __sk_buff *skb, struct heads *h, struct flow *flow)
{
	int said = bpf_ntohs(h->ip->tot_len) - h->ip->ihl * 4 - h->tcp->doff * 4;
	if (h->tcp->rst)
		return TCX_DROP;
	struct begins *known = bpf_map_lookup_elem(&BEGINS, flow);
	// Only the first packet after the SYN counts: a later one adds the caller's silence.
	if (known && known->dialed && !known->way)
		known->way = (bpf_ktime_get_ns() - known->dialed) / 1000 ?: 1;
	if (!said && !h->tcp->fin) {
		// Only if the entry made at the SYN was evicted. A caller that is silent for long may send a keepalive,
		// and that carries the sequence number before its first byte.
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
	// Packets from the daemon go straight to the machine.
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
		// Only the daemon can find out whether the earlier connection from this port is over.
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
			// The entry may be of an earlier connection from this port. The new time keeps it from being
			// removed with that.
			owner->dialed = bpf_ktime_get_ns();
		} else {
			// An entry for another member than the group's belongs to such an earlier connection: the group
			// has moved since.
			int in_a_group = home != ANYBODY;
			if (!in_a_group && !(home = home_of(here)))
				return TCX_NEXT;
			// Written for the first machine's callers too: a repeated SYN must not go to another member.
			struct owner fresh = { .member = home, .state = LIVE, .dialed = bpf_ktime_get_ns() };
			bpf_map_update_elem(&OWNERS, &flow, &fresh, owner ? BPF_ANY : BPF_NOEXIST);
			owner = bpf_map_lookup_elem(&OWNERS, &flow);
			if (!owner) {
				// The table is full. A connection without an entry belongs to the first machine, and
				// that would separate the caller from a group that is elsewhere. If the SYN is dropped,
				// the caller sends it again.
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

// Packets that we do not decide about are left to virtax. Its egress rules cover the outside, but not other machines on
// the network, so an isolated member is kept from both here. Without ARP it could not answer its own caller.
static __always_inline int not_ours(struct __sk_buff *skb, struct member *self)
{
	if (!self->isolated || skb->protocol == bpf_htons(ETH_P_ARP))
		return TCX_NEXT;
	counted(KEPT_IN);
	return TCX_DROP;
}

// Sends a daughter's packet to its caller out through the door, as if the first machine had sent it.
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
	// A daughter's packet that was checked at its own tap and now leaves through the door. A machine cannot set a
	// mark, so it cannot fake one.
	if (skb->mark == MARK_HANDED) {
		skb->mark = 0;
		return TCX_NEXT;
	}
	int at_the_door = self->door == here;
	if (bpf_skb_pull_data(skb, 0) || !tcp_of(skb, &h))
		return not_ours(skb, self);
	// Not ours: what a member sends from its own address, and at the door everything that is not from the family
	// address.
	int in_the_familys = h.ip->saddr == self->family;
	if (!in_the_familys && (at_the_door || h.ip->saddr == self->own))
		return not_ours(skb, self);

	struct flow flow = {
		.at = h.ip->saddr, .caller = h.ip->daddr, .caller_port = h.tcp->dest, .port = h.tcp->source
	};
	// Neither address: one that only the mother has, on the copy of a connection the mother opened. Always a stray.
	struct owner *owner = in_the_familys ? bpf_map_lookup_elem(&OWNERS, &flow) : 0;
	if (!owner && in_the_familys && h.tcp->ack && (h.tcp->syn || h.tcp->rst) && asks(self->door, flow.port)) {
		// Every member answers a SYN here, all with the same number except for their clocks. Only one answer
		// reaches the caller.
		__u32 door = self->door;
		struct hearing *all = bpf_map_lookup_elem(&HEARING, &door);
		if ((all ? all->tap[0] : door) != here)
			return TCX_DROP;
		return at_the_door ? TCX_NEXT : out_at_the_door(skb, &h, door);
	}
	// A connection without an entry belongs to the first machine: one it opened itself, or a caller that never
	// moved.
	if (!owner && at_the_door)
		return TCX_NEXT;
	if (owner && owner->state == GATED) {
		// The mother's packets are dropped: the daughter sends all of them itself as soon as it runs. The
		// daughter's are held, because it repeats them only much later.
		if (owner->member != here)
			hold(skb, &flow, here);
		counted(GATED_OUT);
		return TCX_DROP;
	}
	if (owner && owner->member == here) {
		// Until the member has the connection it refuses everything but the first data, and that may have been
		// lost.
		if (owner->state == COMING && h.tcp->rst) {
			hold(skb, &flow, here);
			return TCX_DROP;
		}
		// A member that was stopped for a while answers the SYN only now. Another one has answered it, by
		// another clock.
		if (owner->state == COMING && h.tcp->syn)
			return TCX_DROP;
		// The first answer shows that the member has the connection. In one step: the entry may be another's by
		// now, and a gate that has just shut must not be opened here.
		if (owner->state == COMING)
			__sync_val_compare_and_swap(&owner->state, COMING, LIVE);
		return at_the_door ? TCX_NEXT : out_at_the_door(skb, &h, self->door);
	}
	// A stray: another member owns the connection. None of its packets may reach the caller. A reset is accepted
	// only with the number that the stray acknowledges, so the daemon is told that number.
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

// Not attached anywhere. The daemon has the kernel run it on a packet as if that had come in at a member's tap. From
// there it goes on through from_guest and virtax's own program, like all packets of that member.
SEC("xdp") int as_she_would(struct xdp_md *packet)
{
	(void)packet;
	return XDP_PASS;
}

char LICENSE[] SEC("license") = "GPL";
