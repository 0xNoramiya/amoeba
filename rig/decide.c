// SPDX-License-Identifier: Apache-2.0
// decide AMOEBA.o: checks what the two eBPF programs decide, case by case. The kernel runs them on packets made here.
// The program needs two links, `door` and `daughter`:
//   sudo unshare -n sh -c 'for i in door daughter; do ip link add $i type dummy; ip link set $i up; done
//                          rig/decide bpf/amoeba.bpf.o'
#include <arpa/inet.h>
#include <net/if.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <linux/bpf.h>
#include <linux/icmp.h>
#include <linux/if_ether.h>
#include <linux/ip.h>
#include <linux/tcp.h>
#include <linux/udp.h>
#include <bpf/bpf.h>
#include <bpf/libbpf.h>
#include "../bpf/amoeba.h"
enum { NEXT = -1, DROP = 2, REDIRECT = 7 };
enum { SYN = 1, ACK = 2, RST = 4, FIN = 8 };
#define FAMILY "10.64.0.3"
#define OWN "10.64.0.5"
#define CALLER "10.64.0.4"
#define PORT 7000
static struct bpf_object *object;
static __u32 door, daughter;
static int bad, strays;
static struct stray last;
static int map(const char *name)
{
	return bpf_object__find_map_fd_by_name(object, name);
}
static int heard(void *x, void *data, size_t size)
{
	(void)x;
	(void)size;
	last = *(struct stray *)data;
	strays++;
	return 0;
}
static struct ring_buffer *reports, *held;
static int kept;
static struct {
	struct held head;
	__u8 packet[4096];
} holding;
static int hold(void *x, void *data, size_t size)
{
	(void)x;
	memcpy(&holding, data, size < sizeof holding ? size : sizeof holding);
	kept++;
	return 0;
}

struct packet {
	__u8 bytes[3000];
	int length;
};
static struct packet tcp(const char *from, int from_port, const char *to, int to_port, int flags)
{
	struct packet p = { .length = 54 };
	struct ethhdr *e = (void *)p.bytes;
	struct iphdr *i = (void *)(e + 1);
	struct tcphdr *t = (void *)(i + 1);
	e->h_proto = htons(ETH_P_IP);
	memset(e->h_dest, 0xee, 6);
	memset(e->h_source, 0xdd, 6);
	i->version = 4;
	i->ihl = 5;
	i->ttl = 64;
	i->protocol = IPPROTO_TCP;
	i->tot_len = htons(40);
	i->saddr = inet_addr(from);
	i->daddr = inet_addr(to);
	t->source = htons(from_port);
	t->dest = htons(to_port);
	t->doff = 5;
	t->syn = !!(flags & SYN);
	t->ack = !!(flags & ACK);
	t->rst = !!(flags & RST);
	t->fin = !!(flags & FIN);
	t->seq = htonl(1234);
	t->ack_seq = htonl(4711);
	return p;
}
// An ICMP error about a packet the family sent: the outer header, eight bytes of ICMP, then the IP header of that
// packet and the eight bytes after it.
static struct packet error(int type, struct packet about)
{
	struct packet p = { .length = 14 + 20 + 8 + 28 };
	struct ethhdr *e = (void *)p.bytes;
	struct iphdr *i = (void *)(e + 1);
	struct icmphdr *c = (void *)(i + 1);
	memcpy(e, about.bytes, 14);
	i->version = 4;
	i->ihl = 5;
	i->ttl = 64;
	i->protocol = IPPROTO_ICMP;
	i->tot_len = htons(56);
	i->saddr = inet_addr("192.0.2.1");
	i->daddr = inet_addr(FAMILY);
	c->type = type;
	c->code = 4;
	memcpy(c + 1, about.bytes + 14, 28);
	return p;
}
static struct packet cut(struct packet p, int length)
{
	p.length = length;
	return p;
}
static struct packet with(struct packet p, int payload)
{
	for (int i = 0; i < payload; i++)
		p.bytes[p.length + i] = i * 7;
	p.length += payload;
	((struct iphdr *)(p.bytes + 14))->tot_len = htons(p.length - 14);
	return p;
}
static struct packet options(struct packet p)
{
	memmove(p.bytes + 14 + 28, p.bytes + 14 + 20, 20);
	memset(p.bytes + 14 + 20, 1, 8);
	((struct iphdr *)(p.bytes + 14))->ihl = 7;
	p.length += 8;
	return p;
}
static struct packet fragment(struct packet p)
{
	((struct iphdr *)(p.bytes + 14))->frag_off = htons(100);
	return p;
}

