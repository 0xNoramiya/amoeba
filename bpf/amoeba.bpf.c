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
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 4096);
         __type(key, struct port); __type(value, __u32); } PORTS SEC(".maps");
// Not in MEMBERS: this one is written all the time, and a pointer into it may find another door's by then.
struct { __uint(type, BPF_MAP_TYPE_HASH); __uint(max_entries, 1024);
         __type(key, __u32); __type(value, struct homes); } HOMES SEC(".maps");
struct { __uint(type, BPF_MAP_TYPE_RINGBUF); __uint(max_entries, 1 << 20); } STRAYS SEC(".maps");
struct { __uint(type, BPF_MAP_TYPE_RINGBUF); __uint(max_entries, 1 << 24); } HELD SEC(".maps");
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

// The member who gets the next newcomer of this door: whoever has the fewest callers. 0 when nobody is named.
static __always_inline __u32 home_of(__u32 door)
{
	struct homes *homes = bpf_map_lookup_elem(&HOMES, &door);
	if (!homes) return 0;
	__u32 least = 0;
	for (__u32 i = 1; i < MOST_HOMES && homes->of[i].tap; i++)
		if (homes->of[i].callers < homes->of[least].callers) least = i;
	struct home *home = &homes->of[least % MOST_HOMES];
	__u32 tap = home->tap;
	__sync_fetch_and_add(&home->callers, 1);
	struct member *member = bpf_map_lookup_elem(&MEMBERS, &tap);
	return member && member->door == door ? tap : 0;
}

// linux/icmp.h pulls in the C library's headers, which a BPF target does not have.
enum { ICMP_DEST_UNREACH = 3, ICMP_TIME_EXCEEDED = 11, ICMP_PARAMETERPROB = 12 };
struct icmp_head { __u8 type, code; __sum16 checksum; __be32 rest; };

// The connection an ICMP error is about: whoever sends one quotes the packet, which came from the machine. Without
// this a member never hears that her segments are too large for some link on the way, and a transfer stalls.
static __always_inline int quoted(struct __sk_buff *skb, struct heads *h, struct flow *flow)
{
	void *end = (void *)(long)skb->data_end;
	h->eth = (void *)(long)skb->data;
	h->ip = (void *)(h->eth + 1);
	if ((void *)(h->ip + 1) > end) return 0;
	if (h->eth->h_proto != bpf_htons(ETH_P_IP) || h->ip->protocol != IPPROTO_ICMP) return 0;
	if (h->ip->ihl < 5 || h->ip->frag_off & bpf_htons(0x3fff)) return 0;
	struct icmp_head *icmp = (void *)h->ip + h->ip->ihl * 4;
	struct iphdr *about = (void *)(icmp + 1);
	if ((void *)(about + 1) > end) return 0;
	if (icmp->type != ICMP_DEST_UNREACH && icmp->type != ICMP_TIME_EXCEEDED && icmp->type != ICMP_PARAMETERPROB) return 0;
	if (about->protocol != IPPROTO_TCP || about->ihl < 5 || about->frag_off & bpf_htons(0x1fff)) return 0;
	__be16 *ports = (void *)about + about->ihl * 4;
	if ((void *)(ports + 2) > end) return 0;
	*flow = (struct flow){ .at = about->saddr, .caller = about->daddr, .caller_port = ports[1], .port = ports[0] };
	return 1;
}

// Hands the daemon a packet the gate stops, to be played when it opens. One that finds no room is only lost: whoever
// said it says it again.
#define HOLD(SIZE) do { \
	struct held *it = bpf_ringbuf_reserve(&HELD, sizeof *it + (SIZE), 0); \
	if (!it) return; \
	it->flow = *flow; \
	it->length = length; \
	it->said_by = said_by; \
	if (bpf_skb_load_bytes(skb, 0, it->packet, length)) bpf_ringbuf_discard(it, 0); \
	else bpf_ringbuf_submit(it, 0); \
} while (0)
static __always_inline void hold(struct __sk_buff *skb, struct flow *flow, __u32 said_by)
{
	// In 64 bits, and out of clang's sight: else it checks a copy, and the verifier knows no bounds of the original.
	__u64 length = skb->len;
	asm volatile("" : "+r"(length));
	if (length < ETH_HLEN || length > HELD_LARGE) return;
	if (length <= HELD_SMALL) HOLD(HELD_SMALL);
	else HOLD(HELD_LARGE);
}

