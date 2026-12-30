// SPDX-License-Identifier: Apache-2.0
// toobig FAMILY PORT: says "this packet was too big for me" about every connection this machine has to FAMILY:PORT, as
// a router on the way would. Whoever has the connection then counts one InType3 in /proc/net/snmp.
#include <arpa/inet.h>
#include <netinet/ip.h>
#include <netinet/ip_icmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
int main(int count, char **words)
{
	if (count != 3)
		return 2;
	struct in_addr family;
	inet_pton(AF_INET, words[1], &family);
	unsigned port = atoi(words[2]), here, near, there, far, state;
	int sent = 0, s = socket(AF_INET, SOCK_RAW, IPPROTO_ICMP);
	char line[256];
	struct sockaddr_in to = { .sin_family = AF_INET, .sin_addr = family };
	FILE *f = fopen("/proc/net/tcp", "r");
	if (!f || s < 0)
		return 1;
	while (fgets(line, sizeof line, f)) {
		if (sscanf(line, " %*d: %x:%x %x:%x %x", &here, &near, &there, &far, &state) != 5 || state != 1 ||
		    there != family.s_addr || far != port)
			continue;
		struct {
			struct icmphdr c;
			struct iphdr i;
			unsigned short from, to;
			unsigned seq;
		} __attribute__((packed)) p = { .c = { .type = 3, .code = 4, .un.frag.mtu = htons(1300) },
						.i = { .version = 4,
						       .ihl = 5,
						       .ttl = 60,
						       .protocol = IPPROTO_TCP,
						       .tot_len = htons(1500),
						       .frag_off = htons(0x4000),
						       .saddr = there,
						       .daddr = here },
						.from = htons(far),
						.to = htons(near) };
		unsigned short w[sizeof p / 2];
		memcpy(w, &p, sizeof p);
		unsigned sum = 0;
		for (unsigned i = 0; i < sizeof p / 2; i++)
			sum += w[i];
		while (sum >> 16)
			sum = (sum & 0xffff) + (sum >> 16);
		p.c.checksum = ~sum;
		sent += sendto(s, &p, sizeof p, 0, (void *)&to, sizeof to) == sizeof p;
	}
	printf("%d\n", sent);
	return 0;
}
