#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Checks whether this server can run virtax and Amoeba, by trying each requirement once. Leaves no changes behind.
# Needs qemu-system-x86, busybox-static, clang, the running kernel's headers and a kernel image in /boot.
#   bash e2e/host-check.sh
set -uo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
K=$(uname -r)
trap 'sudo ip link del amoeba-check 2>/dev/null; sudo rmmod amoeba_check 2>/dev/null; rm -rf "$work"' EXIT
head_() { printf '\n== %s\n' "$*"; }
verdict() { printf 'RESULT %s: %s\n' "$1" "$2"; }

head_ "1. kernel"
uname -r
if [ "$(printf '6.17\n%s\n' "${K%%-*}" | sort -V | head -1)" = 6.17 ]; then
	verdict kernel pass
else verdict kernel fail; fi

head_ "2a. who can open /dev/kvm"
ls -l /dev/kvm
opens='import os,sys; os.close(os.open("/dev/kvm", os.O_RDWR)); print("opened")'
echo "as $(id -un) (groups: $(id -Gn)):"
python3 -c "$opens" 2>&1 | tail -1
echo "as $(id -un) with the group kvm:"
sudo setpriv --reuid "$(id -u)" --regid kvm --clear-groups python3 -c "$opens" 2>&1 | tail -1
echo "as root:"
sudo python3 -c "$opens" 2>&1 | tail -1

head_ "2b. boot a small machine with -accel kvm and nothing to fall back to"
mkdir -p "$work"/r/{bin,proc,sys}
cp "$(command -v busybox)" "$work/r/bin/busybox"
cat >"$work/r/init" <<'E'
#!/bin/busybox sh
/bin/busybox mount -t proc proc /proc; /bin/busybox mount -t sysfs sys /sys
echo "GUEST-UP kernel $(/bin/busybox uname -r)"
/bin/busybox dmesg | /bin/busybox grep -iE 'hypervisor detected|kvm-clock: using'
/bin/busybox grep -m1 'model name' /proc/cpuinfo
i=0; while [ $i -lt 200000 ]; do i=$((i+1)); done; echo "GUEST-LOOP done, uptime $(/bin/busybox cut -d' ' -f1 /proc/uptime)s"
/bin/busybox poweroff -f
E
chmod +x "$work/r/init"
(cd "$work/r" && find . | cpio -o -H newc 2>/dev/null | gzip -1) >"$work/i.gz"
image=$(ls /boot/vmlinuz-* 2>/dev/null | sort -V | tail -1)
echo "image: ${image:-none}"
sudo timeout 60 qemu-system-x86_64 -M q35 -accel kvm -cpu host -m 256 -smp 2 \
	-display none -nodefaults -no-reboot -serial stdio \
	-kernel "$image" -initrd "$work/i.gz" -append 'console=ttyS0 panic=-1 loglevel=4' </dev/null 2>&1 |
	tr -d '\r' | tee "$work/kvm.log" | tail -20
echo "qemu exit ${PIPESTATUS[0]}"
if grep -q GUEST-LOOP "$work/kvm.log" && grep -qi 'hypervisor detected: KVM' "$work/kvm.log"; then
	verdict kvm pass
else verdict kvm fail; fi

head_ "3. CONFIG_MAPPING_DIRTY_HELPERS"
found=unknown
for f in /proc/config.gz "/boot/config-$K" "/lib/modules/$K/build/.config"; do
	if [ -r "$f" ]; then
		echo "read from $f"
		found=$(zcat -f "$f" | grep -E 'CONFIG_MAPPING_DIRTY_HELPERS' || echo absent)
		echo "$found"
		break
	else echo "no $f"; fi
done
echo "in the running kernel:"
sudo grep -E ' (wp_shared_mapping_range|clean_record_shared_mapping_range)$' /proc/kallsyms
case $found in
CONFIG_MAPPING_DIRTY_HELPERS=y) verdict dirty-helpers pass ;;
unknown) verdict dirty-helpers unknown ;;
*) verdict dirty-helpers fail ;;
esac

head_ "4. headers, and a module built, loaded and unloaded"
readlink -f "/lib/modules/$K/build"
dpkg -S "$(readlink -f "/lib/modules/$K/build")" 2>&1 | head -1
mkdir "$work/m"
echo 'obj-m := amoeba_check.o' >"$work/m/Makefile"
cat >"$work/m/amoeba_check.c" <<'E'
#include <linux/module.h>
static int __init check_in(void) { pr_info("amoeba_check: loaded\n"); return 0; }
static void __exit check_out(void) { pr_info("amoeba_check: unloaded\n"); }
module_init(check_in); module_exit(check_out);
MODULE_DESCRIPTION("does nothing"); MODULE_LICENSE("Dual MIT/GPL");
E
ok=1
make -C "/lib/modules/$K/build" M="$work/m" modules 2>&1 | tail -8
[ -f "$work/m/amoeba_check.ko" ] || ok=0
sudo insmod "$work/m/amoeba_check.ko" || ok=0
grep amoeba_check /proc/modules || ok=0
sudo rmmod amoeba_check || ok=0
grep amoeba_check /proc/modules && ok=0
sudo dmesg | grep 'amoeba_check: ' | tail -4
[ $ok = 1 ] && verdict module pass || verdict module fail

head_ "5. eBPF: load bpf/amoeba.bpf.o and attach both programs with tcx to a dummy interface"
ls -l /sys/kernel/btf/vmlinux 2>&1
grep -E 'CONFIG_DEBUG_INFO(_BTF|_NONE)?[= ]' "/lib/modules/$K/build/.config" 2>/dev/null
[ -e /sys/kernel/btf/vmlinux ] && verdict btf pass || verdict btf fail
sudo ip link add amoeba-check type dummy && sudo ip link set amoeba-check up
{
	echo 'member amoeba-check 10.64.0.2 amoeba-check 10.64.0.2'
	echo stat
	sleep 3
} | sudo rig/hostd - bpf/amoeba.bpf.o >"$work/hostd.log" 2>&1 &
sleep 1.5
sudo bpftool net show dev amoeba-check 2>&1 | tee "$work/net.log"
wait
cat "$work/hostd.log"
echo "after the loader has gone:"
sudo bpftool net show dev amoeba-check 2>&1 | grep -E 'tcx|to_guest|from_guest' || echo "nothing attached"
sudo ip link del amoeba-check
ip link show amoeba-check 2>&1
if grep -q 'tcx/ingress.*from_guest' "$work/net.log" && grep -q 'tcx/egress.*to_guest' "$work/net.log" &&
	! grep -qE 'failed|attach ' "$work/hostd.log"; then
	verdict tcx pass
else verdict tcx fail; fi

# virtax requires more of a kernel than the checks above, so its own preflight checks run here too.
head_ "6. what the preflight of virtax itself says, if its source is in ~/src/virtax (nothing is installed)"
pre=~/src/virtax/installer/node/install-node.sh
if [ -r "$pre" ]; then
	git -C ~/src/virtax log -1 --format='virtax %h %cI'
	for f in side_upgrades packaging kernel_new_enough apt_has archive_unanswered no_side_upgrade \
		module_buildable worker_drivers; do
		sed -n "/^$f() {/,/^}/p" "$pre"
	done >"$work/pre.sh"
	if bash -c ". $work/pre.sh; module_buildable $K" 2>&1; then
		verdict virtax-module pass
	else verdict virtax-module fail; fi
	if bash -c ". $work/pre.sh; worker_drivers $K '' single" 2>&1; then
		verdict virtax-drivers pass
	else verdict virtax-drivers fail; fi
else verdict virtax-preflight unknown; fi
