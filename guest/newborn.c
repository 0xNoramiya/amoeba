// SPDX-License-Identifier: Apache-2.0
// What a daughter does before any packet may reach it. In the product this runs in the guest service, on virtax's
// after-start-from-point hook, once init has given the daughter an address of its own.
//
//   newborn hold A.B.C.D      hold the family address, and for now every other address a copied socket has
//   newborn release A.B.C.D   once the strays are reset: give up all of these except the family address
//   newborn fresh             make every process draw randomness of its own again
//   newborn sockets           print every established or half-closed IPv4 connection, also those listed in tcp6
#define _GNU_SOURCE
#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
#include <arpa/inet.h>
#include <linux/if_addr.h>
#include <linux/netlink.h>
#include <linux/rtnetlink.h>

static int put(const char *path, const char *text)
{
	int fd = open(path, O_WRONLY), done = fd >= 0 && write(fd, text, strlen(text)) > 0;
	if (fd >= 0)
		close(fd);
	return done ? 0 : -1;
}

static int on_lo(int kind, struct in_addr ip)
{
	struct {
		struct nlmsghdr h;
		struct ifaddrmsg a;
		char rest[32];
	} ask = { .h = { .nlmsg_type = kind,
			 .nlmsg_flags =
				 NLM_F_REQUEST | NLM_F_ACK | (kind == RTM_NEWADDR ? NLM_F_CREATE | NLM_F_REPLACE : 0) },
		  .a = { .ifa_family = AF_INET, .ifa_prefixlen = 32, .ifa_scope = RT_SCOPE_UNIVERSE, .ifa_index = 1 } };
	int at = NLMSG_LENGTH(sizeof ask.a);
	for (int which = IFA_ADDRESS; which <= IFA_LOCAL; which++) {
		struct rtattr *r = (void *)((char *)&ask + at);
		r->rta_type = which;
		r->rta_len = RTA_LENGTH(4);
		memcpy(RTA_DATA(r), &ip, 4);
		at += RTA_SPACE(4);
	}
	ask.h.nlmsg_len = at;
	struct {
		struct nlmsghdr h;
		struct nlmsgerr e;
		char rest[256];
	} answer;
	int fd = socket(AF_NETLINK, SOCK_RAW, NETLINK_ROUTE), error = EIO;
	if (send(fd, &ask, at, 0) == at && recv(fd, &answer, sizeof answer, 0) > 0)
		error = -answer.e.error;
	close(fd);
	return error;
}

// Whether the machine has this address, on lo only or on any link.
static int has(struct in_addr ip, int lo_only)
{
	struct ifaddrs *all, *i;
	int found = 0;
	if (getifaddrs(&all))
		return 0;
	for (i = all; i; i = i->ifa_next)
		if (i->ifa_addr && i->ifa_addr->sa_family == AF_INET &&
		    ((struct sockaddr_in *)i->ifa_addr)->sin_addr.s_addr == ip.s_addr &&
		    (!lo_only || !strcmp(i->ifa_name, "lo")))
			found = 1;
	freeifaddrs(all);
	return found;
}

static void each_socket(void (*with)(struct in_addr, unsigned, struct in_addr, unsigned));
static int held;
static void hold_end(struct in_addr here, unsigned port, struct in_addr there, unsigned far)
{
	(void)port;
	(void)there;
	(void)far;
	if (has(here, 0))
		return;
	int error = on_lo(RTM_NEWADDR, here);
	if (error)
		fprintf(stderr, "holding %s: %s\n", inet_ntoa(here), strerror(error));
	else
		held++;
}

// The ARP rule comes first, then the address. With arp_announce at 2 the kernel asks for its gateway from the link's
// own address. If it asked from the family address, virtax would drop the question as spoofed, and the daughter could
// not send.
//
// The copy of a call the mother made has the mother's own address, which the daughter does not have. Such a socket
// cannot send, so it would never learn that it is dead. We hold its address until it has been reset.
static int hold(const char *text)
{
	struct in_addr family;
	if (!inet_aton(text, &family))
		return 2;
	if (put("/proc/sys/net/ipv4/conf/all/arp_announce", "2")) {
		perror("arp_announce");
		return 1;
	}
	int error = has(family, 0) ? 0 : on_lo(RTM_NEWADDR, family);
	if (error) {
		fprintf(stderr, "the family's address: %s\n", strerror(error));
		return 1;
	}
	each_socket(hold_end);
	printf("holds %s and %d more for now\n", text, held);
	return 0;
}

