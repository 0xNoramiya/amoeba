// SPDX-License-Identifier: Apache-2.0
// knock ADDRESS PORT | knock hear PORT: shows from which addresses a machine sends UDP datagrams.
//   knock ADDRESS PORT   sends one datagram a millisecond, from the address the machine has at that moment
//   knock hear PORT      prints each address it receives one from, once
#include <arpa/inet.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
int main(int count, char **words)
{
	if (count < 3)
		return 2;
	int s = socket(AF_INET, SOCK_DGRAM, 0), hears = !strcmp(words[1], "hear");
	setvbuf(stdout, 0, _IOLBF, 0);
	struct sockaddr_in a = { .sin_family = AF_INET, .sin_port = htons(atoi(words[2])) };
	if (hears) {
		in_addr_t known[256];
		int heard = 0;
		if (bind(s, (void *)&a, sizeof a)) {
			perror("bind");
			return 1;
		}
		for (;;) {
			char b[16];
			struct sockaddr_in who;
			socklen_t l = sizeof who;
			int i = 0;
			if (recvfrom(s, b, sizeof b, 0, (void *)&who, &l) < 0)
				continue;
			while (i < heard && known[i] != who.sin_addr.s_addr)
				i++;
			if (i == heard && heard < 256) {
				known[heard++] = who.sin_addr.s_addr;
				printf("heard %s\n", inet_ntoa(who.sin_addr));
			}
		}
	}
	if (inet_pton(AF_INET, words[1], &a.sin_addr) != 1)
		return 2;
	// A datagram that cannot be sent does not end the program: the machine may be a daughter that has no route yet.
	for (;; usleep(1000))
		if (sendto(s, "knock", 5, 0, (void *)&a, sizeof a) < 0) {
		}
}
