SUDO ?= sudo

RUST_NEWBORN = target/x86_64-unknown-linux-musl/release/newborn

.PHONY: rig rig-rust ablate twins newborn test same clean
newborn:
	cargo build --release --target x86_64-unknown-linux-musl -p newborn
test:
	cargo fmt --all --check
	cargo clippy --all-targets -- -D warnings
	cargo test
same: newborn
	gcc -O2 -static -o rig/wipes rig/wipes.c
	gcc -O2 -Wall -Wextra -static -o guest/newborn guest/newborn.c
	$(SUDO) unshare --net --pid --mount --fork --mount-proc python3 e2e/newborn-same.py guest/newborn $(RUST_NEWBORN)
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
clean:
	$(SUDO) rm -rf rig/out
	rm -f bpf/*.o rig/*.o rig/hostd rig/server rig/callers rig/upstream rig/bulk rig/wipes rig/reseed guest/newborn
