// SPDX-License-Identifier: Apache-2.0
// callers TALKING QUIET SECONDS [ADDRESS [PORT [LIFE]]]: opens connections and checks every byte the server says on them.
// PORT is that of the talking ones, 7000 unless given; the quiet ones call two above it.
// The quiet ones say nothing at all until the end, then ask once. longest_silence is taken while the others talk.
// With LIFE a talking one hangs up in good order after about that many seconds, and dials again.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/tcp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
struct msg { uint32_t magic, kind; uint64_t n, hash; uint8_t pad[40]; };
enum state { TALKING, DIALING, HANGING_UP, DEAD };
struct conn { int fd, id, quiet, have, waiting; enum state state; uint8_t in[64]; uint64_t n, hash, push; double heard, until, silence; };
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static uint64_t fnv(uint64_t h, const uint8_t *p, int l) { for (int i = 0; i < l; i++) { h ^= p[i]; h *= 1099511628211ULL; } return h; }
static long dropped, wrong, dialed; static unsigned long replies, ticks; static double longest_dial, life; static int e, port; static struct in_addr server;

static void lose(struct conn *c, const char *why)
{
	c->state = DEAD; dropped++; printf("connection %d lost: %s\n", c->id, why); epoll_ctl(e, EPOLL_CTL_DEL, c->fd, 0);
}
static void ask(struct conn *c)
{
	uint8_t m[64]; for (int b = 0; b < 64; b++) m[b] = rand();
	if (send(c->fd, m, 64, MSG_NOSIGNAL) != 64) { lose(c, strerror(errno)); return; }
	c->hash = fnv(c->hash, m, 64); c->n++; c->waiting = 1;
}
static void dial(struct conn *c)
{
	int one = 1; struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(c->quiet ? port + 2 : port), .sin_addr = server };
	c->fd = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0); setsockopt(c->fd, IPPROTO_TCP, TCP_NODELAY, &one, 4);
	c->have = c->waiting = 0; c->n = c->push = 0; c->hash = 14695981039346656037ULL; c->heard = now(); c->state = DIALING;
	struct epoll_event ev = { .events = EPOLLOUT, .data.ptr = c }; epoll_ctl(e, EPOLL_CTL_ADD, c->fd, &ev);
	if (connect(c->fd, (void *)&a, sizeof a) && errno != EINPROGRESS) lose(c, strerror(errno));
}
static void answered(struct conn *c, double t)
{
	int why = 0; socklen_t l = sizeof why; getsockopt(c->fd, SOL_SOCKET, SO_ERROR, &why, &l); if (why) { lose(c, strerror(why)); return; }
	if (t - c->heard > longest_dial) longest_dial = t - c->heard;
	dialed++; c->state = TALKING; c->heard = t; c->until = t + life * (0.5 + rand() / (double)RAND_MAX);
	struct epoll_event ev = { .events = EPOLLIN, .data.ptr = c }; epoll_ctl(e, EPOLL_CTL_MOD, c->fd, &ev);
}
static void hear(struct conn *c, double t, int measure)
{
	ssize_t r = recv(c->fd, c->in + c->have, 64 - c->have, MSG_DONTWAIT);
	if (r < 0 && errno == EAGAIN) return;
	if (r == 0 && c->state == HANGING_UP) { close(c->fd); dial(c); return; }
	if (r <= 0) { lose(c, r ? strerror(errno) : "closed"); return; }
	if ((c->have += r) < 64) return;
	c->have = 0; struct msg *m = (void *)c->in;
	if (measure && t - c->heard > c->silence) c->silence = t - c->heard;
	c->heard = t;
	if (m->magic != 0x43454c4c) wrong++;
	else if (m->kind == 1) { replies++; c->waiting = 0; if (m->n != c->n || m->hash != c->hash) { wrong++; printf("connection %d: a wrong answer\n", c->id); } }
	else { ticks++; if (m->n != c->push + 1) { wrong++; printf("connection %d: tick %lu after %lu\n", c->id, m->n, c->push); } c->push = m->n; }
}
static int step(double wait, double t0, double secs)
{
	struct epoll_event es[256]; int n = epoll_wait(e, es, 256, wait * 1000); double t = now();
	for (int i = 0; i < n; i++) { struct conn *c = es[i].data.ptr; if (c->state == DIALING) answered(c, t); else if (c->state != DEAD) hear(c, t, t - t0 < secs); }
	return n;
}
int main(int count, char **v)
{
	if (count < 4) return 2;
	inet_pton(AF_INET, count > 4 ? v[4] : "10.64.0.2", &server); port = count > 5 ? atoi(v[5]) : 7000; life = count > 6 ? atof(v[6]) : 0;
	int N = atoi(v[1]), M = atoi(v[2]), all = N + M, at = 0, asked = 0; double secs = atof(v[3]); struct conn *cs = calloc(all, sizeof *cs); setvbuf(stdout, 0, _IOLBF, 0); e = epoll_create1(0);
	// A few at a time, or the server's queue of new callers runs over.
	double t0 = now(); for (int i = 0; i < all; i++) { cs[i].id = i; cs[i].quiet = i >= N; dial(&cs[i]); while (i + 1 - dialed - dropped >= 100 && now() - t0 < 30) step(0.01, t0, 0); }
	while (dialed + dropped < all && now() - t0 < 30) step(0.01, t0, 0);
	if (dialed < all) { printf("only %ld of %d connected\n", dialed, all); return 1; }
	printf("connected %d\n", all); t0 = now(); longest_dial = 0; dialed = 0; for (int i = 0; i < all; i++) cs[i].heard = t0;
	while (now() - t0 < secs + 8) {
		double t = now(); int talk = t - t0 < secs;
		for (int j = 0; j < 4 && N && talk; j++) { struct conn *c = &cs[at++ % N]; if (c->state == TALKING && !c->waiting) ask(c); }
		if (!talk && !asked) { asked = 1; for (int i = N; i < all; i++) if (cs[i].state == TALKING) ask(&cs[i]); }
		if (life && talk) for (int i = 0; i < N; i++) if (cs[i].state == TALKING && t > cs[i].until && !cs[i].waiting && !cs[i].have) { cs[i].state = HANGING_UP; shutdown(cs[i].fd, SHUT_WR); }
		step(0.008, t0, secs);
	}
	int hung = 0, unanswered = 0; double worst = 0;
	for (int i = 0; i < all; i++) { struct conn *c = &cs[i]; if (c->state == DEAD) continue; if (c->quiet) unanswered += c->waiting; else { hung += now() - c->heard > 3; if (c->silence > worst) worst = c->silence; } }
	printf("FINAL connections=%d lost=%ld hung=%d wrong=%ld quiet_unanswered=%d replies=%lu ticks=%lu longest_silence=%.3fs dialed=%ld longest_dial=%.3fs\n", all, dropped, hung, wrong, unanswered, replies, ticks, worst, dialed, longest_dial);
}
