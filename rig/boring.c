// SPDX-License-Identifier: Apache-2.0
// Draws from BoringSSL itself: 16 bytes a line, for each line it reads. rig/boring.sh builds it.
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
