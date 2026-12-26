<!-- SPDX-License-Identifier: Apache-2.0 -->
# Host check: can `amoeba` run virtax?

**Verdict: can run virtax.** Every condition virtax's installer checks is met. One thing is missing, the kernel's BTF, which neither the installer nor our programs ask for. What only an installation can show, that virtax's machines really run one level deeper, `e2e/smoke.sh` showed afterwards (`docs/evidence/m0/smoke.txt`).

The server: a boxd machine, 8 processors (AMD EPYC, with `svm`), 32 GiB, Ubuntu 24.04.5, Frankfurt. Checked on 25 December 2026 with `bash e2e/host-check.sh`. Its whole output is in `docs/evidence/m0/host-check.txt`; what follows is taken from there.

| Check | Result |
|---|---|
| 1. Kernel 6.17 or later | pass |
| 2. KVM opens, and boots a machine | pass, for root and the group `kvm` |
| 3. `CONFIG_MAPPING_DIRTY_HELPERS=y` | pass, once the headers were installed |
| 4. Headers, a module built, loaded, unloaded | pass, headers from boxd's own apt repository |
| 5a. `/sys/kernel/btf/vmlinux` | **fail**, the kernel is built without debug information |
| 5b. `bpf/amoeba.bpf.o` loaded and attached with tcx | pass |
| 6. The preflight of virtax itself | pass, module and drivers |

## 1. Kernel

`uname -r`

```
6.18.0-boxd6
```

boxd's own build. It comes from outside the machine: `/boot` was empty.

## 2. KVM

`ls -l /dev/kvm`, then opening it for reading and writing as three users.

```
crw-rw---- 1 root kvm 10, 232 Dec 24 23:52 /dev/kvm
as boxd (groups: boxd adm dialout cdrom floppy sudo audio dip video plugdev docker):
PermissionError: [Errno 13] Permission denied: '/dev/kvm'
as boxd with the group kvm:
opened
as root:
opened
```

The user `boxd` is not in the group `kvm`. virtax's worker runs as root, so nothing was changed.

`qemu-system-x86_64 -M q35 -accel kvm -cpu host -m 256 -smp 2 ...`, with no second accelerator to fall back to:

```
image: /boot/vmlinuz-7.0.0-56-generic
GUEST-UP kernel 7.0.0-56-generic
[    0.000000] Hypervisor detected: KVM
[    0.000000] kvm-clock: Using msrs 4b564d01 and 4b564d00
model name	: AMD EPYC
qemu exit 0
```

The image is Ubuntu's. `linux-image-virtual-hwe-24.04` could not be installed as planned: boxd's image pins Ubuntu's kernel packages to priority -1 in `/etc/apt/preferences.d`. The pin was left alone. The package `linux-image-7.0.0-56-generic` was downloaded and only its `vmlinuz` copied into `/boot`. Nothing boots into it but the rig and this check.

## 3. CONFIG_MAPPING_DIRTY_HELPERS

`/proc/config.gz` and `/boot/config-6.18.0-boxd6` do not exist. In `/lib/modules/6.18.0-boxd6/build/.config`:

```
CONFIG_MAPPING_DIRTY_HELPERS=y
```

The running kernel has the functions too, from `/proc/kallsyms`:

```
ffffffff815a6d20 T wp_shared_mapping_range
ffffffff815a6dc0 T clean_record_shared_mapping_range
```

## 4. Headers and a module

`/lib/modules/$(uname -r)` did not exist on the new machine. `apt-get install linux-headers-6.18.0-boxd6` found the package in boxd's repository, `https://storage.googleapis.com/boxd-releases/apt/guest-kernel`. Then a module that does nothing was built against it:

```
  LD [M]  amoeba_check.ko
amoeba_check 12288 0 - Live 0x0000000000000000 (O)
amoeba_check: loaded
amoeba_check: unloaded
```

Modules need no signature here (`# CONFIG_MODULE_SIG is not set`).

## 5. eBPF

`ls -l /sys/kernel/btf/vmlinux`

```
ls: cannot access '/sys/kernel/btf/vmlinux': No such file or directory
CONFIG_DEBUG_INFO_NONE=y
```

`rig/hostd - bpf/amoeba.bpf.o` with a dummy interface, then `bpftool net show dev amoeba-check`:

```
amoeba-check(5) tcx/ingress from_guest prog_id 44 link_id 2
amoeba-check(5) tcx/egress to_guest prog_id 43 link_id 1
```

So this kernel's verifier accepts both programs. (The numbers of programs and links differ from run to run.) Links and interface were gone afterwards.

## 6. The preflight of virtax itself

`installer/node/install-node.sh` of virtax asks more of a kernel than the checks above. Its functions `module_buildable` and `worker_drivers`, taken from virtax at `534750ce8` and run here, refuse nothing:

```
virtax 534750ce8 2026-12-25T17:48:39+02:00
RESULT virtax-module: pass
RESULT virtax-drivers: pass
```
