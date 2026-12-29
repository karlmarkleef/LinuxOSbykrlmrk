# M4.18.9C — Binder Readiness Audit

**Project:** Mark Linux / LEOS
**Kernel source:** `kernel/linux-gregkh`
**Audit date:** 2026-12-07
**Mode:** read-only. No binderfs mount, device-node creation, module load, or
container change was performed.
**Verdict:** **PARTIALLY VERIFIED (configuration/artifact) / UNVERIFIED
(operation)** — Binder is compiled into the kernel, but it is not operational
and has never been exercised.

---

## 1. What Is Verified

The build-time configuration and the compiled image both contain Binder:

| Item | Evidence | Status |
|------|----------|--------|
| `CONFIG_ANDROID_BINDER_IPC=y` | `include/config/auto.conf`, `include/generated/autoconf.h` | **VERIFIED** |
| `CONFIG_ANDROID_BINDERFS=y` | `auto.conf`, `autoconf.h` | **VERIFIED** |
| `CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"` | `auto.conf` (unquoted serialization) | **VERIFIED** |
| Binder code in `vmlinux` | `nm vmlinux` shows `binder_add_fixup`, `binder_alloc_*`, `binder_alloc_deferred_release`, etc. | **VERIFIED** |
| Binder built-in, not a module | `modules.builtin` lists `kernel/drivers/android/binder.ko`; no `binder.ko` file is present | **VERIFIED** |
| `modules.builtin.modinfo` metadata | `binder.license=GPL v2`, `binder.file=drivers/android/binder`, `binder.parmtype=devices:charp` | **VERIFIED** |

This is a genuine Binder-enabled kernel build. It is not a runtime proof.

---

## 2. What Is Not Verified

| Runtime prerequisite | State at audit | Status |
|----------------------|----------------|--------|
| Kernel booted on LEOS target | Not deployed; `/boot/vmlinuz-linux` is the Nov 27 kernel | **NOT PERFORMED** |
| Binderfs mounted | No `/dev/binderfs` on host or in container | **NOT PERFORMED** |
| `/dev/binder` / `hwbinder` / `vndbinder` nodes | Absent on host and in container | **ABSENT** |
| `binder-control` device | Absent | **ABSENT** |
| Android `servicemanager` | No Android userspace | **ABSENT** |
| Any Binder ioctl/transaction test | None run | **NOT PERFORMED** |
| Container binder mount | LXC config lines are commented out | **NOT CONFIGURED** |
| dmesg Binder initialization | No target boot | **UNVERIFIED** |

The LXC configuration explicitly leaves Binder for later:

```
# Binder/ashmem mounts (to be added after kernel with binder support is installed)
# lxc.mount.entry = /dev/binder dev/binder none bind,create=file,optional 0 0
# lxc.mount.entry = /dev/hwbinder dev/hwbinder none bind,create=file,optional 0 0
# lxc.mount.entry = /dev/vndbinder dev/vndbinder none bind,create=file,optional 0 0
# lxc.mount.entry = /dev/ashmem dev/ashmem none bind,create=file,optional 0 0
```

The comments also show the obsolete `/dev/ashmem` plan.

**Operational Binder status: NO / UNVERIFIED.**

---

## 3. Technical Corrections to the 9B Binder Report

### 3.1 ASHMEM does not exist in Linux 6.6

`CONFIG_ASHMEM` is not a symbol in this kernel tree. `drivers/staging/android/`
does not exist, and `nm vmlinux` has no ashmem symbols. ASHMEM was removed from
the upstream kernel before 6.6; Android 14 uses `memfd`/`ASharedMemory`, not
`/dev/ashmem`.

The 9B report’s rows for `CONFIG_ASHMEM=y` and `/dev/ashmem` (10:234) are
**false/obsolete** and should be removed from the design.

### 3.2 `CONFIG_FS_BINDER` is not a symbol

There is no `config FS_BINDER` in the tree. The correct option is
`CONFIG_ANDROID_BINDERFS=y`, which is present. The `.config` line
`CONFIG_FS_BINDER=y` is dangling and was never compiled (see
`KERNEL_ARTIFACT_VERIFICATION.md` §4).

### 3.3 The binderfs mount command is wrong

The report gives:

```bash
mount -t binder binder /dev/binder
```

`/dev/binder` is a device file path, not a directory. A binderfs mount target
must be a directory. The correct form is:

```bash
mkdir -p /dev/binderfs
mount -t binder binder /dev/binderfs
ls -l /dev/binderfs
```

After the mount, `binder-control` appears. Devices are created through
`binder-control` (Binderfs `BINDER_CTL_ADD`) or by the Android init sequence;
the exact device set depends on the userspace setup. The configured
`CONFIG_ANDROID_BINDER_DEVICES` list is not a substitute for the binderfs
mount sequence.

### 3.4 Device minor numbers are not fixed at 10:232/233/234

The report claims:

