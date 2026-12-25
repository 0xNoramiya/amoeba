// callers TALKING QUIET SECONDS [ADDRESS [PORT]]: opens connections and checks every byte the server says on them.
// PORT is that of the talking ones, 7000 unless given; the quiet ones call two above it.
// The quiet ones say nothing at all until the end, then ask once. longest_silence is taken while the others talk.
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
struct conn { int fd, id, dead, quiet, have, waiting; uint8_t in[64]; uint64_t n, hash, push; double sent, heard, silence; };
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static uint64_t fnv(uint64_t h, const uint8_t *p, int l) { for (int i = 0; i < l; i++) { h ^= p[i]; h *= 1099511628211ULL; } return h; }
static long dropped, wrong; static unsigned long replies, ticks;
static void lose(struct conn *c, const char *why) { c->dead = 1; dropped++; printf("connection %d lost: %s\n", c->id, why); }
static void ask(struct conn *c, double t) { uint8_t m[64]; for (int b = 0; b < 64; b++) m[b] = rand(); if (send(c->fd, m, 64, MSG_NOSIGNAL) != 64) { lose(c, strerror(errno)); return; } c->hash = fnv(c->hash, m, 64); c->n++; c->sent = t; c->waiting = 1; }
int main(int count, char **v) {
	if (count < 4) return 2;
	const char *server = count > 4 ? v[4] : "10.64.0.2"; int port = count > 5 ? atoi(v[5]) : 7000;
	int N = atoi(v[1]), M = atoi(v[2]), all = N + M, e = epoll_create1(0), at = 0, asked = 0; double secs = atof(v[3]); struct conn *cs = calloc(all, sizeof *cs); setvbuf(stdout, 0, _IOLBF, 0);
	for (int i = 0; i < all; i++) { int s = socket(AF_INET, SOCK_STREAM, 0), one = 1; struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(i < N ? port : port + 2) }; inet_pton(AF_INET, server, &a.sin_addr); if (connect(s, (void *)&a, sizeof a)) { perror("connect"); return 1; } setsockopt(s, IPPROTO_TCP, TCP_NODELAY, &one, 4); cs[i] = (struct conn){ .fd = s, .id = i, .quiet = i >= N, .hash = 14695981039346656037ULL, .heard = now() }; struct epoll_event ev = { .events = EPOLLIN, .data.ptr = &cs[i] }; epoll_ctl(e, EPOLL_CTL_ADD, s, &ev); }
	printf("connected %d\n", all); double t0 = now();
	while (now() - t0 < secs + 8) { double t = now();
		if (t - t0 < secs) for (int j = 0; j < 4 && N; j++) { struct conn *c = &cs[at++ % N]; if (!c->dead && !c->waiting) ask(c, t); }
		else if (!asked) { asked = 1; for (int i = N; i < all; i++) if (!cs[i].dead) ask(&cs[i], t); }
		struct epoll_event es[256]; int n = epoll_wait(e, es, 256, 8); t = now();
		for (int i = 0; i < n; i++) { struct conn *c = es[i].data.ptr; if (c->dead) continue; ssize_t r = recv(c->fd, c->in + c->have, 64 - c->have, MSG_DONTWAIT); if (r <= 0) { if (r < 0 && errno == EAGAIN) continue; lose(c, r ? strerror(errno) : "closed"); epoll_ctl(e, EPOLL_CTL_DEL, c->fd, 0); continue; } c->have += r; if (c->have < 64) continue; c->have = 0; struct msg *m = (void *)c->in; if (t - t0 < secs && t - c->heard > c->silence) c->silence = t - c->heard; c->heard = t;
			if (m->magic != 0x43454c4c) wrong++; else if (m->kind == 1) { replies++; if (m->n != c->n || m->hash != c->hash) { wrong++; printf("connection %d: a wrong answer\n", c->id); } c->waiting = 0; } else { ticks++; if (m->n != c->push + 1) { wrong++; printf("connection %d: tick %lu after %lu\n", c->id, m->n, c->push); } c->push = m->n; } } }
	int hung = 0, unanswered = 0; double worst = 0; for (int i = 0; i < all; i++) { if (cs[i].dead) continue; if (cs[i].quiet) unanswered += cs[i].waiting; else { hung += now() - cs[i].heard > 3; if (cs[i].silence > worst) worst = cs[i].silence; } }
	printf("FINAL connections=%d lost=%ld hung=%d wrong=%ld quiet_unanswered=%d replies=%lu ticks=%lu longest_silence=%.3fs\n", all, dropped, hung, wrong, unanswered, replies, ticks, worst); }
