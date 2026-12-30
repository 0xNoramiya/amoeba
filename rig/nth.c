// SPDX-License-Identifier: Apache-2.0
// nth PID N: lets a process run until it is about to make its N-th system call that can change something outside of it,
// counted over all its threads from now on. Then it holds the process there, and prints the call.
// A process that is killed between two such calls leaves the same behind wherever between them it dies. So whoever goes
// through every N has seen all that a death at any moment can leave.
// It prints "ready" when it counts. After "call N: ..." it waits for a word on its input: `kill` kills the process,
// which then has not made the call, and anything else lets it go on. If the input ends before the N-th call it prints
// how many there were.
// Not counted: what only reads, writes to the log, and what wakes another thread of the same process.
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/signalfd.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

static pid_t pid;

// The bpf commands that change something: update, delete, pin, attach, detach, look up and delete, the batches of
// these, and links.
static int changes(uint64_t cmd)
{
	static const uint8_t those[] = { 2, 3, 6, 8, 9, 21, 25, 26, 27, 28, 29, 34 };
	return memchr(those, (int)cmd, sizeof(those)) != NULL;
}

// What a descriptor of the process stands for. 0 if nobody outside sees what is written to it.
static int outside(int fd, char *what, int size)
{
	char path[64];
	snprintf(path, sizeof(path), "/proc/%d/fd/%d", pid, fd);
	ssize_t got = readlink(path, what, size - 1);
	what[got > 0 ? got : 0] = 0;
	return fd > 2 && !strstr(what, "eventfd") && strncmp(what, "pipe:", 5);
}

// The map that a bpf call is about, as the kernel numbers it.
static int map_of(uint64_t attr)
{
	uint32_t fd = 0;
	struct iovec here = { &fd, sizeof(fd) }, there = { (void *)attr, sizeof(fd) };
	char path[64], line[128];
	int id = 0;
	if (process_vm_readv(pid, &here, 1, &there, 1, 0) != sizeof(fd))
		return 0;
	snprintf(path, sizeof(path), "/proc/%d/fdinfo/%u", pid, fd);
	FILE *f = fopen(path, "r");
	while (f && fgets(line, sizeof(line), f))
		sscanf(line, "map_id: %d", &id);
	if (f)
		fclose(f);
	return id;
}

// Whether a call counts, and what it is.
static int counts(uint64_t nr, const uint64_t *a, char *what, int size)
{
	char at[256];
	switch (nr) {
	case SYS_bpf:
		snprintf(what, size, "bpf %d map %d", (int)a[0], a[0] == 28 || a[0] == 6 ? 0 : map_of(a[1]));
		return changes(a[0]);
	case SYS_write:
	case SYS_writev:
	case SYS_pwrite64:
	case SYS_sendto:
	case SYS_sendmsg:
	case SYS_sendmmsg:
		if (!outside(a[0], at, sizeof(at)))
			return 0;
		snprintf(what, size, "send %s", at);
		return 1;
	case SYS_rename:
	case SYS_renameat:
	case SYS_renameat2:
	case SYS_unlink:
	case SYS_unlinkat:
	case SYS_mkdir:
	case SYS_mkdirat:
	case SYS_ftruncate: snprintf(what, size, "file %d", (int)nr); return 1;
	}
	return 0;
}

// Takes hold of all threads. New ones may appear meanwhile, so it looks until there are none.
static int seize(void)
{
	static uint8_t known[1 << 22];
	char path[32];
	int all = 0;
	snprintf(path, sizeof(path), "/proc/%d/task", pid);
	for (int more = 1; more;) {
		DIR *dir = opendir(path);
		more = 0;
		for (struct dirent *d; dir && (d = readdir(dir));) {
			int tid = atoi(d->d_name);
			if (!tid || known[tid])
				continue;
			known[tid] = 1;
			// A thread whose parent we hold already is held from its beginning, and this fails.
			if (ptrace(PTRACE_SEIZE, tid, 0, PTRACE_O_TRACESYSGOOD | PTRACE_O_TRACECLONE))
				continue;
			ptrace(PTRACE_INTERRUPT, tid, 0, 0);
			more = 1;
			all++;
		}
		if (dir)
			closedir(dir);
	}
	return all;
}

int main(int argc, char **argv)
{
	setvbuf(stdout, NULL, _IOLBF, 0);
	if (argc != 3 || (pid = atoi(argv[1])) <= 0) {
		fprintf(stderr, "nth PID N\n");
		return 2;
	}
	long n = 0, last = atol(argv[2]);
	sigset_t chld;
	sigemptyset(&chld);
	sigaddset(&chld, SIGCHLD);
	sigprocmask(SIG_BLOCK, &chld, NULL);
	struct pollfd wait[] = { { signalfd(-1, &chld, SFD_CLOEXEC | SFD_NONBLOCK), POLLIN, 0 }, { 0, POLLIN, 0 } };
	int held = seize(), waiting = held;
	if (!held) {
		printf("nothing to hold: %s\n", strerror(errno));
		return 1;
	}
	for (;;) {
		int status;
		pid_t tid = waitpid(-1, &status, __WALL | WNOHANG);
		if (!tid) {
			// Every thread is held once at the beginning, and only then all their calls are seen.
			if (!waiting) {
				printf("ready\n");
				waiting = -1;
			}
			struct signalfd_siginfo info;
			poll(wait, 2, 1000);
			while (read(wait[0].fd, &info, sizeof(info)) > 0)
				;
			if (wait[1].revents) {
				printf("over: %ld calls\n", n);
				return 0;
			}
			continue;
		}
		if (tid < 0) {
			printf("gone: %ld calls\n", n);
			return 0;
		}
		if (!WIFSTOPPED(status))
			continue;
		int signal = WSTOPSIG(status), event = status >> 16;
		if (event == PTRACE_EVENT_STOP) {
			waiting -= waiting > 0;
			ptrace(PTRACE_SYSCALL, tid, 0, 0);
			continue;
		}
		if (event) {
			ptrace(PTRACE_SYSCALL, tid, 0, 0);
			continue;
		}
		if (signal != (SIGTRAP | 0x80)) {
			ptrace(PTRACE_SYSCALL, tid, 0, signal);
			continue;
		}
		struct __ptrace_syscall_info it;
		char what[320] = "", word[16] = "";
		if (waiting < 0 && ptrace(PTRACE_GET_SYSCALL_INFO, tid, sizeof(it), &it) > 0 &&
		    it.op == PTRACE_SYSCALL_INFO_ENTRY &&
		    counts(it.entry.nr, (uint64_t *)it.entry.args, what, sizeof(what)) && ++n == last) {
			// The other threads go on until their next system call and are held there, since nobody lets them on.
			printf("call %ld: %s\n", n, what);
			if (read(0, word, sizeof(word) - 1) > 0 && !strncmp(word, "kill", 4))
				kill(pid, SIGKILL);
			return 0;
		}
		ptrace(PTRACE_SYSCALL, tid, 0, 0);
	}
}
