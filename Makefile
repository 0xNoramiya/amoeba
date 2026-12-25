SUDO ?= sudo

.PHONY: rig ablate twins clean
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
