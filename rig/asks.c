// SPDX-License-Identifier: Apache-2.0
// asks PORT...   a server who reads one request line, says it back with 20000 bytes behind it, and hangs up. Every
// connection for itself, and nothing in it knows about Amoeba.
#include <arpa/inet.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
int main(int count, char **ports)
{
	struct pollfd at[16]; int many = 0; signal(SIGPIPE, SIG_IGN);
	for (int i = 1; i < count && many < 16; i++) {
		int s = socket(AF_INET, SOCK_STREAM, 0), one = 1; setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
		struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(atoi(ports[i])) };
		if (bind(s, (void *)&a, sizeof a) || listen(s, 512)) { perror("listen"); return 1; }
		at[many++] = (struct pollfd){ s, POLLIN, 0 };
	}
	for (;;) {
		poll(at, many, -1);
		for (int i = 0; i < many; i++) {
			if (!(at[i].revents & POLLIN)) continue;
			int c = accept(at[i].fd, 0, 0), have = 0; char in[512] = {0}, out[20600]; struct timeval patience = { 2, 0 };
			if (c < 0) continue;
			setsockopt(c, SOL_SOCKET, SO_RCVTIMEO, &patience, sizeof patience);
			while (have < 511 && !memchr(in, '\n', have)) { int l = read(c, in + have, 511 - have); if (l <= 0) break; have += l; }
			in[strcspn(in, "\r\n")] = 0;
			int all = snprintf(out, 600, "asked=%s\n", in); memset(out + all, 'x', 20000); all += 20000;
			for (int done = 0, l; done < all && (l = write(c, out + done, all - done)) > 0;) done += l;
			close(c);
		}
	}
}
