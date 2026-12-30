// SPDX-License-Identifier: Apache-2.0
// find HEX: counts how often some bytes are in the files of this machine and in the memory of its processes, except its
// own. HEX is the complement of the bytes, so that they are neither in this program's arguments nor in those of the
// program that starts it.
#define _GNU_SOURCE
#include <dirent.h>
#include <fcntl.h>
#include <ftw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
static unsigned char want[256], piece[1 << 20];
static int length;
static long files, memory;

static long count(int f, unsigned long from, unsigned long to)
{
	long found = 0;
	while (from < to) {
		size_t most = to - from < sizeof piece ? to - from : sizeof piece;
		ssize_t got = pread(f, piece, most, from);
		if (got < length)
			break;
		for (ssize_t i = 0; i + length <= got; i++) {
			int j = 0;
			while (j < length && (unsigned char)~piece[i + j] == want[j])
				j++;
			found += j == length;
		}
		if (from + got >= to)
			break;
		from += got - length + 1;
	}
	return found;
}
static int file(const char *name, const struct stat *s, int kind, struct FTW *where)
{
	(void)where;
	if (kind == FTW_D && (!strcmp(name, "/proc") || !strcmp(name, "/sys") || !strcmp(name, "/dev")))
		return FTW_SKIP_SUBTREE;
	if (kind != FTW_F || !S_ISREG(s->st_mode))
		return FTW_CONTINUE;
	int f = open(name, O_RDONLY);
	if (f >= 0) {
		long n = count(f, 0, s->st_size);
		if (n)
			fprintf(stderr, "%ld in %s\n", n, name);
		files += n;
		close(f);
	}
	return FTW_CONTINUE;
}
int main(int words, char **word)
{
	if (words != 2)
		return 2;
	for (length = 0; sscanf(word[1] + 2 * length, "%2hhx", &want[length]) == 1; length++)
		;
	nftw("/", file, 32, FTW_PHYS | FTW_ACTIONRETVAL);
	DIR *all = opendir("/proc");
	for (struct dirent *e; (e = readdir(all));) {
		int pid = atoi(e->d_name);
		if (!pid || pid == getpid())
			continue;
		char name[64], line[512];
		snprintf(name, sizeof name, "/proc/%d/maps", pid);
		FILE *maps = fopen(name, "r");
		if (!maps)
			continue;
		snprintf(name, sizeof name, "/proc/%d/mem", pid);
		int f = open(name, O_RDONLY);
		long before = memory;
		for (unsigned long from, to; fgets(line, sizeof line, maps);)
			if (sscanf(line, "%lx-%lx r", &from, &to) == 2)
				memory += count(f, from, to);
		if (memory != before)
			fprintf(stderr, "%ld in process %d\n", memory - before, pid);
		fclose(maps);
		if (f >= 0)
			close(f);
	}
	printf("%ld in files, %ld in memory\n", files, memory);
	return 0;
}
