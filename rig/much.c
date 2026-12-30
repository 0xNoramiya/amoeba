// SPDX-License-Identifier: Apache-2.0
// much PROCESSES MIB: runs several processes that hold much memory, like four game servers in one machine. Each fills
// MIB of it, and continues to write to a part of it, as a garbage collector does. Each also draws a number with
// getrandom() every millisecond. Whoever calls at port 7001, 7002 and so on gets what that process has drawn: a line
// for each round, with the time and the number. The program is not linked statically, on purpose. From glibc 2.41 on
// the C library then draws in the process itself, out of memory that the kernel would wipe in a fork, and may drop at
// any time (MAP_DROPPABLE).
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

// About 40 seconds of numbers. The moment of the copy has to be among them when the test asks, however long the
// division took.
#define KEPT 32768
#define YOUNG (96L << 20)
static char *memory;
static long size;
static struct {
	uint64_t ms, number;
} drawn[KEPT];
static _Atomic uint64_t rounds;

static void *write_on(void *_)
{
	for (long at = 0;; at = (at + 4096) % (size < YOUNG ? size : YOUNG)) {
		memory[at]++;
		if (!(at & ((1 << 20) - 1)))
			usleep(5000);
	}
	return _;
}
static void *draw(void *_)
{
	for (;; usleep(1000)) {
		struct timespec now;
		uint64_t number;
		clock_gettime(CLOCK_REALTIME, &now);
		if (getrandom(&number, sizeof number, 0) != sizeof number)
			exit(1);
		drawn[rounds % KEPT].ms = now.tv_sec * 1000UL + now.tv_nsec / 1000000;
		drawn[rounds % KEPT].number = number;
		rounds++;
	}
	return _;
}
int main(int argc, char **argv)
{
	if (argc != 3)
		return fprintf(stderr, "much PROCESSES MIB\n"), 2;
	int nth = 0;
	signal(SIGPIPE, SIG_IGN);
	size = atol(argv[2]) << 20;
	while (nth < atoi(argv[1]) - 1 && fork())
		nth++;
	if (!(memory = malloc(size)))
		return 1;
	for (long at = 0; at < size; at += 8)
		*(long *)(memory + at) = at * nth;
	pthread_t a, b;
	pthread_create(&a, 0, write_on, 0);
	pthread_create(&b, 0, draw, 0);
	int door = socket(AF_INET, SOCK_STREAM, 0), one = 1;
	struct sockaddr_in here = { .sin_family = AF_INET, .sin_port = htons(7001 + nth) };
	setsockopt(door, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
	if (bind(door, (void *)&here, sizeof here) || listen(door, 16))
		return 1;
	for (;;) {
		int caller = accept(door, 0, 0);
		if (caller < 0)
			continue;
		FILE *to = fdopen(caller, "w");
		uint64_t end = rounds;
		for (uint64_t it = end > KEPT - 1000 ? end - (KEPT - 1000) : 0; it < end; it++)
			fprintf(to, "%lu %lu %016lx\n", it, drawn[it % KEPT].ms, drawn[it % KEPT].number);
		fclose(to);
	}
}
