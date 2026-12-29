# M4.18.9E — Disposable VM Design

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Status:** **DESIGN / PREPARATION ONLY — no VM created, no kernel booted**
**Date:** 2026-12-07

---

## 1. Objective

Prove, with runtime evidence, that the M4.18.9D kernel:

1. boots as a real kernel (not merely compiles),
2. mounts SquashFS/XZ and EROFS/microLZMA images,
3. provides overlayfs and user namespaces,
4. drives VMware display, NIC, SCSI disk, and absolute pointer,
5. mounts BinderFS and completes an actual Binder transaction,
6. exposes Binder to an isolated IPC namespace / container-like environment.

This document defines the environment and test sequence. Result documents will
be created only from observed output.

---

## 2. Non-Goals and Safety

- Do **not** modify existing VMs (`arch-rescue`, `m4169-leos-gui`, or any
  `marklinux-install-test` instance found elsewhere).
- Do **not** attach physical disks, USB devices, or host folders.
- Do **not** modify the existing ISO or the existing kernel artifacts.
- Do **not** install the kernel on the host or alter GRUB/EFI.
- Do **not** treat a GRUB menu or `bzImage` load as a successful boot.

Every artifact is new and versioned. The VM is disposable: on completion (or
failure) it can be powered off and deleted without affecting the project.

---

## 3. VM Specification

