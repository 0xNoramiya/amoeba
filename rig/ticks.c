// SPDX-License-Identifier: Apache-2.0
// A program that does the same work again and again, as a game does, and says how long each turn took. Every 250 ms it
// writes to every page of its memory, and with a FILE it also writes 4 KiB there and waits until they are on the disk.
//   ticks MIB [FILE]
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
static double now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_REALTIME, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}
int main(int count, char **words)
{
	size_t all = (count > 1 ? atol(words[1]) : 64) << 17;
	uint64_t *much = malloc(all * 8), x = 88172645463325252ULL;
	int f = count > 2 ? open(words[2], O_CREAT | O_WRONLY | O_TRUNC, 0644) : -1;
	static char line[4096];
	if (!much || (count > 2 && f < 0)) {
		perror("ticks");
		return 1;
	}
	for (size_t i = 0; i < all; i++) {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		much[i] = x;
	}
	setvbuf(stdout, NULL, _IOLBF, 0);
	printf("ready\n");
	for (long nth = 1;; nth++) {
		double a = now();
		for (size_t i = 0; i < all; i += 512)
			((volatile uint64_t *)much)[i]++;
		double b = now();
		if (f >= 0 && (pwrite(f, line, sizeof line, nth % 256 * 4096) != sizeof line || fdatasync(f))) {
			perror("log");
			return 1;
		}
		double c = now();
		printf("%.3f %ld %.1f %.1f\n", a, nth, (b - a) * 1e3, (c - b) * 1e3);
		if (c - a < 0.25)
			usleep((0.25 - (c - a)) * 1e6);
	}
}