static int release(const char *text)
{
	struct in_addr family;
	struct ifaddrs *all, *i;
	int gone = 0;
	if (!inet_aton(text, &family) || getifaddrs(&all))
		return 2;
	for (i = all; i; i = i->ifa_next) {
		if (!i->ifa_addr || i->ifa_addr->sa_family != AF_INET || strcmp(i->ifa_name, "lo"))
			continue;
		struct in_addr ip = ((struct sockaddr_in *)i->ifa_addr)->sin_addr;
		if (ip.s_addr != family.s_addr && (ntohl(ip.s_addr) >> 24) != 127 && !on_lo(RTM_DELADDR, ip))
			gone++;
	}
	freeifaddrs(all);
	printf("let go of %d\n", gone);
	return 0;
}

// OpenSSL 3 reseeds a generator when the pid stored in it is not the pid of the process. This is its guard against
// fork(2). A copied machine keeps every pid, so the guard never fires, and both machines continue to draw the same
// bytes. This finds the generators (PROV_DRBG, providers/implementations/rands/drbg_local.h) by the shape of the fields
// around that pid, and changes the pid in each. The fields from fork_id on:
struct drbg {
	int32_t fork_id;
	uint16_t flags, _p0;
	uint32_t strength, _p1;
	uint64_t max_request, min_entropy, max_entropy, min_nonce, max_nonce, max_pers, max_adin;
	uint32_t generated, reseed_interval;
	int64_t reseed_time, reseed_time_interval;
};

static int is_drbg(const struct drbg *d, int pid, time_t now)
{
	return d->fork_id == pid && (d->strength == 128 || d->strength == 192 || d->strength == 256) &&
	       d->max_request == 1 << 16 && d->min_entropy >= 16 && d->min_entropy <= 1024 &&
	       d->max_entropy == INT32_MAX && d->reseed_interval && d->reseed_interval <= 1 << 24 &&
	       d->reseed_time > 0 && d->reseed_time <= now + 86400 && d->reseed_time_interval >= 0 &&
	       d->reseed_time_interval <= 1 << 20;
}

static int pid_inside(int pid)
{
	char path[64], line[256];
	int inside = pid;
	snprintf(path, sizeof path, "/proc/%d/status", pid);
	FILE *f = fopen(path, "r");
	while (f && fgets(line, sizeof line, f))
		if (!strncmp(line, "NStgid:", 7)) {
			char *last = strrchr(line, '\t');
			if (last)
				inside = atoi(last + 1);
		}
	if (f)
		fclose(f);
	return inside;
}

// Whether a process has memory. A kernel thread has none, and neither has a process that has ended.
static int has_memory(int pid)
{
	char path[64], line[256];
	int found = 0;
	snprintf(path, sizeof path, "/proc/%d/status", pid);
	FILE *f = fopen(path, "r");
	while (f && fgets(line, sizeof line, f))
		found |= !strncmp(line, "VmSize:", 7);
	if (f)
		fclose(f);
	return found;
}

// How many pages from `at` on hold nothing: never touched, or forbidden by the program to itself (bits 63, 62 and 58 of
// /proc/PID/pagemap). Any other page that cannot be read may hold a generator.
static unsigned long nothing(int pid, unsigned long at)
{
	char path[64];
	uint64_t said[512];
	unsigned long pages = 0;
	snprintf(path, sizeof path, "/proc/%d/pagemap", pid);
	int fd = open(path, O_RDONLY);
	ssize_t got = fd < 0 ? 0 : pread(fd, said, sizeof said, at / 4096 * 8);
	while ((ssize_t)((pages + 1) * 8) <= got && (!(said[pages] >> 62) || said[pages] >> 58 & 1))
		pages++;
	if (fd >= 0)
		close(fd);
	return pages;
}

