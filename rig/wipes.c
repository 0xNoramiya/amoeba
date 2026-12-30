// SPDX-License-Identifier: Apache-2.0
// wipes: draws random numbers as BoringSSL does, with a generator in memory and a page that fork(2) would wipe to mark
// a copy. It prints one number for each line it reads.
#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <sys/mman.h>
#include <sys/random.h>
int main(void)
{
	volatile char *flag = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
	if (madvise((void *)flag, 4096, MADV_WIPEONFORK))
		return 1;
	uint64_t s = 0;
	char line[16];
	setvbuf(stdout, 0, _IOLBF, 0);
	while (fgets(line, sizeof line, stdin)) {
		if (!*flag) {
			if (getrandom(&s, 8, 0) != 8)
				return 1;
			*flag = 1;
		}
		s ^= s << 13;
		s ^= s >> 7;
		s ^= s << 17;
		printf("%016lx\n", s);
	}
}
