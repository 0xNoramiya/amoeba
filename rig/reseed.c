// SPDX-License-Identifier: Apache-2.0
// reseed HEX: gives the kernel 64 random bytes and makes it reseed, as virtax's guest module does in a machine started
// from a point.
#include <fcntl.h>
#include <linux/random.h>
#include <stdio.h>
#include <sys/ioctl.h>
int main(int c, char **v)
{
	struct {
		int bits, size;
		unsigned char b[64];
	} e = { 512, 64, { 0 } };
	if (c != 2)
		return 2;
	for (int i = 0; i < 64; i++) {
		unsigned x;
		if (sscanf(v[1] + 2 * i, "%2x", &x) != 1)
			return 2;
		e.b[i] = x;
	}
	int f = open("/dev/urandom", O_RDWR);
	return ioctl(f, RNDADDENTROPY, &e) || ioctl(f, RNDRESEEDCRNG, 0);
}
