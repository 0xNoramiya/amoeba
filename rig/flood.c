// SPDX-License-Identifier: Apache-2.0
// flood LINK ADDRESS PORT COUNT: sends COUNT SYNs into the tap LINK of the machine at ADDRESS, each from another
// caller. These callers do not exist: their addresses are 10.64.240.0 to 10.64.247.255, which virtax has not given to
// any machine here.
#include <arpa/inet.h>
#include <linux/if_ether.h>
#include <linux/if_packet.h>
#include <net/if.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
static uint16_t sum(const uint8_t *b, int length, uint32_t s)
{
	for (int i = 0; i < length; i += 2)
		s += b[i] << 8 | b[i + 1];
	while (s >> 16)
		s = (s & 0xffff) + (s >> 16);
	return ~s;
}
int main(int count, char **words)
{
	if (count != 5)
		return 2;
	int s = socket(AF_PACKET, SOCK_RAW, 0), many = atoi(words[4]), said = 0;
	struct in_addr at;
	uint16_t port = atoi(words[3]);
	struct sockaddr_ll to = { .sll_family = AF_PACKET,
				  .sll_protocol = htons(ETH_P_IP),
				  .sll_ifindex = if_nametoindex(words[1]),
				  .sll_halen = 6 };
	if (s < 0 || !to.sll_ifindex || inet_pton(AF_INET, words[2], &at) != 1) {
		perror("flood");
		return 1;
	}
	uint8_t f[54] = { 0 }, *ip = f + 14, *tcp = f + 34;
	struct timespec start, end;
	clock_gettime(CLOCK_MONOTONIC, &start);
	f[0] = 2;
	memcpy(f + 2, &at, 4);
	memcpy(to.sll_addr, f, 6);
	memcpy(f + 6, "\2\0\12\100\0\1", 6);
	f[12] = 8;
	ip[0] = 0x45;
	ip[3] = 40;
	ip[8] = 64;
	ip[9] = 6;
	memcpy(ip + 16, &at, 4);
	ip[12] = 10;
	ip[13] = 64;
	tcp[2] = port >> 8;
	tcp[3] = port;
	tcp[12] = 5 << 4;
	tcp[13] = 2;
	tcp[14] = 0xfa;
	for (int i = 0; i < many; i++) {
		int from = 1024 + i % 60000, who = i / 60000 % 2048;
		uint16_t c;
		ip[14] = 240 + who / 256;
		ip[15] = who;
		ip[10] = ip[11] = 0;
		c = sum(ip, 20, 0);
		ip[10] = c >> 8;
		ip[11] = c;
		tcp[0] = from >> 8;
		tcp[1] = from;
		memcpy(tcp + 4, &i, 4);
		tcp[16] = tcp[17] = 0;
		c = sum(tcp, 20, 6 + 20 + (uint16_t)~sum(ip + 12, 8, 0));
		tcp[16] = c >> 8;
		tcp[17] = c;
		if (sendto(s, f, sizeof f, 0, (void *)&to, sizeof to) == sizeof f)
			said++;
		else
			usleep(200);
	}
	clock_gettime(CLOCK_MONOTONIC, &end);
	printf("%d SYNs in %.1f s\n", said, end.tv_sec - start.tv_sec + (end.tv_nsec - start.tv_nsec) / 1e9);
}
