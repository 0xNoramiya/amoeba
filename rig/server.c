// SPDX-License-Identifier: Apache-2.0
// server [UPSTREAM [WORK [MIB [LIMIT]]]]: the server in the machine that is divided. It knows nothing about Amoeba.
//   7000  each connection has a running hash of everything it received, and is sent numbered ticks
//   7002  the same, but the server never sends first: connections there can be silent forever
//   7001  prints the server's counts and closes
// It also keeps one connection to UPSTREAM:9000, with a numbered heartbeat, and calls again when it breaks. UPSTREAM is
// 10.64.0.1 unless given, and - for no such connection. WORK is processor time for each request, in us. MIB is memory
// that it fills and keeps, for a program that holds a lot.
// With LIMIT it works on that memory: every 250 ms it takes a turn that writes to each page four times. If the next
// turn has not begun LIMIT seconds later, or as many as the file /limit says, the server ends itself, as game servers
// do. It prints how long every turn of half a second or more took.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/tcp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <sys/timerfd.h>
#include <time.h>
#include <unistd.h>
struct msg {
	uint32_t magic, kind;
	uint64_t n, hash;
	uint8_t pad[40];
};
struct conn {
	int fd, quiet, have;
	uint8_t in[64];
	uint64_t n, hash, push;
	struct conn *next, *prev;
};
static struct conn *all;
static long active, quiet_, resets, closed_;
static int e, up = -1, upstate;
static uint64_t beat, broke;
static const char *upstream = "10.64.0.1";
static uint64_t fnv(uint64_t h, const uint8_t *p, int l)
{
	for (int i = 0; i < l; i++) {
		h ^= p[i];
		h *= 1099511628211ULL;
	}
	return h;
}
static void drop(struct conn *c, int reset)
{
	if (c->prev)
		c->prev->next = c->next;
	else
		all = c->next;
	if (c->next)
		c->next->prev = c->prev;
	close(c->fd);
	if (c->quiet)
		quiet_--;
	else
		active--;
	if (reset)
		resets++;
	else
		closed_++;
	free(c);
}
static int say(struct conn *c, uint32_t kind, uint64_t n, uint64_t h)
{
	struct msg m = { 0x43454c4c, kind, n, h, { 0 } };
	return send(c->fd, &m, sizeof m, MSG_NOSIGNAL) == sizeof m ? 0 : -1;
}
static int listener(int port)
{
	int s = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0), one = 1;
	setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, 4);
	struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(port) };
	if (bind(s, (void *)&a, sizeof a) || listen(s, 1024)) {
		perror("listen");
		exit(1);
	}
	return s;
}
static void watch(int fd, void *p, int what)
{
	struct epoll_event ev = { .events = what, .data.ptr = p };
	epoll_ctl(e, EPOLL_CTL_ADD, fd, &ev);
}
static int U;
static long work;
// Processor time and not elapsed time: a machine that gets less of the processor must not do less work.
static void toil(void)
{
	struct timespec a, b;
	clock_gettime(CLOCK_THREAD_CPUTIME_ID, &a);
	do
		clock_gettime(CLOCK_THREAD_CPUTIME_ID, &b);
	while ((b.tv_sec - a.tv_sec) * 1000000 + (b.tv_nsec - a.tv_nsec) / 1000 < work);
}
static volatile uint64_t *much;
static size_t words_of_it;
static int limit;
static void enough(int s)
{
	(void)s;
	static const char why[] = "a turn took too long: the server ends itself\n";
	if (write(1, why, sizeof why - 1) < 0) {
	}
	_exit(1);
}
static void turn(void)
{
	struct timespec a, b;
	clock_gettime(CLOCK_REALTIME, &a);
	FILE *said = fopen("/limit", "r");
	if (said) {
		if (fscanf(said, "%d", &limit) != 1)
			limit = 0;
		fclose(said);
	}
	alarm(limit);
	for (int round = 0; round < 4; round++)
		for (size_t i = 0; i < words_of_it; i += 512)
			much[i]++;
	clock_gettime(CLOCK_REALTIME, &b);
	long ms = (b.tv_sec - a.tv_sec) * 1000 + (b.tv_nsec - a.tv_nsec) / 1000000;
	if (ms >= 500) {
		printf("a turn of %ld ms, begun at %ld.%03ld\n", ms, a.tv_sec, a.tv_nsec / 1000000);
		fflush(stdout);
	}
}
static void call_out(void)
{
	if (*upstream == '-')
		return;
	struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(9000) };
	inet_pton(AF_INET, upstream, &a.sin_addr);
	up = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
	connect(up, (void *)&a, sizeof a);
	upstate = 0;
	watch(up, &U, EPOLLIN | EPOLLERR | EPOLLHUP);
}
static void up_broke(void)
{
	close(up);
	up = -1;
	broke++;
}
int main(int count, char **words)
{
	if (count > 1)
		upstream = words[1];
	if (count > 2)
		work = atol(words[2]);
	if (count > 3) {
		size_t all = atol(words[3]) << 17;
		uint64_t x = 88172645463325252ULL;
		much = malloc(all * 8);
		words_of_it = all;
		if (!much) {
			perror("malloc");
			return 1;
		}
		for (size_t i = 0; i < all; i++) {
			x ^= x << 13;
			x ^= x >> 7;
			x ^= x << 17;
			much[i] = x;
		}
	}
	if (count > 4) {
		limit = atoi(words[4]);
		signal(SIGALRM, enough);
	}
	e = epoll_create1(0);
	int L = listener(7000), Q = listener(7002), S = listener(7001),
	    T = timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK);
	struct itimerspec it = { { 0, 250000000 }, { 0, 250000000 } };
	timerfd_settime(T, 0, &it, 0);
	watch(L, &L, EPOLLIN);
	watch(Q, &Q, EPOLLIN);
	watch(S, &S, EPOLLIN);
	watch(T, &T, EPOLLIN);
	for (;;) {
		struct epoll_event es[256];
		int n = epoll_wait(e, es, 256, -1), tick = 0;
		for (int i = 0; i < n; i++) {
			void *p = es[i].data.ptr;
			if (p == &L || p == &Q) {
				int fd;
				while ((fd = accept4(*(int *)p, 0, 0, SOCK_NONBLOCK)) >= 0) {
					int one = 1;
					setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, 4);
					struct conn *c = calloc(1, sizeof *c);
					c->fd = fd;
					c->quiet = p == &Q;
					c->hash = 14695981039346656037ULL;
					c->next = all;
					if (all)
						all->prev = c;
					all = c;
					if (c->quiet)
						quiet_++;
					else
						active++;
					watch(fd, c, EPOLLIN);
				}
			} else if (p == &S) {
				int fd;
				while ((fd = accept4(S, 0, 0, 0)) >= 0) {
					struct sockaddr_in me = { 0 };
					socklen_t l = sizeof me;
					if (up >= 0)
						getsockname(up, (void *)&me, &l);
					char b[256];
					int k = snprintf(b, 256,
							 "talking=%ld quiet=%ld resets=%ld closed=%ld upstream_from=%s "
							 "upstream_broke=%lu beat=%lu\n",
							 active, quiet_, resets, closed_,
							 up >= 0 ? inet_ntoa(me.sin_addr) : "none", broke, beat);
					if (write(fd, b, k) < 0) {
					}
					close(fd);
				}
			} else if (p == &T) {
				uint64_t x;
				if (read(T, &x, 8) < 0) {
				}
				tick = 1;
			} else if (p == &U) {
				char b[512];
				ssize_t r = recv(up, b, sizeof b, 0);
				if (r == 0 || (r < 0 && errno != EAGAIN))
					up_broke();
			} else {
				struct conn *c = p;
				for (;;) {
					ssize_t r = recv(c->fd, c->in + c->have, 64 - c->have, 0);
					if (r == 0) {
						drop(c, 0);
						break;
					}
					if (r < 0) {
						if (errno == EAGAIN)
							break;
						drop(c, 1);
						break;
					}
					c->have += r;
					if (c->have == 64) {
						c->have = 0;
						if (work)
							toil();
						c->hash = fnv(c->hash, c->in, 64);
						c->n++;
						if (say(c, 1, c->n, c->hash) < 0 && errno != EAGAIN) {
							drop(c, 1);
							break;
						}
					}
				}
			}
		}
		if (tick && limit)
			turn();
		if (tick) {
			for (struct conn *c = all; c;) {
				struct conn *next = c->next;
				if (!c->quiet) {
					if (say(c, 2, c->push + 1, 0) == 0)
						c->push++;
					else if (errno != EAGAIN)
						drop(c, 1);
				}
				c = next;
			}
			if (up < 0)
				call_out();
			else {
				uint64_t b[2] = { ++beat, 0 };
				ssize_t r = send(up, b, 16, MSG_NOSIGNAL);
				if (r < 0) {
					beat--;
					if (errno != EAGAIN && errno != ENOTCONN && errno != EINPROGRESS)
						up_broke();
				}
			}
		}
	}
}
