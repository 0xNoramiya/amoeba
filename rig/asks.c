// SPDX-License-Identifier: Apache-2.0
// asks PORT...: a server that reads one request line, sends it back with 20000 bytes behind it, and closes. It serves
// all connections at once, each by itself, and knows nothing about Amoeba. If the line is not complete after 40
// seconds, the part that has come is sent back. The 20000 bytes begin with the time after which the kernel would now
// repeat a lost packet (the retransmission timeout), in milliseconds.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
enum { MOST = 8192, LINE = 8192 };
static struct pollfd at[MOST];
static struct {
	char in[LINE];
	int have;
	long until;
} who[MOST];
static long now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec;
}
static void answer(int c, char *in)
{
	char out[20600];
	in[strcspn(in, "\r\n")] = 0;
	int all = snprintf(out, 600, "asked=%.590s\n", in);
	memset(out + all, 'x', 20000);
	struct tcp_info it;
	socklen_t size = sizeof it;
	if (!getsockopt(c, IPPROTO_TCP, TCP_INFO, &it, &size))
		out[all + sprintf(out + all, "again=%u ", it.tcpi_rto / 1000)] = 'x';
	// All of it fits in the send buffer of the socket.
	if (write(c, out, all + 20000) < all + 20000)
		fprintf(stderr, "said in part\n");
	close(c);
}
int main(int count, char **ports)
{
	int listening = 0, many;
	signal(SIGPIPE, SIG_IGN);
	for (int i = 1; i < count && listening < 16; i++) {
		int s = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0), one = 1, room = 1 << 16;
		setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
		setsockopt(s, SOL_SOCKET, SO_SNDBUF, &room, sizeof room);
		struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(atoi(ports[i])) };
		if (bind(s, (void *)&a, sizeof a) || listen(s, 4096)) {
			perror("listen");
			return 1;
		}
		at[listening++] = (struct pollfd){ s, POLLIN, 0 };
	}
	for (many = listening;;) {
		poll(at, many, 1000);
		for (int i = many - 1; i >= listening; i--) {
			int c = at[i].fd, late = now() > who[i].until,
			    l = at[i].revents ? read(c, who[i].in + who[i].have, LINE - 1 - who[i].have) : 1;
			if (at[i].revents && l > 0)
				who[i].have += l;
			if (l > 0 && !late && who[i].have < LINE - 1 && !memchr(who[i].in, '\n', who[i].have))
				continue;
			who[i].in[who[i].have] = 0;
			answer(c, who[i].in);
			at[i] = at[--many];
			who[i] = who[many];
		}
		for (int i = 0; i < listening; i++)
			for (int c; many < MOST && (at[i].revents & POLLIN) &&
				    (c = accept4(at[i].fd, 0, 0, SOCK_NONBLOCK)) >= 0;
			     many++)
				at[many] = (struct pollfd){ c, POLLIN, 0 }, who[many].have = 0,
				who[many].until = now() + 40;
	}
}