SEC("classifier") int to_guest(struct __sk_buff *skb)
{
	__u32 here = skb->ifindex;
	struct member *door = bpf_map_lookup_elem(&MEMBERS, &here);
	struct heads h;
	// What the daemon itself says to a guest goes straight in.
	if (!door || skb->mark == MARK_DAEMON) return TCX_NEXT;
	if (bpf_skb_pull_data(skb, 0)) return TCX_NEXT;
	struct flow flow = {0};
	int error = 0;
	if (tcp_of(skb, &h)) flow = (struct flow){ .at = h.ip->daddr, .caller = h.ip->saddr,
						   .caller_port = h.tcp->source, .port = h.tcp->dest };
	else if (!(error = quoted(skb, &h, &flow))) return TCX_NEXT;
	if (flow.at != door->family || h.ip->daddr != door->family) return TCX_NEXT;

	struct owner *owner = bpf_map_lookup_elem(&OWNERS, &flow);
	int dials = !error && h.tcp->syn && !h.tcp->ack;
	if (!owner && !dials) return TCX_NEXT;
	if (dials) {
		struct port port = { .door = here, .port = flow.port };
		__u32 *named = bpf_map_lookup_elem(&PORTS, &port), home = named ? *named : ANYBODY;
		if (!owner && !named) return TCX_NEXT;
		if (home == WAIT) {
			hold(skb, &flow, 0);
			counted(GATED_IN);
			return TCX_DROP;
		}
		if (owner && (home == ANYBODY || home == owner->member || owner->state == GATED)) {
			// The entry may be of an earlier connection from the same port, and about to be forgotten.
			owner->dialed = bpf_ktime_get_ns();
		} else {
			// An entry that sends a newcomer elsewhere than to the group is of such an earlier one: the group
			// has moved since.
			int in_a_group = home != ANYBODY;
			if (!in_a_group && !(home = home_of(here))) return TCX_NEXT;
			// Written down for the door's own machine too: one who asks again must not be sent to another.
			struct owner fresh = { .member = home, .state = LIVE, .dialed = bpf_ktime_get_ns() };
			bpf_map_update_elem(&OWNERS, &flow, &fresh, owner ? BPF_ANY : BPF_NOEXIST);
			owner = bpf_map_lookup_elem(&OWNERS, &flow);
			if (!owner) {
				// The table is full. Who is written down nowhere is the first machine's, and there a caller of a
				// group that lives elsewhere would be parted from it. Dropped, they dial again.
				if (!in_a_group || home == here) return TCX_NEXT;
				counted(NO_ROOM);
				return TCX_DROP;
			}
		}
	}
	if (owner->state == GATED) {
		if (!error) hold(skb, &flow, 0);
		counted(GATED_IN);
		return TCX_DROP;
	}
	__u32 to = owner->member;
	if (to == here) return TCX_NEXT;
	struct member *there = bpf_map_lookup_elem(&MEMBERS, &to);
	if (!there) { counted(NO_MEMBER); return TCX_DROP; }
	__builtin_memcpy(h.eth->h_dest, there->hardware, ETH_ALEN);
	counted(STEERED_IN);
	return bpf_redirect(to, 0);
}

// What we do not judge is virtax's to judge. Its egress rules are about the outside, and other machines on the network
// are not outside: one who is isolated is kept from both here. Without ARP she could not answer her own caller.
static __always_inline int not_ours(struct __sk_buff *skb, struct member *self)
{
	if (!self->isolated || skb->protocol == bpf_htons(ETH_P_ARP)) return TCX_NEXT;
	counted(KEPT_IN);
	return TCX_DROP;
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
	if (bpf_skb_pull_data(skb, 0) || !tcp_of(skb, &h)) return not_ours(skb, self);
	// What she says in her own name is hers, and so is whatever the first machine says that is not judged below.
	int in_the_familys = h.ip->saddr == self->family;
	if (!in_the_familys && (at_the_door || h.ip->saddr == self->own)) return not_ours(skb, self);

	struct flow flow = { .at = h.ip->saddr, .caller = h.ip->daddr,
			     .caller_port = h.tcp->dest, .port = h.tcp->source };
	// Neither name: an address only her mother has, on a copy of a call her mother made. Always a stray.
	struct owner *owner = in_the_familys ? bpf_map_lookup_elem(&OWNERS, &flow) : 0;
	// The first machine keeps whatever nobody was given: its calls out, and callers never moved.
	if (!owner && at_the_door) return TCX_NEXT;
	if (owner && owner->state == GATED) {
		// The mother's are never said: her daughter says all of it herself. She does so as soon as she lives, and
		// repeats it only much later.
		if (owner->member != here) hold(skb, &flow, here);
		counted(GATED_OUT);
		return TCX_DROP;
	}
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

// Attached nowhere. The daemon has the kernel run it on a packet as if that came in at a member's tap, and it goes on from
// there: past from_guest and virtax's own program, like everything she says.
SEC("xdp") int as_she_would(struct xdp_md *packet) { (void)packet; return XDP_PASS; }

char LICENSE[] SEC("license") = "GPL";
