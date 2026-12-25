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
	__u8 _pad[2];
};
/* Of a door: who takes newcomers, and how many callers each has. The program counts them up, the daemon sets them right. */
#define MOST_HOMES 32
struct home { __u32 tap, callers; };
struct homes { struct home of[MOST_HOMES]; }; /* the first without a tap ends them */
struct port { __u32 door; __u16 port, _pad; }; /* a port the owner named: its connections may move */
struct flow { __u32 at, caller; __u16 caller_port, port; }; /* at: the machine's end */
enum { LIVE = 0, GATED = 1 };
struct owner { __u32 member, state; __u64 dialed; }; /* dialed: when the caller last sent a SYN. A port is used again */
struct stray { struct flow flow; __u32 member, acknowledged; };
enum { GATED_IN, GATED_OUT, STEERED_IN, STEERED_OUT, STRAYED, NO_MEMBER, COUNTS };
#endif
