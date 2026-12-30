// SPDX-License-Identifier: Apache-2.0
// layers: prints how many layers of machines' memory virtax's host module holds, in how many regions, and how many MiB
// they are. It only reads. Written after worker/kernel/src/abi.rs of virtax 0.1.23.
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/ioctl.h>
struct held {
	uint64_t in_memory, put_away, room, layers, regions;
};
int main(void)
{
	struct held h = { 0 };
	int f = open("/dev/virtax-control", O_RDWR | O_CLOEXEC);
	if (f < 0 || ioctl(f, _IOWR('x', 12, struct held), &h)) {
		perror("/dev/virtax-control");
		return 1;
	}
	printf("%lu %lu %lu\n", h.layers, h.regions, h.in_memory >> 20);
	return 0;
}
