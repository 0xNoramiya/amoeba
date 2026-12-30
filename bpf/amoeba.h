/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
/* Shared by the programs and the daemon. Addresses and ports are in network order. */
#ifndef AMOEBA_H
#define AMOEBA_H
#include <linux/types.h>

#define MARK_DAEMON 0x0a3eba01 /* a packet from the daemon to a machine */
#define MARK_HANDED 0x0a3eba02 /* a daughter's packet, redirected to the door */

struct member {
	__u32 door;   /* the first machine's tap */
	__u32 family; /* the address all members hold */
	__u32 own;    /* the address virtax gave this member; for the first machine, the family's */
	__u8 hardware[6];
	__u8 isolated; /* may send only ARP and packets to its own callers */
	__u8 _pad;
};
/* Per door: the members that take newcomers, and how many callers each has. The program increments the counts, the
 * daemon corrects them. */
#define MOST_HOMES 32
struct home {
	__u32 tap, callers;
};
struct homes {
	struct home of[MOST_HOMES];
}; /* the first entry without a tap ends the list */
struct port {
	__u32 door;
	__u16 port, _pad;
}; /* a port the operator named: its connections may move */
/* Which member gets the newcomers to a port. ANYBODY: the one with the fewest callers. WAIT: none for now, because the
 * group is moving. ASKS: the one that has the group the caller asks for, which is unknown until the caller sends data.
 * Any other value is the tap of the member that has the port's group. */
enum { ANYBODY = 0 };
#define WAIT 0xffffffff
#define ASKS 0xfffffffe
/* Per door: the members that receive every SYN to a port with ASKS, up to the first 0. The first one answers it: the
 * member whose clock is furthest behind. All members share the secret of the SYN cookies, so none has to know which one
 * answered. */
struct hearing {
	__u32 tap[MOST_HOMES];
};
struct flow {
	__u32 at, caller;
	__u16 caller_port, port;
}; /* at: the address of the machine's end */
/* A caller that has sent no data yet at a port with ASKS. dialed: when its SYN came, or 0 if unknown. way: how many
 * microseconds it took to acknowledge the answer, which is the round-trip time. number: the sequence number of its
 * first byte. */
struct begins {
	__u64 dialed;
	__u32 way;
	__be32 number;
};
/* COMING: the daemon has passed on the caller's first data, and the member has not answered yet. Until it does, the
 * caller's other packets go through the daemon too: one that overtakes the first data finds no connection and is
 * refused. The member's refusal also goes to the daemon, which sends the first data again before it accepts one. */
enum { LIVE = 0, GATED = 1, COMING = 2 };
/* dialed: when the caller last sent a SYN, because ports are used again. group: what the caller asked for at a port
 * with ASKS, as a number the daemon computes. 0 at any other port. */
struct owner {
	__u32 member, state;
	__u64 dialed, group;
};
/* The key of GROUPS: a group that callers ask for. The value is the tap of the member that has it. The programs do not
 * read that map: the daemon keeps it here, so that it survives a restart. */
struct group {
	__u32 door, _pad;
	__u64 group;
};
struct stray {
	struct flow flow;
	__u32 member, acknowledged;
};
/* A packet that was held, from its Ethernet header on. A program can only reserve a constant size, so there are two:
 * for a packet as it is on a wire, and for one the host has yet to segment. `said_by` is the tap of the machine that
 * sent it, or 0 for a caller. */
struct held {
	struct flow flow;
	__u32 length, said_by;
	__u8 packet[];
};
enum { HELD_SMALL = 1600, HELD_LARGE = 65600 };
enum { GATED_IN, GATED_OUT, STEERED_IN, STEERED_OUT, STRAYED, NO_MEMBER, KEPT_IN, NO_ROOM, DIALED, COUNTS };
#endif
