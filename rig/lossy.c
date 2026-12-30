// SPDX-License-Identifier: Apache-2.0
// lossy LINK PERCENT: of the packets to and from the machine behind this tap so many are lost, each by chance, until
// this program ends, and it ends when the tap is gone. For kernels without netem.
#include <bpf/bpf.h>
#include <linux/bpf.h>
#include <net/if.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
int main(int count, char **words)
{
	if (count != 3)
		return 2;
	int tap = if_nametoindex(words[1]), lost = atof(words[2]) / 100 * 0x7fffffff;
	if (!tap)
		return 1;
	struct bpf_insn program[] = {
		{ .code = BPF_JMP | BPF_CALL, .imm = BPF_FUNC_get_prandom_u32 },
		{ .code = BPF_ALU | BPF_RSH | BPF_K, .dst_reg = 0, .imm = 1 },
		{ .code = BPF_JMP32 | BPF_JGE | BPF_K, .dst_reg = 0, .off = 2, .imm = lost },
		{ .code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = 0, .imm = TCX_DROP },
		{ .code = BPF_JMP | BPF_EXIT },
		{ .code = BPF_ALU64 | BPF_MOV | BPF_K, .dst_reg = 0, .imm = TCX_NEXT },
		{ .code = BPF_JMP | BPF_EXIT },
	};
	int it = bpf_prog_load(BPF_PROG_TYPE_SCHED_CLS, "lossy", "GPL", program, sizeof program / sizeof *program, 0);
	LIBBPF_OPTS(bpf_link_create_opts, front, .flags = BPF_F_BEFORE);
	if (it < 0 || bpf_link_create(it, tap, BPF_TCX_EGRESS, &front) < 0 ||
	    bpf_link_create(it, tap, BPF_TCX_INGRESS, &front) < 0) {
		perror("lossy");
		return 1;
	}
	printf("lossy\n");
	fflush(stdout);
	while (if_nametoindex(words[1]) == (unsigned)tap)
		sleep(1);
}
