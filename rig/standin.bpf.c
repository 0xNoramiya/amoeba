// SPDX-License-Identifier: GPL-2.0-only
// standin.bpf.c: stands in for the program that virtax has at every machine's tap, in a rig without virtax. rig/hostd.c
// loads it. It has the two rules of that program that matter to Amoeba, written after worker/ebpf/src/machine.rs and
// arp.rs of boxd-sh/virtax. A machine sends only from its own address and hardware address, and an ARP question is
// answered only if it is asked from these.
#include <linux/bpf.h>
#include <linux/if_ether.h>
#include <linux/ip.h>
#include <linux/pkt_cls.h>
#include <bpf/bpf_helpers.h>
#include <bpf/bpf_endian.h>
struct {
	__uint(type, BPF_MAP_TYPE_HASH);
	__uint(max_entries, 64);
	__type(key, __u32);
	__type(value, __u32);
} TAPS SEC(".maps");
struct {
	__uint(type, BPF_MAP_TYPE_ARRAY);
	__uint(max_entries, 2);
	__type(key, __u32);
	__type(value, __u64);
} DROPS SEC(".maps");
struct arp_head {
	__be16 ar_hrd, ar_pro;
	__u8 ar_hln, ar_pln;
	__be16 ar_op;
};
struct arp4 {
	struct arp_head h;
	__u8 sha[6];
	__u32 spa;
	__u8 tha[6];
	__u32 tpa;
} __attribute__((packed));
static __always_inline int drop(__u32 why)
{
	__u64 *n = bpf_map_lookup_elem(&DROPS, &why);
	if (n)
		__sync_fetch_and_add(n, 1);
	return TCX_DROP;
}
static __always_inline int same(const __u8 *mac, __u32 own)
{
	const __u8 *o = (void *)&own;
	return mac[0] == 2 && !mac[1] && mac[2] == o[0] && mac[3] == o[1] && mac[4] == o[2] && mac[5] == o[3];
}
SEC("tc") int at_the_machine(struct __sk_buff *skb)
{
	__u32 at = skb->ifindex, *own = bpf_map_lookup_elem(&TAPS, &at);
	void *d = (void *)(long)skb->data, *end = (void *)(long)skb->data_end;
	struct ethhdr *e = d;
	if (!own || (void *)(e + 1) > end)
		return TCX_DROP;
	if (e->h_proto == bpf_htons(ETH_P_ARP)) {
		struct arp4 *a = (void *)(e + 1);
		if ((void *)(a + 1) > end || a->h.ar_op != bpf_htons(1))
			return TCX_DROP;
		if (a->spa != *own || !same(a->sha, *own) || !same(e->h_source, *own))
			return drop(1);
		__u8 gw[6] = { 2, 0, 10, 64, 0, 1 };
		__u32 asked = a->tpa;
		a->h.ar_op = bpf_htons(2);
		__builtin_memcpy(a->tha, a->sha, 6);
		a->tpa = *own;
		__builtin_memcpy(a->sha, gw, 6);
		a->spa = asked;
		__builtin_memcpy(e->h_dest, a->tha, 6);
		__builtin_memcpy(e->h_source, gw, 6);
		return bpf_redirect(at, 0);
	}
	struct iphdr *i = (void *)(e + 1);
	if (e->h_proto != bpf_htons(ETH_P_IP) || (void *)(i + 1) > end)
		return TCX_DROP;
	if (i->saddr != *own || !same(e->h_source, *own))
		return drop(0);
	return TCX_PASS;
}
char LICENSE[] SEC("license") = "GPL";
