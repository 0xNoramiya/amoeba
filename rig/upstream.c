// SPDX-License-Identifier: Apache-2.0
// upstream: a stand-in for a database that the server calls at port 9000. It checks that each caller's heartbeats count
// up by one.
#include <arpa/inet.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/socket.h>
#include <unistd.h>
int main(void)
{
	int s = socket(AF_INET, SOCK_STREAM, 0), one = 1, n = 1;
	setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, 4);
	struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(9000) };
	if (bind(s, (void *)&a, sizeof a) || listen(s, 16)) {
		perror("upstream");
		return 1;
	}
	setvbuf(stdout, 0, _IOLBF, 0);
	struct pollfd f[64] = { { s, POLLIN } };
	char who[64][32];
	uint64_t last[64] = { 0 };
	for (;;) {
		poll(f, n, -1);
		if (f[0].revents && n < 64) {
			struct sockaddr_in p;
			socklen_t l = sizeof p;
			int c = accept(s, (void *)&p, &l);
			snprintf(who[n], 32, "%s:%d", inet_ntoa(p.sin_addr), ntohs(p.sin_port));
			printf("UPSTREAM %s calls\n", who[n]);
			last[n] = 0;
			f[n++] = (struct pollfd){ c, POLLIN };
		}
		for (int i = 1; i < n; i++)
			if (f[i].fd >= 0 && f[i].revents) {
				uint64_t b[2];
				ssize_t r = recv(f[i].fd, b, 16, MSG_WAITALL);
				if (r != 16) {
					printf("UPSTREAM %s gone after beat %lu\n", who[i], last[i]);
					close(f[i].fd);
					f[i].fd = -1;
					continue;
				}
				if (last[i] && b[0] != last[i] + 1)
					printf("UPSTREAM %s GAP %lu after %lu\n", who[i], b[0], last[i]);
				last[i] = b[0];
			}
	}
}