static __u8 after[3000];
static __u32 mark_after;
static int judge(const char *program, __u32 at, __u32 mark, struct packet p)
{
	struct __sk_buff in = { .ifindex = at, .mark = mark }, out = { 0 };
	LIBBPF_OPTS(bpf_test_run_opts, o, .data_in = p.bytes, .data_size_in = p.length, .data_out = after,
		    .data_size_out = sizeof after, .ctx_in = &in, .ctx_size_in = sizeof in, .ctx_out = &out,
		    .ctx_size_out = sizeof out);
	int failed = bpf_prog_test_run_opts(bpf_program__fd(bpf_object__find_program_by_name(object, program)), &o);
	if (failed) {
		printf("the kernel does not run it: %s\n", strerror(-failed));
		exit(1);
	}
	mark_after = out.mark;
	strays = kept = 0;
	ring_buffer__consume(reports);
	ring_buffer__consume(held);
	return (int)o.retval;
}
static int is_held(__u32 by, int port, struct packet p)
{
	return kept == 1 && holding.head.flow.caller_port == htons(port) && (int)holding.head.length == p.length &&
	       holding.head.said_by == by && !memcmp(holding.packet, p.bytes, p.length);
}
static void is(const char *what, int ok)
{
	printf("%s: %s\n", ok ? "pass" : "FAIL", what);
	bad += !ok;
}
static int hardware(int at, const char *ip)
{
	__u8 want[6] = { 2, 0 };
	__u32 a = inet_addr(ip);
	memcpy(want + 2, &a, 4);
	return !memcmp(after + at, want, 6);
}
static struct flow flow(int caller_port)
{
	return (struct flow){ .at = inet_addr(FAMILY),
			      .caller = inet_addr(CALLER),
			      .caller_port = htons(caller_port),
			      .port = htons(PORT) };
}
static void give(int caller_port, __u32 to, __u32 state)
{
	struct flow f = flow(caller_port);
	struct owner o = { to, state };
	bpf_map_update_elem(map("OWNERS"), &f, &o, 0);
}
static int owner(int caller_port, struct owner *o)
{
	struct flow f = flow(caller_port);
	return !bpf_map_lookup_elem(map("OWNERS"), &f, o);
}
static void homes(int doors, int hers)
{
	struct homes h = { { { door, doors }, { daughter, hers } } };
	bpf_map_update_elem(map("HOMES"), &door, &h, 0);
}
static int callers(int i)
{
	struct homes h;
	bpf_map_lookup_elem(map("HOMES"), &door, &h);
	return h.of[i].callers;
}
static void member(__u32 tap, const char *own)
{
	struct member m = { .door = door, .family = inet_addr(FAMILY), .own = inet_addr(own), .hardware = { 2, 0 } };
	memcpy(m.hardware + 2, &m.own, 4);
	bpf_map_update_elem(map("MEMBERS"), &tap, &m, 0);
}
// Read from /proc/net/dev, because /sys shows the links of the network namespace it was mounted in.
static long long sent(const char *to)
{
	char line[512], *at;
	long long n = -1;
	FILE *f = fopen("/proc/net/dev", "r");
	while (f && fgets(line, sizeof line, f))
		if ((at = strchr(line, ':')) && (*at = 0, !strcmp(line + strspn(line, " "), to)))
			sscanf(at + 1, "%*s %*s %*s %*s %*s %*s %*s %*s %*s %lld", &n);
	if (f)
		fclose(f);
	if (n < 0) {
		printf("no link %s\n", to);
		exit(1);
	}
	return n;
}
static void hear(__u32 first, __u32 second)
{
	struct hearing h = { { first, second } };
	bpf_map_update_elem(map("HEARING"), &door, &h, 0);
}
static __u64 counted(__u32 what)
{
	__u64 each[1024] = { 0 }, all = 0;
	bpf_map_lookup_elem(map("COUNTED"), &what, each);
	for (int i = 0; i < libbpf_num_possible_cpus(); i++)
		all += each[i];
	return all;
}
static int load(const char *file, int most)
{
	if (object) {
		ring_buffer__free(reports);
		ring_buffer__free(held);
		bpf_object__close(object);
	}
	object = bpf_object__open_file(file, 0);
	if (!object || (most && bpf_map__set_max_entries(bpf_object__find_map_by_name(object, "OWNERS"), most)) ||
	    bpf_object__load(object))
		return 0;
	reports = ring_buffer__new(map("STRAYS"), heard, 0, 0);
	held = ring_buffer__new(map("HELD"), hold, 0, 0);
	return reports && held;
}
static struct packet in(int port, int flags)
{
	return tcp(CALLER, port, FAMILY, PORT, flags);
}
static struct packet out(int port, int flags)
{
	return tcp(FAMILY, PORT, CALLER, port, flags);
}

