// SPDX-License-Identifier: Apache-2.0
// boring: draws from BoringSSL itself, and prints 16 random bytes for each line it reads. Built by rig/boring.sh.
#include <openssl/rand.h>
#include <stdio.h>
int main(void)
{
	char line[16];
	uint8_t drawn[16];
	setvbuf(stdout, 0, _IOLBF, 0);
	while (fgets(line, sizeof line, stdin)) {
		if (!RAND_bytes(drawn, sizeof drawn))
			return 1;
		for (int i = 0; i < 16; i++)
			printf("%02x", drawn[i]);
		puts("");
	}
}
