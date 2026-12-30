# SPDX-License-Identifier: Apache-2.0
# What each target needs, and what it answers, is in docs/build.md.
SUDO ?= sudo
MUSL = x86_64-unknown-linux-musl
RUST_NEWBORN = target/$(MUSL)/release/newborn
# Where the page of the demo is. Only this server can reach it, unless you say otherwise.
DISH ?= 127.0.0.1:8090

.PHONY: check format figures newborn decide model rig rig-rust ablate twins same install e2e soak demo clean

# ---- On any computer, without root, virtax or KVM

# Format, lines, links, figures, lint and unit tests.
check:
	bash tools/format.sh --check
	python3 tools/lint.py
	python3 tools/figures --check
	cargo clippy --all-targets -- -D warnings
	cargo test
	node --test demo/arena/arena.test.js demo/arena/world.test.js demo/arena/one-world.test.js site/site.test.mjs
	python3 e2e/tally_test.py
	python3 e2e/lab_test.py
format:
	bash tools/format.sh
# The charts and diagrams, and their captions in the documents, from the raw outputs in docs/evidence.
figures:
	python3 tools/figures
newborn:
	cargo build --release --target $(MUSL) -p newborn
# The model of the gate, state by state. Needs Java.
model:
	bash model/check.sh

# ---- With root, in network namespaces or in QEMU

# What the eBPF programs decide, packet by packet.
decide:
	clang -O2 -g -Wall -Werror -target bpf -mcpu=v3 -I/usr/include/$$(uname -m)-linux-gnu -Ibpf \
		-c bpf/amoeba.bpf.c -o bpf/amoeba.bpf.o
	gcc -O2 -fno-strict-aliasing -Wall -static -o rig/decide rig/decide.c -lbpf -lelf -lz -lzstd 2>/dev/null
	$(SUDO) unshare -n sh -c "for i in door daughter; do ip link add \$$i type dummy; ip link set \$$i up; done; \
		rig/decide bpf/amoeba.bpf.o"
# A division between two QEMU machines, without virtax.
rig:
	bash rig/images.sh
	$(SUDO) python3 rig/divide.py
rig-rust: newborn
	NEWBORN=$(RUST_NEWBORN) bash rig/images.sh
	$(SUDO) python3 rig/divide.py
# The same with one step left out at a time.
ablate:
	bash rig/images.sh
	for s in gate address arp reap; do \
		echo "== without: $$s"; \
		$(SUDO) python3 rig/divide.py --once --skip $$s | grep -E 'copies|FINAL|STAT'; \
	done
	$(SUDO) python3 rig/divide.py --abort
# Whether two copies of a machine draw the same random numbers.
twins:
	bash rig/twins.sh
	$(SUDO) python3 rig/twins.py
# Whether the guest service in Rust does the same as the first one, in C.
same: newborn
	gcc -O2 -static -o rig/wipes rig/wipes.c
	gcc -O2 -Wall -Wextra -static -o guest/newborn guest/newborn.c
	$(SUDO) unshare --net --pid --mount --fork --mount-proc \
		python3 e2e/newborn-same.py guest/newborn $(RUST_NEWBORN)

# ---- On a virtax worker, with ~/virtax-one/env

# The daemon as a service.
install:
	bash deploy/install.sh
# Every test against the virtax here.
e2e: install
	bash rig/images.sh > /dev/null
	cargo build --release --target $(MUSL) -p swarm
	bash e2e/all.sh
# A thousand divisions, in four families at once. Those that are called off are counted, and up to 1 in 100 may be.
soak: install
	bash rig/images.sh > /dev/null
	python3 e2e/soak.py $(N)
# An arena that divides from 1 machine to 8 while 2,000 play in its 16 rooms, none of which is split. With ROOMS=1 all
# are in one room, and that is halved with the machine.
demo: export AMOEBA_DISH = $(DISH)
demo: install
	cargo build --release --target $(MUSL) -p swarm
	python3 demo/demo.py $(or $(PLAYERS),2000) $(ROOMS)

clean:
	$(SUDO) rm -rf rig/out
	rm -f bpf/*.o rig/*.o guest/newborn $(addprefix rig/,hostd server callers upstream bulk decide wipes reseed \
		find knock asks flood ticks late lossy much boring toobig layers)
