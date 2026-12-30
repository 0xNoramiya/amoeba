// SPDX-License-Identifier: Apache-2.0
// callers TALKING QUIET SECONDS [ADDRESS [PORT [LIFE [AWAY]]]]: opens connections to rig/server.c and checks in every
// answer its number and the hash of all that was sent on that connection. The padding behind them is not looked at.
// TALKING connections go to PORT, 7000 unless given, and QUIET ones to the port two above it. The quiet ones send
// nothing at all until the end, then ask once. longest_silence is measured while the others talk.
// With LIFE each connection is closed in good order after about that many seconds, and opened again. A quiet one asks
// once before that.
// With AWAY it stays closed for that many seconds, or up to one more, and is then opened from the same port.
// ASK in the environment is how many connections may ask before answers are read, 4 unless given. With a server that is
// far away 4 are too few: then each connection waits for its turn and not for the server.
// SIGUSR1 ends the talking early. SIGUSR2 prints two times for each talking connection, by its port: its longest
// silence, and the longest it waited for an answer.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <linux/sockios.h>
#include <netinet/tcp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
struct msg {
	uint32_t magic, kind;
	uint64_t n, hash;
	uint8_t pad[40];
};
enum state { TALKING, DIALING, HANGING_UP, DEAD, AWAY };
struct conn {
	int fd, id, quiet, have, waiting;
	enum state state;
	uint8_t in[64];
	uint64_t n, hash, push;
	double heard, until, silence, born, asked, wait;
	uint64_t was[64];
	int near;
};
static double now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}
static uint64_t fnv(uint64_t h, const uint8_t *p, int l)
{
	for (int i = 0; i < l; i++) {
		h ^= p[i];
		h *= 1099511628211ULL;
	}
	return h;
}
static long dropped, wrong, dialed;
static unsigned long replies, ticks;
static double longest_dial, life, away;
static int e, port;
static struct in_addr server;

static volatile sig_atomic_t enough, tell;
static void stop(int s)
{
	if (s == SIGUSR2)
		tell = 1;
	else
		enough = 1;
}