int main(int count, char **words)
{
	if (count != 2 || !(door = if_nametoindex("door")) || !(daughter = if_nametoindex("daughter")))
		return 2;
	struct owner o;
	if (!load(words[1], 0))
		return 1;
	is("a tap that is no member's is left alone",
	   judge("to_guest", door, 0, in(1, ACK)) == NEXT && judge("from_guest", door, 0, out(1, ACK)) == NEXT);
	member(door, FAMILY);
	member(daughter, OWN);
	struct port named = { .door = door, .port = htons(PORT) };
	__u32 anybody = ANYBODY;
	bpf_map_update_elem(map("PORTS"), &named, &anybody, 0);
	give(10, daughter, LIVE);
	give(11, door, LIVE);
	give(12, door, GATED);
	give(13, daughter, GATED);

	printf("to_guest\n");
	is("what the daemon says goes in, even at the gate", judge("to_guest", door, MARK_DAEMON, in(12, ACK)) == NEXT);
	is("other addresses are not judged",
	   judge("to_guest", door, 0, tcp(CALLER, 10, "10.64.0.9", PORT, ACK)) == NEXT);
	is("an unknown connection goes to the first machine", judge("to_guest", door, 0, in(1, ACK)) == NEXT);
	is("a gated one is dropped",
	   judge("to_guest", door, 0, in(12, ACK)) == DROP && judge("to_guest", door, 0, in(13, ACK)) == DROP);
	struct packet small = with(in(12, ACK), 700), large = with(in(12, ACK), 2500);
	is("and the daemon gets it whole, a small one and a large one",
	   judge("to_guest", door, 0, small) == DROP && is_held(0, 12, small) &&
		   judge("to_guest", door, 0, large) == DROP && is_held(0, 12, large));
	is("the first machine's own goes in", judge("to_guest", door, 0, in(11, ACK)) == NEXT);
	is("the daughter's goes to her, by her hardware address",
	   judge("to_guest", door, 0, in(10, ACK)) == REDIRECT && hardware(0, OWN));
	is("also with IP options", judge("to_guest", door, 0, options(in(10, ACK))) == REDIRECT);
	is("a later fragment is not judged", judge("to_guest", door, 0, fragment(in(10, ACK))) == NEXT);
	is("a header that is cut short is not judged", judge("to_guest", door, 0, cut(in(10, ACK), 40)) == NEXT);
	is("without homes a newcomer is the first machine's, and nothing is written",
	   judge("to_guest", door, 0, in(20, SYN)) == NEXT && !owner(20, &o));
	homes(9, 0);
	is("a newcomer goes to who has the fewest callers", judge("to_guest", door, 0, in(21, SYN)) == REDIRECT &&
								    hardware(0, OWN) && owner(21, &o) &&
								    o.member == daughter && o.state == LIVE);
	is("the first machine's own is not dialed by an ACK", owner(11, &o) && !o.dialed);
	__u64 dialed = owner(21, &o) ? o.dialed : 0;
	judge("to_guest", door, 0, in(21, ACK));
	is("a newcomer's entry says when it dialed", dialed && owner(21, &o) && o.dialed == dialed);
	judge("to_guest", door, 0, in(21, SYN));
	is("and a SYN from the same port says it anew", owner(21, &o) && o.dialed > dialed && o.member == daughter);
	is("only on a named port", judge("to_guest", door, 0, tcp(CALLER, 22, FAMILY, 22, SYN)) == NEXT);
	is("and only with a SYN", judge("to_guest", door, 0, in(23, ACK)) == NEXT && !owner(23, &o));
	is("she has one more now, and it was counted once",
	   judge("to_guest", door, 0, in(21, SYN)) == REDIRECT && callers(0) == 9 && callers(1) == 1);
	homes(100, 0);
	int hers = 0, same = 1;
	for (int i = 0; i < 400; i++) {
		int first = judge("to_guest", door, 0, in(1000 + i, SYN));
		hers += first == REDIRECT;
		for (int again = 0; again < 4; again++)
			same &= judge("to_guest", door, 0, in(1000 + i, SYN)) == first;
	}
	is("a burst of 400 fills up the emptier one, then goes to both",
	   hers == 250 && callers(0) == 250 && callers(1) == 250);
	is("one who asks again is sent to the same", same);
	struct homes gone = { { { 4242, 0 } } };
	bpf_map_update_elem(map("HOMES"), &door, &gone, 0);
	is("a home that is no member is none", judge("to_guest", door, 0, in(24, SYN)) == NEXT && !owner(24, &o));

	homes(0, 100);
	__u32 to = daughter, wait = WAIT;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	is("a group's newcomer goes where the group is, though another has fewer",
	   judge("to_guest", door, 0, in(30, SYN)) == REDIRECT && hardware(0, OWN) && owner(30, &o) &&
		   o.member == daughter && o.dialed);
	to = door;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	is("also when that is the first machine",
	   judge("to_guest", door, 0, in(31, SYN)) == NEXT && owner(31, &o) && o.member == door);
	is("who dials again from a port whose entry is older than the group's move is a newcomer too",
	   judge("to_guest", door, 0, in(30, SYN)) == NEXT && owner(30, &o) && o.member == door && o.state == LIVE);
	is("one who is connected stays where they are",
	   judge("to_guest", door, 0, in(10, ACK)) == REDIRECT && owner(10, &o) && o.member == daughter);
	bpf_map_update_elem(map("PORTS"), &named, &wait, 0);
	is("while the group moves a newcomer waits, and the daemon has the packet",
	   judge("to_guest", door, 0, in(32, SYN)) == DROP && is_held(0, 32, in(32, SYN)) && !owner(32, &o));
	is("so does one with an old entry", judge("to_guest", door, 0, in(30, SYN)) == DROP && kept == 1);
	is("nobody else does",
	   judge("to_guest", door, 0, in(10, ACK)) == REDIRECT && judge("to_guest", door, 0, in(11, ACK)) == NEXT);
	to = daughter;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	is("a SYN does not lift a gate",
	   judge("to_guest", door, 0, in(12, SYN)) == DROP && owner(12, &o) && o.state == GATED && o.member == door);
	to = 4242;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	is("a group whose member is gone has no newcomers", judge("to_guest", door, 0, in(33, SYN)) == DROP);
	bpf_map_update_elem(map("PORTS"), &named, &anybody, 0);
	is("an error about her connection goes to her",
	   judge("to_guest", door, 0, error(ICMP_DEST_UNREACH, out(10, ACK))) == REDIRECT && hardware(0, OWN));
	is("one about the first machine's, or nobody's, goes in",
	   judge("to_guest", door, 0, error(ICMP_DEST_UNREACH, out(11, ACK))) == NEXT &&
		   judge("to_guest", door, 0, error(ICMP_DEST_UNREACH, out(1, ACK))) == NEXT);
	is("one about a gated connection is dropped",
	   judge("to_guest", door, 0, error(ICMP_DEST_UNREACH, out(12, ACK))) == DROP && !kept);
	is("an echo request is not an error", judge("to_guest", door, 0, error(ICMP_ECHO, out(10, ACK))) == NEXT);
	is("an error that is cut short is not judged",
	   judge("to_guest", door, 0, cut(error(ICMP_DEST_UNREACH, out(10, ACK)), 60)) == NEXT);

	printf("from_guest\n");
	is("what was handed over passes the door without its mark",
	   judge("from_guest", door, MARK_HANDED, out(10, ACK)) == NEXT && mark_after == 0);
	is("in her own name she says what she likes",
	   judge("from_guest", daughter, 0, tcp(OWN, 5, CALLER, 6, ACK)) == NEXT);
	is("gated is dropped, and nobody told", judge("from_guest", door, 0, out(12, ACK)) == DROP &&
							judge("from_guest", daughter, 0, out(13, ACK)) == DROP &&
							!strays);
	is("what the mother says there is lost", judge("from_guest", door, 0, out(12, ACK)) == DROP && !kept);
	struct packet hers_too = with(out(12, ACK), 900);
	is("what her daughter says there is held",
	   judge("from_guest", daughter, 0, hers_too) == DROP && is_held(daughter, 12, hers_too) && !strays);
	is("the first machine's own passes",
	   judge("from_guest", door, 0, out(11, ACK)) == NEXT && judge("from_guest", door, 0, out(1, ACK)) == NEXT);
	is("the daughter's is handed to the door in its name",
	   judge("from_guest", daughter, 0, out(10, ACK)) == REDIRECT && hardware(6, FAMILY) &&
		   mark_after == MARK_HANDED);
	is("a stray at the door is reported, with the number a reset needs",
	   judge("from_guest", door, 0, out(10, ACK)) == DROP && strays == 1 && last.member == door &&
		   last.acknowledged == htonl(4711) && last.flow.caller_port == htons(10));
	is("so is one in the daughter",
	   judge("from_guest", daughter, 0, out(1, ACK)) == DROP && strays == 1 && last.member == daughter);
	is("and a call her mother made",
	   judge("from_guest", daughter, 0, tcp("10.64.0.8", 5, CALLER, 6, ACK)) == DROP && strays == 1);
	is("a reset from a stray is dropped, and nobody told",
	   judge("from_guest", daughter, 0, out(1, RST)) == DROP && !strays);
	struct packet question = in(1, 0), echo = error(ICMP_ECHO, in(1, ACK));
	((struct ethhdr *)question.bytes)->h_proto = htons(ETH_P_ARP);
	is("one who is not isolated may call and ask",
	   judge("from_guest", daughter, 0, echo) == NEXT && judge("from_guest", daughter, 0, question) == NEXT);
	struct member alone;
	bpf_map_lookup_elem(map("MEMBERS"), &daughter, &alone);
	alone.isolated = 1;
	bpf_map_update_elem(map("MEMBERS"), &daughter, &alone, 0);
	is("one who is isolated calls nobody", judge("from_guest", daughter, 0, tcp(OWN, 5, CALLER, 6, SYN)) == DROP &&
						       judge("from_guest", daughter, 0, echo) == DROP && !strays);
	is("she may ask for a hardware address", judge("from_guest", daughter, 0, question) == NEXT);
	is("and her caller hears her", judge("from_guest", daughter, 0, out(10, ACK)) == REDIRECT &&
					       judge("to_guest", door, 0, in(10, ACK)) == REDIRECT);
	is("her strays are still found", judge("from_guest", daughter, 0, out(1, ACK)) == DROP && strays == 1);

	printf("a port whose newcomers say what they want\n");
	if (!load(words[1], 0))
		return 1;
	member(door, FAMILY);
	member(daughter, OWN);
	homes(0, 9);
	hear(daughter, door);
	to = ASKS;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	give(10, daughter, LIVE);
	give(11, door, LIVE);
	long long before = sent("daughter");
	int in_too = judge("to_guest", door, 0, in(50, SYN)) == NEXT;
	is("a SYN goes to every member", in_too && hardware(0, FAMILY) && sent("daughter") == before + 1);
	is("and is written down nowhere, but counted", !owner(50, &o) && !kept && counted(DIALED) == 1);
	is("the one who is furthest behind answers, in the family's name",
	   judge("from_guest", daughter, 0, out(50, SYN | ACK)) == REDIRECT && hardware(6, FAMILY) &&
		   mark_after == MARK_HANDED);
	is("the others' answers are dropped, and nobody told",
	   judge("from_guest", door, 0, out(50, SYN | ACK)) == DROP && !strays);
	hear(door, daughter);
	is("also when that is the first machine",
	   judge("from_guest", door, 0, out(50, SYN | ACK)) == NEXT &&
		   judge("from_guest", daughter, 0, out(50, SYN | ACK)) == DROP && !strays);
	is("one who refuses is heard only if she answers",
	   judge("from_guest", door, 0, out(50, RST | ACK)) == NEXT &&
		   judge("from_guest", daughter, 0, out(50, RST | ACK)) == DROP && !strays);
	struct begins begins = { 0 };
	struct flow silent = flow(50), older = flow(50);
	is("where a caller's words will begin is known from their SYN",
	   !bpf_map_lookup_elem(map("BEGINS"), &older, &begins) && begins.number == htonl(1235) && begins.dialed &&
		   !begins.way);
	is("an ACK that says nothing goes to nobody",
	   judge("to_guest", door, 0, in(50, ACK)) == DROP && !kept && !owner(50, &o));
	is("nor does it change that number: one that only shows they are still there has the one before",
	   !bpf_map_lookup_elem(map("BEGINS"), &silent, &begins) && begins.number == htonl(1235));
	__u32 way = begins.way;
	usleep(2000);
	judge("to_guest", door, 0, in(50, ACK));
	is("but the first one says how long the way is, and what comes later does not",
	   way && way < 1000000 && !bpf_map_lookup_elem(map("BEGINS"), &silent, &begins) && begins.way == way);
	bpf_map_delete_elem(map("BEGINS"), &silent);
	judge("to_guest", door, 0, in(50, ACK));
	is("when a flood has pushed it out it is known from an ACK",
	   !bpf_map_lookup_elem(map("BEGINS"), &silent, &begins) && begins.number == htonl(1234) && !begins.dialed &&
		   !begins.way);
	is("nor does a reset", judge("to_guest", door, 0, in(50, RST)) == DROP && !kept);
	struct packet asks = with(in(50, ACK), 30);
	is("the first words go to the daemon",
	   judge("to_guest", door, 0, asks) == DROP && is_held(0, 50, asks) && !owner(50, &o));
	struct packet leaves = in(50, ACK | FIN);
	is("so does the end of one who said nothing",
	   judge("to_guest", door, 0, leaves) == DROP && is_held(0, 50, leaves));
	give(50, daughter, COMING);
	is("while the daemon passes them on, what the caller says next waits",
	   judge("to_guest", door, 0, asks) == DROP && is_held(0, 50, asks));
	struct packet refuses = out(50, RST);
	is("a refusal of hers goes to the daemon, and changes nothing",
	   judge("from_guest", daughter, 0, refuses) == DROP && is_held(daughter, 50, refuses) && !strays &&
		   owner(50, &o) && o.state == COMING);
	is("her answer to the SYN, when that comes only now, is dropped: they have another's, and it says nothing "
	   "about the words",
	   judge("from_guest", daughter, 0, out(50, SYN | ACK)) == DROP && !kept && !strays && owner(50, &o) &&
		   o.state == COMING);
	is("her answer passes",
	   judge("from_guest", daughter, 0, out(50, ACK)) == REDIRECT && mark_after == MARK_HANDED);
	is("and with that she has the connection: the caller reaches her as any other",
	   owner(50, &o) && o.state == LIVE && judge("to_guest", door, 0, asks) == REDIRECT);
	is("from then on what she refuses is refused", judge("from_guest", daughter, 0, refuses) == REDIRECT && !kept);
	is("who has an owner is led to her", judge("to_guest", door, 0, in(10, ACK)) == REDIRECT && hardware(0, OWN) &&
						     judge("to_guest", door, 0, in(11, ACK)) == NEXT);
	before = sent("daughter");
	is("one who dials from a port that has an entry is the daemon's to look at",
	   judge("to_guest", door, 0, in(10, SYN)) == DROP && is_held(0, 10, in(10, SYN)) &&
		   sent("daughter") == before && owner(10, &o) && !o.dialed);
	is("a stray is found here too", judge("from_guest", door, 0, out(10, ACK)) == DROP && strays == 1);
	is("another port is as it was", judge("to_guest", door, 0, tcp(CALLER, 22, FAMILY, 22, SYN)) == NEXT &&
						judge("to_guest", door, 0, tcp(CALLER, 22, FAMILY, 22, ACK)) == NEXT &&
						sent("daughter") == before);
	hear(door, 4242);
	is("a member who is gone hears nothing, and the others do", judge("to_guest", door, 0, in(51, SYN)) == NEXT);

	// The same with room for one connection only, and that one taken.
	printf("a full table\n");
	if (!load(words[1], 1))
		return 1;
	member(door, FAMILY);
	member(daughter, OWN);
	homes(9, 0);
	give(10, daughter, LIVE);
	to = daughter;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	is("a newcomer to a daughter's group is dropped, not left with the mother",
	   judge("to_guest", door, 0, in(40, SYN)) == DROP && !owner(40, &o));
	is("and counted", counted(NO_ROOM) == 1);
	is("who is connected stays connected", judge("to_guest", door, 0, in(10, ACK)) == REDIRECT &&
						       judge("to_guest", door, 0, in(10, SYN)) == REDIRECT &&
						       judge("from_guest", daughter, 0, out(10, ACK)) == REDIRECT);
	to = door;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	is("one to a group the mother has is hers all the same",
	   judge("to_guest", door, 0, in(41, SYN)) == NEXT && !owner(41, &o));
	is("one who dials again from a port that has an entry needs no other",
	   judge("to_guest", door, 0, in(10, SYN)) == NEXT && owner(10, &o) && o.member == door);
	bpf_map_update_elem(map("PORTS"), &named, &anybody, 0);
	is("one without a group stays with the mother",
	   judge("to_guest", door, 0, in(42, SYN)) == NEXT && !owner(42, &o) && counted(NO_ROOM) == 1);
	to = daughter;
	bpf_map_update_elem(map("PORTS"), &named, &to, 0);
	struct flow done = flow(10);
	bpf_map_delete_elem(map("OWNERS"), &done);
	is("once there is room, the one who was dropped asks again and is led to the group",
	   judge("to_guest", door, 0, in(40, SYN)) == REDIRECT && hardware(0, OWN) && owner(40, &o) &&
		   o.member == daughter);
	printf(bad ? "%d failed\n" : "pass\n", bad);
	return bad > 0;
}