| Device | Report minor |
|--------|--------------|
| `/dev/binder` | 10:232 |
| `/dev/hwbinder` | 10:233 |
| `/dev/vndbinder` | 10:233 (duplicate) |
| `/dev/ashmem` | 10:234 |

Binder and binderfs devices use **dynamic** misc minors. There is no fixed
10:232/233/234 assignment. The duplicate 10:233 for both `hwbinder` and
`vndbinder` is internally impossible. Minor numbers must be read from the
actual device nodes after boot; they are not a design constant.

### 3.5 vsock is not the container↔host transport for LXC

The target kernel has vsock built in (`CONFIG_VSOCKETS=y`,
`CONFIG_VIRTIO_VSOCKETS=y`), and the WSL host also has vsock
(`CONFIG_VSOCKETS=y`, `CONFIG_VIRTIO_VSOCKETS=m`, `/dev/vsock` at 10:259),
contradicting the baseline’s “virtio-vsock NOT PRESENT” claim.

However, **LXC containers share the host kernel**. vsock is a
virtual-machine-to-host transport; it is not the mechanism by which an LXC
container talks to its host. For LXC:

- Binder devices are shared through the kernel’s binderfs and bind-mounted into
  the container.
- DMA-BUF file descriptors are passed over Unix domain sockets with
  `SCM_RIGHTS`.
- Audio/input can use Unix sockets, shared memory, or PipeWire/uinput devices.

The MAI design’s “Binder via vsock,” “DMA-BUF via vsock,” and “audio/input via
vsock” channels are architecturally mismatched for LXC. This is a design
defect independent of whether vsock is compiled in.

---

## 4. Container Binder Readiness

The container is running, but it is not Binder-ready:

| Check | Result |
|-------|--------|
| `/dev/binder` in container | absent |
| `/dev/hwbinder` in container | absent |
| `/dev/vndbinder` in container | absent |
| `/dev/binderfs` in container | absent |
| Binder mounts in LXC config | commented out |
| Android `servicemanager` | absent |
| Android `init`/`zygote`/`system_server` | absent |
| Container privilege | privileged (`UNPRIVILEGED false`), unconfined, no seccomp |
| Effective memory/CPU limits | `max` (not applied) |

Even if binderfs were mounted on the host, the container would need a bind
mount or a mount namespace setup that exposes the binderfs directory. The
current config does not do that.

---

## 5. What Would Prove Binder Operational

A minimal, evidence-producing sequence:

1. Boot the fixed kernel in a **disposable** VM (not the main system).
2. Confirm the kernel release: `uname -a`.
3. Mount binderfs on a directory:
   ```bash
   mkdir -p /dev/binderfs
   mount -t binder binder /dev/binderfs
   ls -l /dev/binderfs
   ```
4. Confirm `binder-control` and create/verify `binder`, `hwbinder`,
   `vndbinder`.
5. Run a Binder transaction test. Options:
   - the kernel’s Binder selftest, if enabled (`CONFIG_ANDROID_BINDER_IPC_SELFTEST`);
   - a small userspace Binder open/ioctl test;
   - Android `servicemanager` + `service list` once Android userspace exists.
6. Check `dmesg` for Binder initialization errors.
7. Bind-mount the binderfs directory into the container and verify from inside:
   ```bash
   lxc-attach -n marklinux-android -- ls -l /dev/binderfs
   ```
8. Run a transaction across the container boundary and confirm it completes.

Only step 8 would justify the statement “Binder is operational in the
container.”

---

## 6. Risk Assessment

| Risk | Severity | Notes |
|------|----------|-------|
| Claiming Binder is ready from config only | High | The 9B report already does this; config is not runtime proof. |
| Wrong mount target (`/dev/binder`) | Medium | Causes immediate mount failure and misleading troubleshooting. |
| Fixed minor numbers | Medium | Leads to incorrect device-node creation and permission rules. |
| Obsolete ASHMEM plan | Medium | Wastes implementation effort; Android 14 does not use it. |
| vsock design mismatch | High | The proposed graphics/audio/input/binder transport will not work as designed for LXC. |
| Privileged container with Binder | High | Binder exposes a large kernel attack surface; the container has no seccomp/AppArmor boundary. |

---

## 7. Verdict

| Question | Verdict |
|----------|---------|
| Is Binder compiled into the kernel? | **YES — VERIFIED** |
| Is binderfs compiled in? | **YES — VERIFIED** |
| Are ASHMEM/FS_BINDER compiled in? | **NO — symbols do not exist** |
| Has binderfs been mounted? | **NO** |
| Are Binder devices present? | **NO** |
| Has any Binder transaction run? | **NO** |
| Is Binder operational? | **NO — UNVERIFIED** |
| Is the container Binder-ready? | **NO** |

**Overall: PARTIALLY VERIFIED.** The kernel has the Binder code, but M4.18.9B
did not validate Binder operation and its device/mount documentation is
technically wrong.

---

*End of Binder readiness audit.*
