// SPDX-License-Identifier: Apache-2.0
// bulk serve PORT, bulk call ADDRESS PORT MB SECONDS: large transfers on one connection, both ways, checked by hash.
// They show whether segments that the network card has yet to cut, and checksums it has yet to finish, survive the way
// to a daughter and back.
//   serve   takes orders, one after the other on each connection: a length and that many bytes. It answers with
//           their hash, as many bytes back, and the hash of those
//   call    connects, stays silent for SECONDS, then sends MB and takes as much back
#include <arpa/inet.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
#define PIECE (1 << 18)
static uint64_t piece[PIECE / 8];
static uint64_t mix(uint64_t h, const uint64_t *p, long n)
{
	for (long i = 0; i < n; i++) {
		h ^= p[i];
		h *= 1099511628211ULL;
		h ^= h >> 29;
	}
	return h;
}
static int all(int s, void *b, long n, int out)
{
	for (char *p = b; n > 0;) {
		long r = out ? send(s, p, n, MSG_NOSIGNAL) : recv(s, p, n, 0);
		if (r <= 0)
			return -1;
		p += r;
		n -= r;
	}
	return 0;
}
// Sends or receives n bytes and stores their hash. What it sends is computed from the seed.
static int stream(int s, uint64_t n, uint64_t seed, int out, uint64_t *hash)
{
	*hash = 14695981039346656037ULL;
	for (uint64_t at = 0; at < n; at += PIECE) {
		if (out)
			for (long i = 0; i < PIECE / 8; i++)
				piece[i] = (seed += 0x9e3779b97f4a7c15ULL) ^ seed >> 31;
		if (all(s, piece, PIECE, out))
			return -1;
		*hash = mix(*hash, piece, PIECE / 8);
	}
	return 0;
}
static double now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}
int main(int count, char **v)
{
	if (count == 3 && !strcmp(v[1], "serve")) {
		signal(SIGCHLD, SIG_IGN);
		int s = socket(AF_INET, SOCK_STREAM, 0), one = 1, c;
		setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, 4);
		struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(atoi(v[2])) };
		if (bind(s, (void *)&a, sizeof a) || listen(s, 64)) {
			perror("bulk");
			return 1;
		}
		for (;;)
			if ((c = accept(s, 0, 0)) >= 0) {
				if (!fork()) {
					uint64_t n, h[2];
					close(s);
					while (!all(c, &n, 8, 0)) {
						if (stream(c, n, 0, 0, &h[0]) || all(c, &h[0], 8, 1) ||
						    stream(c, n, h[0], 1, &h[1]) || all(c, &h[1], 8, 1))
							break;
					}
					_exit(0);
				}
				close(c);
			}
	}
	if (count != 6)
		return 2;
	int s = socket(AF_INET, SOCK_STREAM, 0);
	struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(atoi(v[3])) };
	inet_pton(AF_INET, v[2], &a.sin_addr);
	setvbuf(stdout, 0, _IOLBF, 0);
	if (connect(s, (void *)&a, sizeof a)) {
		perror("connect");
		return 1;
	}
	printf("connected\n");
	sleep(atoi(v[5]));
	uint64_t n = (uint64_t)atoi(v[4]) << 20, sent, took, said[2];
	double t0 = now(), t1, t2;
	if (all(s, &n, 8, 1) || stream(s, n, 42, 1, &sent) || all(s, &said[0], 8, 0)) {
		printf("BULK broke on the way there\n");
		return 1;
	}
	t1 = now();
	if (stream(s, n, 0, 0, &took) || all(s, &said[1], 8, 0)) {
		printf("BULK broke on the way back\n");
		return 1;
	}
	t2 = now();
	printf("BULK %s MB each way: there %s (%.0f MB/s), back %s (%.0f MB/s)\n", v[4],
	       sent == said[0] ? "same" : "DIFFERENT", (n >> 20) / (t1 - t0), took == said[1] ? "same" : "DIFFERENT",
	       (n >> 20) / (t2 - t1));
	return sent != said[0] || took != said[1];
}