| Property | Value | Rationale |
|----------|-------|-----------|
| Name | `m4189e-binder-test` | milestone-scoped |
| Location | `H:\LinuxOSbykrlmrk\MAI\VMs\m4189e-binder-test\` | preferred workspace |
| Guest OS | Linux 6.6.164-leos-m4.18.9e (test image) | built in 9D gate |
| Firmware | BIOS (phase 1) | simplest reproducible boot; UEFI is a later check |
| vCPU | 2 | sufficient, leaves host responsive |
| RAM | 4096 MB | kernel + initramfs + test images |
| Disk | 16 GB SCSI, PVSCSI | exercises `VMWARE_PVSCSI` |
| NIC | vmxnet3, NAT | exercises `VMXNET3` |
| Display | VMware SVGA | exercises `DRM_VMWGFX` |
| Input | PS/2 + vmmouse | exercises `MOUSE_PS2_VMMOUSE` |
| Shared folders | none | isolation |
| Snapshots | none | disposable |
| Autostart | disabled | explicit control only |

Creation uses only VMware Workstation's own tools (`vmware-vdiskmanager.exe`,
`vmrun.exe`), both verified present under
`C:\Program Files\VMware\VMware Workstation\`. No existing VMX is edited.

---

## 4. Boot Media Strategy

Two independent media, built in this order. Phase 1 must pass before phase 2 is
attempted; a phase-2 failure does not invalidate phase-1 Binder evidence.

### 4.1 Phase 1 — purpose-built binder/filesystem test ISO

New file:
`builds/iso/Mark-Linux-M4.18.9E-binder-smoke.iso`

Contents:

```
/boot/grub/grub.cfg
/boot/bzImage                     (new kernel)
/boot/initramfs-m4189e.img        (new initramfs)
/boot/test/squashfs-xz.sfs        (small image, XZ)
/boot/test/erofs-lzma.erofs       (small image, microLZMA)
```

The initramfs contains:

- static busybox (verified: `/usr/bin/busybox` is statically linked),
- `/init` script,
- the Binder smoke binary (project test tool),
- no host files.

Build tools verified present in WSL: `cpio`, `gzip`, `grub-mkrescue`,
`xorriso`, `mksquashfs`, `mkfs.erofs`, `gcc`. No package installation is
required for phase 1.

`/init` performs, in order, with every step logged to the serial console and
`/run/m4189e-results.txt`:

1. Mount `proc`, `sysfs`, `devtmpfs`, `tmpfs`.
2. Print `uname -a`, `/proc/cmdline`, `/proc/version`.
3. `mount -t squashfs` the XZ image; read a known file; record result.
4. `mount -t erofs` the microLZMA image; read a known file; record result.
5. Create tmpfs lower/upper/work/merged; mount overlay; write/read a file.
6. `unshare -U` a user namespace; verify `id -u` maps to 0 inside.
7. `mount -t binder binder /dev/binderfs`; list devices; record major/minor.
8. Run the Binder smoke test:
   - `BINDER_VERSION` ioctl on `binder`,
   - `BINDER_CTL_ADD` a named device through `binder-control`,
   - a two-process transaction (context manager + one client),
   - remove the created device.
9. Mount a second binderfs in a new IPC namespace; verify independence.
10. Inspect `dmesg` for `vmwgfx`, `vmxnet3`, `vmw_pvscsi`, `binder`.
11. Power off with a machine-readable final line:
    `M4189E_RESULT=PASS` or `FAIL:<step>`.

The serial log is captured by VMware to a file on the host so evidence survives
even if the guest hangs.

### 4.2 Phase 2 — LEOS live ISO with the new kernel (conditional)

Only if phase 1 passes. Create a **copy**:

`builds/iso/Mark-Linux-M4.18.9E-leos-kernel-test.iso`

Plan:

1. Extract the existing ISO to a new staging directory.
2. Replace `/marklinux/boot/x86_64/vmlinuz-linux` with the new `bzImage`.
3. Determine initramfs compatibility:
   - First attempt: keep the existing ArchISO initramfs. The new kernel has
     `ISO9660_FS`, `BLK_DEV_SR`, `BLK_DEV_LOOP`, `OVERLAY_FS`, `SQUASHFS`,
     `EROFS_FS` built in, so the initramfs should not need version-matched
     modules for the boot path.
   - If module-load failures or a missing root block the boot, rebuild the
     initramfs for release `6.6.164-leos-m4.18.9e`. That may require extracting
     the airootfs and running `mkinitcpio` in an Arch environment; it is a
     separate sub-task and must not be faked.
4. Repack to the new ISO path; never overwrite the original.
5. Boot and verify: kernel version, cmdline, root mount, overlay, systemd,
   Hyprland/LEOS start, network, display, and container prerequisites.

If phase 2 cannot be made to boot without unapproved host changes, the result
is recorded as **BLOCKED** with the earliest reproducible failure, not as a
kernel failure without evidence.

---

## 5. Binder Verification Levels

Each level is reported separately; none implies the next.

| Level | Test | Pass criterion |
|-------|------|----------------|
| 1. Kernel support | `grep` config, `nm vmlinux` | symbols present (already 9D) |
| 2. BinderFS mount | `mount -t binder binder /dev/binderfs` | exit 0, mount visible |
| 3. Device availability | `ls -l /dev/binderfs`; `stat` | `binder`, `hwbinder`, `vndbinder`, `binder-control`; dynamic major/minor recorded |
| 4. Driver liveness | `BINDER_VERSION` ioctl | ioctl returns 0, protocol version nonzero |
| 5. Device allocation | `BINDER_CTL_ADD` on `binder-control` | new device created with recorded minor, then removable |
| 6. IPC transaction | two-process context-manager test | server receives `BR_TRANSACTION`; client observes completion/reply |
| 7. Namespace isolation | second binderfs in new IPC namespace | independent device set; first mount unaffected |
| 8. Container visibility | bind-mount binderfs into a test mount namespace | test can open device and issue `BINDER_VERSION` |

No fixed major/minor numbers are assumed. Values are read from the mounted
instance.

---

## 6. VMware Driver Runtime Checks

| Driver | Check | Evidence |
|--------|-------|----------|
| `vmwgfx` | `dmesg \| grep vmwgfx`, `/sys/class/drm/card0`, fbcon | log lines + device nodes |
| `vmxnet3` | `ip link`, `ethtool -i`, DHCP or static link | interface name, driver string, ping/gateway |
| `vmw_pvscsi` | `dmesg \| grep pvscsi`, `/sys/block` | controller probe + disk device |
| `vmmouse` | `dmesg \| grep -i vmmouse`, `/proc/bus/input/devices` | input device present |
| `DRM_FBDEV_EMULATION` | `/dev/fb0`, console output | device node + visible console |
| `FRAMEBUFFER_CONSOLE` | kernel messages on screen | screenshot/serial |

A driver that probes but does not function (e.g., no carrier, no modeset) is
reported as **PARTIAL**, not PASS.

---

## 7. Container/LXC Compatibility Checks

The repaired kernel should provide:

| Requirement | Symbol | Test |
|-------------|--------|------|
| User namespaces | `USER_NS` | `unshare -U -r id` |
| Mount namespaces | `NAMESPACES`/`MOUNT_NS` | `unshare -m` |
| PID/net/UTS/IPC namespaces | `*_NS` | `unshare` each |
| Cgroup v2 | `CGROUPS` | `/sys/fs/cgroup/cgroup.controllers` |
| Memory limits | `MEMCG` | create child cgroup, set `memory.max` |
| Device control | `CGROUP_DEVICE` | cgroup device controller present |
| Seccomp | `SECCOMP_FILTER` | `Seccomp` field in `/proc/self/status` |
| Overlay | `OVERLAY_FS` | overlay mount test |
| Bridge/veth | `BRIDGE`/`VETH` | create `veth` pair in netns, attach to bridge |
| Binder visibility | `ANDROID_BINDERFS` | bind mount + ioctl |

This is kernel compatibility only. The full LXC security redesign is M4.18.9F
and requires separate authorization.

---

## 8. Test Artifacts and Evidence

| Artifact | Location |
|----------|----------|
| VM directory | `MAI/VMs/m4189e-binder-test/` |
| Boot ISO (phase 1) | `builds/iso/Mark-Linux-M4.18.9E-binder-smoke.iso` |
| Optional LEOS test ISO | `builds/iso/Mark-Linux-M4.18.9E-leos-kernel-test.iso` |
| Serial log | `MAI/VMs/m4189e-binder-test/serial.log` |
| Guest results | copied from initramfs output / serial |
| Result docs | `docs/M4.18/M4.18.9E/*.md` |

Existing ISOs and VMs are read-only inputs or untouched.

---

## 9. Rollback and Recovery

1. Power off the VM with `vmrun stop ... hard` only if a graceful stop fails.
2. Preserve `serial.log` and result files before any deletion.
3. Delete only `MAI/VMs/m4189e-binder-test/` and the new ISO paths if the test
   is abandoned. Never delete existing VMs or ISOs.
4. No host bootloader, `/lib/modules`, or service changes exist to roll back.
5. If the kernel panics, capture the panic text from the serial log; do not
   rebuild blindly. Identify the earliest failing step first.

---

## 10. Preconditions and Blockers

| Precondition | Status |
|--------------|--------|
| 9D validated config | **DONE** |
| Kernel build | **BLOCKED — authorization required** |
| Post-build artifact checks | blocked on build |
| VM creation | **BLOCKED — separate authorization required** |
| Boot ISO build | blocked on kernel build; tooling verified present |
| Binder smoke binary | to be implemented and compiled (static) |
| Runtime results | none yet |

No runtime claim is made in this document.

---

## 11. Verdict

| Question | Verdict |
|----------|---------|
| Is the disposable environment designed? | **YES** |
| Are required host tools present? | **YES — verified** |
| Is a VM created? | **NO** |
| Is the kernel built? | **NO** |
| Has the kernel booted? | **NO** |
| Has BinderFS been mounted? | **NO** |
| Has a Binder transaction run? | **NO** |

**M4.18.9E: BLOCKED at the build and VM authorization gates.**
