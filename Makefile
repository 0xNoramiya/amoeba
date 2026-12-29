# SPDX-License-Identifier: Apache-2.0
SUDO ?= sudo

RUST_NEWBORN = target/x86_64-unknown-linux-musl/release/newborn

.PHONY: demo rig rig-rust ablate twins newborn check same decide model install e2e soak clean
newborn:
	cargo build --release --target x86_64-unknown-linux-musl -p newborn
# Format, lint and unit tests.
check:
	cargo fmt --all --check
	cargo clippy --all-targets -- -D warnings
	cargo test
	node --test demo/arena/arena.test.js demo/arena/world.test.js demo/arena/one-world.test.js
	python3 e2e/tally_test.py
	python3 e2e/lab_test.py
same: newborn
	gcc -O2 -static -o rig/wipes rig/wipes.c
	gcc -O2 -Wall -Wextra -static -o guest/newborn guest/newborn.c
	$(SUDO) unshare --net --pid --mount --fork --mount-proc python3 e2e/newborn-same.py guest/newborn $(RUST_NEWBORN)
# The daemon as a service on this worker, and the tests against the virtax here. They need ~/virtax-one/env.
install:
	bash deploy/install.sh
e2e: install
	bash rig/images.sh > /dev/null
	cargo build --release --target x86_64-unknown-linux-musl -p swarm
	bash e2e/all.sh
# A thousand divisions, in four families at once. Those that are called off are counted, and up to 1 in 100 may be.
soak: install
	bash rig/images.sh > /dev/null
	python3 e2e/soak.py $(N)
# An arena that divides from 1 machine to 8 while 2,000 play in its 16 rooms, none of which is split. With ROOMS=1 all are
# in one room, and that is halved with the machine. The page is at DISH, which only this server can reach unless you say
# otherwise.
DISH ?= 127.0.0.1:8090
demo: export AMOEBA_DISH = $(DISH)
demo: install
	cargo build --release --target x86_64-unknown-linux-musl -p swarm
	python3 demo/demo.py $(or $(PLAYERS),2000) $(ROOMS)
rig-rust: newborn
	NEWBORN=$(RUST_NEWBORN) bash rig/images.sh
	$(SUDO) python3 rig/divide.py
rig:
	bash rig/images.sh
	$(SUDO) python3 rig/divide.py
ablate:
	bash rig/images.sh
	for s in gate address arp reap; do echo "== without: $$s"; $(SUDO) python3 rig/divide.py --once --skip $$s | grep -E 'copies|FINAL|STAT'; done
	$(SUDO) python3 rig/divide.py --abort
twins:
	bash rig/twins.sh
	$(SUDO) python3 rig/twins.py
# The model of the gate, state by state. Needs Java.
model:
	bash model/check.sh
# What the programs decide, packet by packet.
decide:
	clang -O2 -g -Wall -Werror -target bpf -mcpu=v3 -I/usr/include/$$(uname -m)-linux-gnu -Ibpf -c bpf/amoeba.bpf.c -o bpf/amoeba.bpf.o
	gcc -O2 -fno-strict-aliasing -Wall -static -o rig/decide rig/decide.c -lbpf -lelf -lz -lzstd 2>/dev/null
	$(SUDO) unshare -n sh -c "for i in door daughter; do ip link add \$$i type dummy; ip link set \$$i up; done; rig/decide bpf/amoeba.bpf.o"
clean:
	$(SUDO) rm -rf rig/out
	rm -f bpf/*.o rig/*.o rig/hostd rig/server rig/callers rig/upstream rig/bulk rig/decide rig/wipes rig/reseed rig/find rig/knock rig/asks rig/flood rig/ticks rig/late rig/lossy rig/much rig/boring guest/newborn
