/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
/* What the programs and the daemon both know. Addresses and ports are in network order. */
#ifndef AMOEBA_H
#define AMOEBA_H
#include <linux/types.h>

#define MARK_DAEMON 0x0a3eba01 /* said by the daemon to a guest */
#define MARK_HANDED 0x0a3eba02 /* a daughter's answer, handed to the door */

struct member {
	__u32 door;      /* the first machine's tap */
	__u32 family;    /* the address every member holds */
	__u32 own;       /* the address virtax gave this one; the family's, for the first */
	__u8 hardware[6];
	__u8 isolated;   /* says nothing but ARP and what callers of hers hear */
	__u8 _pad;
};
/* Of a door: who takes newcomers, and how many callers each has. The program counts them up, the daemon sets them right. */
#define MOST_HOMES 32
struct home { __u32 tap, callers; };
struct homes { struct home of[MOST_HOMES]; }; /* the first without a tap ends them */
struct port { __u32 door; __u16 port, _pad; }; /* a port the owner named: its connections may move */
/* Who gets its newcomers: whoever has the fewest callers, or one member's tap when the port is a group's, or nobody for
 * now, because the group is moving. */
enum { ANYBODY = 0 };
#define WAIT 0xffffffff
struct flow { __u32 at, caller; __u16 caller_port, port; }; /* at: the machine's end */
enum { LIVE = 0, GATED = 1 };
struct owner { __u32 member, state; __u64 dialed; }; /* dialed: when the caller last sent a SYN. A port is used again */
struct stray { struct flow flow; __u32 member, acknowledged; };
/* A packet that came while the gate was shut, from its Ethernet header on. In two sizes, since a program has to know how
 * much it takes: a packet as it is on a wire, and one the host has yet to cut. `said_by` is a machine's tap, or 0 when a
 * caller said it. */
struct held { struct flow flow; __u32 length, said_by; __u8 packet[]; };
enum { HELD_SMALL = 1600, HELD_LARGE = 65600 };
enum { GATED_IN, GATED_OUT, STEERED_IN, STEERED_OUT, STRAYED, NO_MEMBER, KEPT_IN, NO_ROOM, COUNTS };
#endif