static void freshen(int pid, int *wiped, int *generators, int *stale)
{
	char path[64], line[512];
	static char piece[1 << 20];
	int missed = 0;
	if (!has_memory(pid))
		return;
	snprintf(path, sizeof path, "/proc/%d/mem", pid);
	int mem = open(path, O_RDWR), inside = pid_inside(pid);
	time_t now = time(0);
	snprintf(path, sizeof path, "/proc/%d/smaps", pid);
	FILE *maps = fopen(path, "r");
	unsigned long from = 0, to = 0;
	int ours = 0;
	while (mem >= 0 && maps && fgets(line, sizeof line, maps)) {
		unsigned long a, b, inode;
		char perms[8];
		if (sscanf(line, "%lx-%lx %7s %*x %*s %lu", &a, &b, perms, &inode) == 4) {
			from = a;
			to = b;
			ours = perms[0] == 'r' && perms[1] == 'w' && perms[3] == 'p' && !inode;
		} else if (ours && !strncmp(line, "VmFlags:", 8)) {
			// A page that fork(2) would have wiped, which is how a library learns that it is a copy.
			if (strstr(line, " wf")) {
				memset(piece, 0, sizeof piece);
				for (unsigned long at = from; at < to; at += sizeof piece)
					if (pwrite(mem, piece, to - at < sizeof piece ? to - at : sizeof piece, at) > 0)
						++*wiped;
					else
						missed = 1;
				continue;
			}
			for (unsigned long at = from; at < to;) {
				ssize_t got = pread(mem, piece, to - at < sizeof piece ? to - at : sizeof piece, at);
				if (got <= 0) {
					unsigned long pages = nothing(pid, at);
					if (!pages) {
						missed = 1;
						break;
					}
					at = (at / 4096 + pages) * 4096;
					continue;
				}
				for (ssize_t i = 0; i + (ssize_t)sizeof(struct drbg) <= got; i += 8)
					if (is_drbg((void *)(piece + i), inside, now)) {
						int32_t other = 0;
						if (pwrite(mem, &other, sizeof other, at + i) == sizeof other)
							++*generators;
						else
							missed = 1;
					}
				// The pieces overlap, so that a generator across two of them is whole in one.
				ssize_t overlap = sizeof(struct drbg) - 8;
				at += at + got == to || got <= overlap ? got : got - overlap;
			}
		}
	}
	if (mem < 0 || !maps || missed)
		if (has_memory(pid)) {
			fprintf(stderr, "process %d may draw what it draws in the other machine\n", pid);
			++*stale;
		}
	if (maps)
		fclose(maps);
	if (mem >= 0)
		close(mem);
}

static int fresh(void)
{
	struct timespec a, b;
	int processes = 0, wiped = 0, generators = 0, stale = 0;
	clock_gettime(CLOCK_MONOTONIC, &a);
	DIR *all = opendir("/proc");
	struct dirent *entry;
	while (all && (entry = readdir(all)))
		if (isdigit(entry->d_name[0]) && atoi(entry->d_name) != getpid()) {
			processes++;
			freshen(atoi(entry->d_name), &wiped, &generators, &stale);
		}
	clock_gettime(CLOCK_MONOTONIC, &b);
	printf("processes=%d wiped=%d generators=%d ms=%.1f\n", processes, wiped, generators,
	       (b.tv_sec - a.tv_sec) * 1e3 + (b.tv_nsec - a.tv_nsec) / 1e6);
	return stale > 0;
}

static void sockets_of(const char *path, int mapped, void (*with)(struct in_addr, unsigned, struct in_addr, unsigned))
{
	FILE *f = fopen(path, "r");
	char line[512];
	while (f && fgets(line, sizeof line, f)) {
		unsigned l[4], r[4], lp, rp, state;
		if (mapped ? sscanf(line, " %*d: %8x%8x%8x%8x:%x %8x%8x%8x%8x:%x %x", l, l + 1, l + 2, l + 3, &lp, r,
				    r + 1, r + 2, r + 3, &rp, &state) != 11 ||
				     l[2] != 0xffff0000
			   : sscanf(line, " %*d: %8x:%x %8x:%x %x", l + 3, &lp, r + 3, &rp, &state) != 5)
			continue;
		// Established, or closing while one side may still send (1, 4, 5, 8). Connections over loopback are
		// left out.
		if ((state != 1 && state != 4 && state != 5 && state != 8) || (ntohl(l[3]) >> 24) == 127)
			continue;
		with((struct in_addr){ l[3] }, lp, (struct in_addr){ r[3] }, rp);
	}
	if (f)
		fclose(f);
}

static void each_socket(void (*with)(struct in_addr, unsigned, struct in_addr, unsigned))
{
	sockets_of("/proc/net/tcp", 0, with);
	sockets_of("/proc/net/tcp6", 1, with);
}

static void print(struct in_addr here, unsigned port, struct in_addr there, unsigned far)
{
	char a[16];
	strcpy(a, inet_ntoa(here));
	printf("%s:%u %s:%u\n", a, port, inet_ntoa(there), far);
}

int main(int count, char **words)
{
	if (count == 3 && !strcmp(words[1], "hold"))
		return hold(words[2]);
	if (count == 3 && !strcmp(words[1], "release"))
		return release(words[2]);
	if (count == 2 && !strcmp(words[1], "fresh"))
		return fresh();
	if (count == 2 && !strcmp(words[1], "sockets")) {
		each_socket(print);
		return 0;
	}
	fprintf(stderr, "newborn hold A.B.C.D | release A.B.C.D | fresh | sockets\n");
	return 2;
}