static void lose(struct conn *c, const char *why)
{
	enum state was = c->state;
	c->state = DEAD;
	dropped++;
	struct timespec w;
	clock_gettime(CLOCK_REALTIME, &w);
	static const char *doing[] = { "talking", "dialing", "hanging up" };
	printf("connection %d lost: %s; port %d, %s, %s, asked %lu, %s, %.3f s old, at %ld.%03ld\n", c->id, why,
	       c->near, c->quiet ? "quiet" : "talking", doing[was], c->n, c->waiting ? "waiting" : "answered",
	       now() - c->born, w.tv_sec, w.tv_nsec / 1000000);
	epoll_ctl(e, EPOLL_CTL_DEL, c->fd, 0);
}
static void ask(struct conn *c)
{
	uint8_t m[64];
	for (int b = 0; b < 64; b++)
		m[b] = rand();
	if (send(c->fd, m, 64, MSG_NOSIGNAL) != 64) {
		lose(c, strerror(errno));
		return;
	}
	c->hash = fnv(c->hash, m, 64);
	c->n++;
	c->was[c->n % 64] = c->hash;
	c->waiting = 1;
	c->asked = now();
}
static void dial(struct conn *c)
{
	int one = 1;
	struct sockaddr_in a = { .sin_family = AF_INET,
				 .sin_port = htons(c->quiet ? port + 2 : port),
				 .sin_addr = server };
	c->fd = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
	setsockopt(c->fd, IPPROTO_TCP, TCP_NODELAY, &one, 4);
	if (away && c->near) { // the same port again, as a NAT router with few ports would use
		struct sockaddr_in me = { .sin_family = AF_INET, .sin_port = htons(c->near) };
		setsockopt(c->fd, SOL_SOCKET, SO_REUSEADDR, &one, 4);
		if (bind(c->fd, (void *)&me, sizeof me)) {
			lose(c, strerror(errno));
			return;
		}
	}
	c->have = c->waiting = 0;
	c->n = c->push = 0;
	c->hash = 14695981039346656037ULL;
	c->heard = now();
	c->state = DIALING;
	struct epoll_event ev = { .events = EPOLLOUT, .data.ptr = c };
	epoll_ctl(e, EPOLL_CTL_ADD, c->fd, &ev);
	if (connect(c->fd, (void *)&a, sizeof a) && errno != EINPROGRESS)
		lose(c, strerror(errno));
}
static void answered(struct conn *c, double t)
{
	int why = 0;
	socklen_t l = sizeof why;
	getsockopt(c->fd, SOL_SOCKET, SO_ERROR, &why, &l);
	if (why) {
		lose(c, strerror(why));
		return;
	}
	if (t - c->heard > longest_dial)
		longest_dial = t - c->heard;
	struct sockaddr_in me;
	l = sizeof me;
	getsockname(c->fd, (void *)&me, &l);
	c->near = ntohs(me.sin_port);
	c->born = t;
	c->was[0] = c->hash;
	dialed++;
	c->state = TALKING;
	c->heard = t;
	c->until = t + life * (0.5 + rand() / (double)RAND_MAX);
	struct epoll_event ev = { .events = EPOLLIN, .data.ptr = c };
	epoll_ctl(e, EPOLL_CTL_MOD, c->fd, &ev);
}
static void wrong_answer(struct conn *c, struct msg *m, double t)
{
	struct timespec w;
	clock_gettime(CLOCK_REALTIME, &w);
	int as_of = -1;
	for (int i = 0; i < 64 && i <= (int)c->n; i++)
		if (c->was[i] == m->hash)
			as_of = i;
	wrong++;
	printf("connection %d: a wrong answer: to request %lu, she counted %lu, and has %s; port %d, %s, %.3f s old, "
	       "tick %lu, at %ld.%03ld\n",
	       c->id, c->n, m->n,
	       as_of < 0	    ? "bytes nobody sent"
	       : as_of == (int)c->n ? "all of them"
				    : "an older state",
	       c->near, c->quiet ? "quiet" : "talking", t - c->born, c->push, w.tv_sec, w.tv_nsec / 1000000);
}
static void hear(struct conn *c, double t, int measure)
{
	ssize_t r = recv(c->fd, c->in + c->have, 64 - c->have, MSG_DONTWAIT);
	if (r < 0 && errno == EAGAIN)
		return;
	if (r == 0 && c->state == HANGING_UP) {
		close(c->fd);
		if (!away) {
			dial(c);
			return;
		}
		c->state = AWAY;
		c->until = t + away + rand() / (double)RAND_MAX;
		return;
	}
	if (r <= 0) {
		lose(c, r ? strerror(errno) : "closed");
		return;
	}
	if ((c->have += r) < 64)
		return;
	c->have = 0;
	struct msg *m = (void *)c->in;
	if (measure && t - c->heard > c->silence)
		c->silence = t - c->heard;
	c->heard = t;
	if (m->magic != 0x43454c4c)
		wrong++;
	else if (m->kind == 1) {
		replies++;
		c->waiting = 0;
		if (t - c->asked > c->wait)
			c->wait = t - c->asked;
		if (m->n != c->n || m->hash != c->hash)
			wrong_answer(c, m, t);
	} else {
		ticks++;
		if (m->n != c->push + 1) {
			wrong++;
			printf("connection %d: tick %lu after %lu\n", c->id, m->n, c->push);
		}
		c->push = m->n;
	}
}
// A connection that has bytes to repeat learns that the server is gone from any machine that answers. One that has
// none, because the question was acknowledged and the reply never came, waits until it sends something new.
static void hangs(struct conn *c)
{
	int left = -1;
	ioctl(c->fd, SIOCOUTQ, &left);
	printf("connection %d hung: port %d, %s, asked %lu, %s, %d bytes to repeat\n", c->id, c->near,
	       c->quiet ? "quiet" : "talking", c->n, c->waiting ? "waiting" : "answered", left);
}
static int step(double wait, double t0, double secs)
{
	struct epoll_event es[256];
	int n = epoll_wait(e, es, 256, wait * 1000);
	double t = now();
	for (int i = 0; i < n; i++) {
		struct conn *c = es[i].data.ptr;
		if (c->state == DIALING)
			answered(c, t);
		else if (c->state != DEAD)
			hear(c, t, t - t0 < secs);
	}
	return n;
}
int main(int count, char **v)
{
	if (count < 4)
		return 2;
	inet_pton(AF_INET, count > 4 ? v[4] : "10.64.0.2", &server);
	port = count > 5 ? atoi(v[5]) : 7000;
	life = count > 6 ? atof(v[6]) : 0;
	away = count > 7 ? atof(v[7]) : 0;
	int N = atoi(v[1]), M = atoi(v[2]), all = N + M, at = 0, asked = 0,
	    at_once = getenv("ASK") ? atoi(getenv("ASK")) : 4;
	double secs = atof(v[3]);
	struct conn *cs = calloc(all, sizeof *cs);
	setvbuf(stdout, 0, _IOLBF, 0);
	e = epoll_create1(0);
	// A few at a time, or the server's queue of new connections overflows.
	double t0 = now();
	for (int i = 0; i < all; i++) {
		cs[i].id = i;
		cs[i].quiet = i >= N;
		dial(&cs[i]);
		while (i + 1 - dialed - dropped >= 100 && now() - t0 < 30)
			step(0.01, t0, 0);
	}
	while (dialed + dropped < all && now() - t0 < 30)
		step(0.01, t0, 0);
	if (dialed < all) {
		printf("only %ld of %d connected\n", dialed, all);
		return 1;
	}
	printf("connected %d\n", all);
	t0 = now();
	longest_dial = 0;
	dialed = 0;
	for (int i = 0; i < all; i++)
		cs[i].heard = t0;
	signal(SIGUSR1, stop);
	signal(SIGUSR2, stop);
	while (now() - t0 < secs + 8) {
		if (enough) {
			enough = 0;
			secs = now() - t0;
		}
		double t = now();
		int talk = t - t0 < secs;
		if (tell) { // a silence that is not over yet counts up to now
			tell = 0;
			printf("silences");
			for (int i = 0; i < N; i++) {
				struct conn *c = &cs[i];
				if (c->state != TALKING)
					continue;
				double silence = t - c->heard > c->silence ? t - c->heard : c->silence,
				       wait = c->waiting && t - c->asked > c->wait ? t - c->asked : c->wait;
				printf(" %d:%.0f:%.0f", c->near, 1000 * silence, 1000 * wait);
			}
			printf(" told\n");
		}
		for (int j = 0; j < at_once && N && talk; j++) {
			struct conn *c = &cs[at++ % N];
			if (c->state == TALKING && !c->waiting)
				ask(c);
		}
		if (!talk && !asked) {
			asked = 1;
			for (int i = N; i < all; i++)
				if (cs[i].state == TALKING && !cs[i].waiting)
					ask(&cs[i]);
		}
		if (life && talk)
			for (int i = 0; i < all; i++) {
				struct conn *c = &cs[i];
				if (c->state == AWAY && t > c->until)
					dial(c);
				if (c->state != TALKING || t < c->until || c->waiting || c->have)
					continue;
				if (c->quiet && !c->n)
					ask(c);
				else {
					c->state = HANGING_UP;
					shutdown(c->fd, SHUT_WR);
				}
			}
		step(0.008, t0, secs);
	}
	int hung = 0, unanswered = 0;
	double worst = 0;
	for (int i = 0; i < all; i++) {
		struct conn *c = &cs[i];
		if (c->state == DEAD || c->state == AWAY)
			continue;
		if (c->quiet && c->state == TALKING)
			unanswered += c->waiting;
		else {
			if (now() - c->heard > 3) {
				hung++;
				hangs(c);
			}
			if (c->silence > worst)
				worst = c->silence;
		}
	}
	printf("FINAL connections=%d lost=%ld hung=%d wrong=%ld quiet_unanswered=%d replies=%lu ticks=%lu "
	       "longest_silence=%.3fs dialed=%ld longest_dial=%.3fs\n",
	       all, dropped, hung, wrong, unanswered, replies, ticks, worst, dialed, longest_dial);
}
