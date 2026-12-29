# M4.18.9D — Binder Kconfig Verification

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9D
**Kernel source:** `kernel/linux-gregkh` (Linux 6.6.164)
**Date:** 2026-12-07
**Mode:** source and configuration verification only; binderfs was not mounted
on the host or in any container.
**Verdict:** Binder configuration **VERIFIED**; Binder operation **UNVERIFIED**
(requires M4.18.9E boot and runtime tests).

---

## 1. Kconfig Definitions

`drivers/android/Kconfig` defines the only Binder symbols in this tree:

| Symbol | Type | Dependency | Default |
|--------|------|------------|---------|
| `ANDROID_BINDER_IPC` | bool | `MMU` | n |
| `ANDROID_BINDERFS` | bool | `ANDROID_BINDER_IPC` | n |
| `ANDROID_BINDER_DEVICES` | string | `ANDROID_BINDER_IPC` | `"binder,hwbinder,vndbinder"` |
| `ANDROID_BINDER_IPC_SELFTEST` | bool | `ANDROID_BINDER_IPC` | n |

There is no `config ASHMEM` and no `config FS_BINDER` anywhere in this kernel
tree. A recursive Kconfig search returns no match, `drivers/staging/android/`
does not exist, and neither symbol appears in `include/config/auto.conf`,
`include/generated/autoconf.h`, or `nm vmlinux`.

`MMU=y` is already set, so `ANDROID_BINDER_IPC` has no unmet dependency.

---

## 2. Current and Proposed Values

| Symbol | M4.18.9B build (`auto.conf`) | M4.18.9D validated config |
|--------|------------------------------|---------------------------|
| `ANDROID_BINDER_IPC` | `y` | `y` |
| `ANDROID_BINDERFS` | `y` | `y` |
| `ANDROID_BINDER_DEVICES` | `binder,hwbinder,vndbinder` | `binder,hwbinder,vndbinder` |
| `ANDROID_BINDER_IPC_SELFTEST` | not set | not set |
| `ASHMEM` | does not exist | does not exist |
| `FS_BINDER` | does not exist | does not exist |

The repaired config preserves Binder and removes the two dangling `.config`
lines (`CONFIG_ASHMEM=y`, `CONFIG_FS_BINDER=y`) that were added after the 9B
build and never compiled.

The selftest is intentionally **not** enabled in the LEOS kernel: when
`CONFIG_ANDROID_BINDER_IPC_SELFTEST=y`, `binder_selftest_alloc()` runs on every
`binder_ioctl()`, which is inappropriate for production. A separate test build
or a userspace smoke test will be used in M4.18.9E.

---

## 3. BinderFS Semantics (from this kernel's source)

Verified in `drivers/android/binderfs.c`:

1. **Mount is per IPC namespace.** `binderfs_fill_super()` stores
   `get_ipc_ns(current->nsproxy->ipc_ns)` in `binderfs_info`. A binderfs mount
   is therefore tied to the IPC namespace in which it was mounted.
2. **`binder-control` is always created.** `binderfs_binder_ctl_create()` adds
   the control node to the mount root.
3. **Configured devices are created at mount time.** `binderfs_fill_super()`
   iterates `binder_devices_param` (`CONFIG_ANDROID_BINDER_DEVICES`) and calls
   `binderfs_binder_device_create()` for each name. With the LEOS config,
   mounting binderfs creates `binder-control`, `binder`, `hwbinder`, and
   `vndbinder` automatically. Additional devices can be created later through
   `BINDER_CTL_ADD` on `binder-control`.
4. **Minor numbers are dynamic.** `binderfs_binder_device_create()` allocates a
   minor with `ida_alloc_max(&binderfs_minors, ...)` and exposes it in
   `struct binderfs_device` (`major`, `minor`) and in the device inode. There is
   no fixed 10:232/233/234 assignment. The correct values must be read from the
   mounted instance (`ls -l`, `stat`, or the `BINDER_CTL_ADD` result).
5. **`binder-control` is not a Binder IPC device.** It is the management node
   used to add devices; the IPC devices are `binder`, `hwbinder`, `vndbinder`.

This corrects an overstatement in the M4.18.9C audit: the 9C report said
devices are only created through `binder-control`. In fact, the kernel
auto-creates every name listed in `CONFIG_ANDROID_BINDER_DEVICES` at mount
time, in addition to exposing `binder-control`. The 9C point about dynamic
minors and the need for a directory mount target remains correct.

### 3.1 Correct mount sequence

```bash
mkdir -p /dev/binderfs
mount -t binder binder /dev/binderfs
ls -l /dev/binderfs
# expected: binder-control, binder, hwbinder, vndbinder
```

`mount -t binder binder /dev/binder` is wrong: `/dev/binder` is a device path,
not a directory.

---

## 4. Four Verification Levels

The milestone requires keeping these distinct:

| Level | Meaning | 9D status |
|-------|---------|-----------|
| 1. Kernel support | Binder/BinderFS compiled in | **VERIFIED** (`auto.conf`, `autoconf.h`, `nm vmlinux`) |
| 2. BinderFS mount | The filesystem mounts and exposes devices | **NOT PERFORMED** |
| 3. Device availability | `binder`, `hwbinder`, `vndbinder` exist with correct major/minor and permissions | **NOT PERFORMED** |
| 4. Binder IPC | An actual transaction completes between two processes | **NOT PERFORMED** |

M4.18.9B claimed level 1 as if it were level 4. M4.18.9D does not repeat that
error.

---

## 5. M4.18.9E Runtime Test Plan

After the kernel is built and booted in the disposable VM:

1. **Mount binderfs**
   ```bash
   mkdir -p /dev/binderfs
   mount -t binder binder /dev/binderfs
   mount | grep binder
   ```
2. **Inventory devices**
   ```bash
   ls -l /dev/binderfs
   cat /proc/misc | grep -i binder
   ```
   Record the actual major/minor; do not assume 10:232/233/234.
3. **Driver liveness (level 3.5)**
   Open `/dev/binderfs/binder` and issue `BINDER_VERSION`; verify the returned
   protocol version is nonzero.
4. **IPC transaction (level 4)**
   Use a dedicated two-process Binder test (project test binary) or Android
   `servicemanager` once userspace exists. Record the transaction result and
   `dmesg`.
5. **Container visibility**
   Bind-mount the binderfs directory into the LXC container and repeat the
   inventory and version ioctl from inside.
6. **Namespace isolation**
   Mount a second binderfs instance in a different IPC namespace and confirm
   the device sets are independent.

A Binder selftest build is not required for level 3.5; the `BINDER_VERSION`
ioctl exercises the driver without the production cost of
`ANDROID_BINDER_IPC_SELFTEST`.

---

## 6. Verdict

| Question | Verdict |
|----------|---------|
| Are the Binder symbols present and correctly defined? | **YES — VERIFIED** |
| Are dependencies satisfied? | **YES — VERIFIED** |
| Is Binder built into the repaired config? | **YES — VERIFIED** |
| Are ASHMEM/FS_BINDER present? | **NO — they do not exist** |
| Is the mount command documented correctly? | **YES — directory target** |
| Are minor numbers treated as dynamic? | **YES — verified in source** |
| Has binderfs been mounted? | **NO** |
| Has a Binder transaction run? | **NO** |
| Is Binder operational? | **UNVERIFIED — blocked on M4.18.9E** |

**Overall: Binder configuration VERIFIED; runtime UNVERIFIED.** The repaired
kernel is ready to be tested, not declared operational.

---

*End of Binder Kconfig verification.*
