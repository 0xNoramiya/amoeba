<!-- SPDX-License-Identifier: Apache-2.0 -->
# Host check: can `amoeba` run virtax?

**Yes.** Every condition that virtax's installer checks is met. One thing is missing, the kernel's BTF, which neither the installer nor our programs need. One question only an installation can answer: do virtax's machines really run on this server, which is a virtual machine itself? They do, as `e2e/smoke.sh` showed afterwards ([`m0/smoke.txt`](evidence/m0/smoke.txt)).

| | |
|---|---|
| Server | `amoeba`, a boxd machine in Frankfurt: 8 processors (AMD EPYC, with `svm`), 32 GiB, Ubuntu 24.04.5 |
| Checked | 25 December 2026, with `bash e2e/host-check.sh` |
| Raw output | [`m0/host-check.txt`](evidence/m0/host-check.txt). What follows is taken from there |

| Check | Result |
|---|---|
| 1. Kernel 6.17 or later | pass |
| 2. `/dev/kvm` opens, and a machine boots with it | pass, for root and the group `kvm` |
| 3. `CONFIG_MAPPING_DIRTY_HELPERS=y` | pass, once the headers were installed |
| 4. Kernel headers install, and a module can be built, loaded and unloaded | pass, with headers from boxd's own apt repository |
| 5a. The kernel has BTF (`/sys/kernel/btf/vmlinux`) | **fail**, the kernel is built without debug information. Nothing here needs it |
| 5b. `bpf/amoeba.bpf.o` loads and attaches with tcx | pass |
| 6. The preflight of virtax itself | pass, module and drivers |

## 1. Kernel

`uname -r`

```
6.18.0-boxd6
```

This is boxd's own build. It comes from outside the machine: `/boot` was empty.

## 2. KVM

`ls -l /dev/kvm`, and then opening it for reading and writing as three users:

```
crw-rw---- 1 root kvm 10, 232 Dec 24 23:52 /dev/kvm
as boxd (groups: boxd adm dialout cdrom floppy sudo audio dip video plugdev docker):
PermissionError: [Errno 13] Permission denied: '/dev/kvm'
as boxd with the group kvm:
opened
as root:
opened
```

The user `boxd` is not in the group `kvm`. That does no harm, because virtax's worker runs as root. So nothing was changed.

A small machine booted with `qemu-system-x86_64 -M q35 -accel kvm -cpu host -m 256 -smp 2 ...`, with no second accelerator to fall back to:

```
image: /boot/vmlinuz-7.0.0-56-generic
GUEST-UP kernel 7.0.0-56-generic
[    0.000000] Hypervisor detected: KVM
[    0.000000] kvm-clock: Using msrs 4b564d01 and 4b564d00
model name	: AMD EPYC
qemu exit 0
```

The kernel image is Ubuntu's. `linux-image-virtual-hwe-24.04` could not be installed as planned: boxd's image pins Ubuntu's kernel packages to priority -1 in `/etc/apt/preferences.d`. We left the pin as it was, downloaded the package `linux-image-7.0.0-56-generic`, and copied only its `vmlinuz` into `/boot`. Only the rig and this check boot it.

## 3. CONFIG_MAPPING_DIRTY_HELPERS

`/proc/config.gz` and `/boot/config-6.18.0-boxd6` do not exist. The option is in `/lib/modules/6.18.0-boxd6/build/.config`, which the headers bring:

```
CONFIG_MAPPING_DIRTY_HELPERS=y
```

The running kernel has the functions too, by `/proc/kallsyms`:

```
ffffffff815a6d20 T wp_shared_mapping_range
ffffffff815a6dc0 T clean_record_shared_mapping_range
```

## 4. Headers and a module

`/lib/modules/$(uname -r)` did not exist on the new machine. `apt-get install linux-headers-6.18.0-boxd6` found the package in boxd's repository, `https://storage.googleapis.com/boxd-releases/apt/guest-kernel`. Then a module that does nothing was built against them, loaded and unloaded:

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

`rig/hostd - bpf/amoeba.bpf.o` attached both programs to a dummy interface. `bpftool net show dev amoeba-check` says:

```
amoeba-check(8) tcx/ingress from_guest prog_id 59 link_id 8
amoeba-check(8) tcx/egress to_guest prog_id 58 link_id 7
```

So this kernel's verifier accepts both programs. The numbers of programs and links differ from run to run. Links and interface were gone afterwards.

## 6. The preflight of virtax itself

virtax's `installer/node/install-node.sh` checks more of a kernel than the steps above. We took its functions `module_buildable` and `worker_drivers` from virtax at `534750ce8` and ran them here. Both pass:

```
virtax 534750ce8 2026-12-25T17:48:39+02:00
RESULT virtax-module: pass
RESULT virtax-drivers: pass
```
