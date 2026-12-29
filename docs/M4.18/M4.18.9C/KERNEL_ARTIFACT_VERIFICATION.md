# M4.18.9C — Kernel Artifact Verification

**Project:** Mark Linux / LEOS
**Kernel source:** `H:\LinuxOSbykrlmrk\kernel\linux-gregkh`
**Module staging:** `H:\LinuxOSbykrlmrk\kernel\install\lib\modules\6.6.164-dirty`
**Audit date:** 2026-12-07
**Mode:** read-only. No kernel config change, rebuild, module install, or
deployment was performed.
**Verdict:** **PARTIALLY VERIFIED** — the artifact is genuine and Binder/vsock
are built in, but the configuration is not bootable for LEOS, the `.config` is
not authoritative, and the build is not reproducible.

---

## 1. Kernel Identity

| Property | Value | Evidence |
|----------|-------|----------|
| `git describe` | `v6.6.164-dirty` | `git describe --tags --always --dirty` |
| Commit | `5988c32aec6c8c13172e7cbec889a6f68e1baf6c` | `git log -1` |
| Commit date | 2026-12-06 09:03:58 +0900 | `git log -1 --date=iso` |
| Commit subject | `Linux 6.6.164` | `git log -1` |
| Makefile version | `VERSION=6 PATCHLEVEL=6 SUBLEVEL=164` | `head -5 Makefile` |
| Release string | `6.6.164-dirty` | `include/config/kernel.release`, `include/generated/utsrelease.h` |
| Build compiler | `gcc (Debian 14.2.0-19) 14.2.0`, GNU ld 2.44 | `strings vmlinux` |
| Build time | `Mon Dec 7 16:36:36 +07 2026` | `strings vmlinux` |
| Build number | `#2 SMP PREEMPT_DYNAMIC` | `strings vmlinux` |
| Build ID | `044b64ac3ef3208b67c90e145b1ef872cfc17fe7` | `readelf -n vmlinux` |

The kernel is a real build of the `v6.6.164` tag with uncommitted changes. The
`-dirty` suffix is not cosmetic; see §3.

---

## 2. Artifacts and Checksums

| Artifact | Path | Size (bytes) | SHA-256 |
|----------|------|--------------|---------|
| `bzImage` | `arch/x86/boot/bzImage` | 13,157,376 (12.55 MiB) | `54afcb6ab92ef9d2defeb63eda3b522b0a1d778701c2a8b49e48afdcbe453592` |
| `vmlinux` | `vmlinux` | 51,064,792 (48.7 MiB) | `7e02aaf5b77f13036a6608c93fc41220f1b8b9e85c548e7493394c18dc509ebb` |
| `System.map` | `System.map` | 7,414,556 (7.07 MiB) | `539a13e9900551ea9cc278815297162e937905b27b6e0f0854cee40c1893d0ee` |
| `.config` | `.config` | 140,000 | `c8fd8cf47fbed09d19c239d8b66bd54e2ac8ad8cf73b8105d28ceeecf2151e19` |

Timestamps (host local, UTC+07):

| File | mtime |
|------|-------|
| `include/config/auto.conf` | 2026-12-07 16:27:52 |
| `include/generated/autoconf.h` | 2026-12-07 16:27:52 |
| `.config` | 2026-12-07 16:33:50 |
| `vmlinux` | 2026-12-07 16:37:58 |
| `arch/x86/boot/bzImage` | 2026-12-07 16:38:13 |

**Discrepancies with the 9B Binder report:**

- The report says `vmlinux` is ~200M; actual is **48.7 MiB**.
- The report says `System.map` is ~5M; actual is **7.07 MiB**.
- The report gives the module tree size as “-”; the staging tree contains
  **9** `.ko` files, not a full distribution module set.

`bzImage` size (~13M) is correct.

---

## 3. The `-dirty` Tree

`git status --short` in `kernel/linux-gregkh` shows 13 modified files:

```
 M include/uapi/linux/netfilter/xt_CONNMARK.h
 M include/uapi/linux/netfilter/xt_DSCP.h
 M include/uapi/linux/netfilter/xt_MARK.h
 M include/uapi/linux/netfilter/xt_RATEEST.h
 M include/uapi/linux/netfilter/xt_TCPMSS.h
 M include/uapi/linux/netfilter_ipv4/ipt_ECN.h
 M include/uapi/linux/netfilter_ipv4/ipt_TTL.h
 M include/uapi/linux/netfilter_ipv6/ip6t_HL.h
 M net/netfilter/xt_DSCP.c
 M net/netfilter/xt_HL.c
 M net/netfilter/xt_RATEEST.c
 M net/netfilter/xt_TCPMSS.c
 M tools/memory-model/litmus-tests/Z6.0+pooncelock+poonceLock+pombonce.litmus
```

Diffstat: **423 insertions, 796 deletions**. `git diff -w` still reports
**422 insertions, 795 deletions**, so the change is **not whitespace-only**.
The netfilter changes are large rewrites/reverts of xtables code, not the
`scripts/config` edits that a simple Binder build would require.

Consequences:

- The built kernel does not correspond to a committed source state.
- There is no saved patch or commit that reproduces the diff.
- A rebuild from `v6.6.164` will not reproduce the artifact checksums.
- The changes are unrelated to Binder/vsock, but they are substantive kernel
  changes and carry their own regression risk.

**Status:** **VERIFIED as a dirty tree; FAILED as reproducibility.**

---

## 4. Configuration Integrity

### 4.1 The `.config` was edited after config generation

The build-time configuration files were generated at **16:27:52**:

- `include/config/auto.conf`
- `include/generated/autoconf.h`

The live `.config` has mtime **16:33:50**, six minutes later. The kernel was
compiled at **16:36:36** and `bzImage` was written at **16:38:13**. Therefore
the `.config` on disk is **not** the configuration that produced the build.

### 4.2 Dangling ASHMEM / FS_BINDER lines

The live `.config` contains:

```
CONFIG_ASHMEM=y
CONFIG_FS_BINDER=y
```

Neither symbol exists in this kernel tree:

- `grep -R '^config ASHMEM' --include=Kconfig .` → no match.
- `grep -R '^config FS_BINDER' --include=Kconfig .` → no match.
- `drivers/staging/android/` does not exist.
- `include/config/auto.conf` has no `CONFIG_ASHMEM` or `CONFIG_FS_BINDER`.
- `include/generated/autoconf.h` has no `CONFIG_ASHMEM` or `CONFIG_FS_BINDER`.
- `nm vmlinux | grep -i ashmem` → no match.

ASHMEM was removed from the upstream kernel before 6.6; Android 14 uses
`memfd`/`ASharedMemory`, not `/dev/ashmem`. `FS_BINDER` is not a kernel symbol;
binderfs is `CONFIG_ANDROID_BINDERFS`. The `.config` lines are therefore
hand-added dangling entries that had no effect on the build.

**This directly falsifies the 9B claims that `CONFIG_ASHMEM` and
`CONFIG_FS_BINDER` are “built-in.”**

### 4.3 What the build actually contains

Authoritative sources: `include/config/auto.conf`,
`include/generated/autoconf.h`, and `nm vmlinux`.

| Symbol | Build value | Evidence |
|--------|-------------|----------|
| `CONFIG_ANDROID_BINDER_IPC` | `y` | `auto.conf`, `autoconf.h` |
| `CONFIG_ANDROID_BINDERFS` | `y` | `auto.conf`, `autoconf.h` |
| `CONFIG_ANDROID_BINDER_DEVICES` | `binder,hwbinder,vndbinder` | `auto.conf` |
| `CONFIG_VSOCKETS` | `y` | `auto.conf`, `autoconf.h` |
| `CONFIG_VSOCKETS_DIAG` | `y` | `auto.conf` |
| `CONFIG_VSOCKETS_LOOPBACK` | `y` | `auto.conf` |
| `CONFIG_VIRTIO_VSOCKETS` | `y` | `auto.conf` |
| `CONFIG_VIRTIO_VSOCKETS_COMMON` | `y` | `auto.conf` |
| `CONFIG_ASHMEM` | **absent** | no symbol, no build entry |
| `CONFIG_FS_BINDER` | **absent** | no symbol, no build entry |

`nm vmlinux` shows Binder symbols (`binder_add_fixup`,
`binder_alloc_copy_from_buffer`, `binder_alloc_deferred_release`, etc.) and
vsock metadata in `modules.builtin.modinfo`. The Binder/vsock claims are real;
the ASHMEM/FS_BINDER claims are not.

Note: the quoting difference between
`CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"` in `.config` and
`CONFIG_ANDROID_BINDER_DEVICES=binder,hwbinder,vndbinder` in `auto.conf` is
normal Kconfig serialization, not a mismatch.

---

## 5. Boot-Critical Configuration

The LEOS live image and the project’s validation environment impose
requirements beyond Binder. The built kernel was checked against them.

### 5.1 Present

| Requirement | Value |
|-------------|-------|
| `CONFIG_EXT4_FS` | `y` |
| `CONFIG_ISO9660_FS` | `y` |
| `CONFIG_BLK_DEV_LOOP` | `y` |
| `CONFIG_BLK_DEV_INITRD` | `y` |
| `CONFIG_DEVTMPFS` / `DEVTMPFS_MOUNT` | `y` / `y` |
| `CONFIG_EFI` / `EFI_STUB` | `y` / `y` |
| `CONFIG_VIRTIO` / `VIRTIO_PCI` | `y` / `y` |
| `CONFIG_VIRTIO_BLK` / `VIRTIO_NET` | `y` / `y` |
| `CONFIG_DRM` / `DRM_VIRTIO_GPU` | `y` / `y` |
| `CONFIG_SCSI` / `SCSI_VIRTIO` | `y` / `y` |
| `CONFIG_ATA` / `SATA_AHCI` / `ATA_PIIX` | `y` / `y` / `y` |
| `CONFIG_E1000` / `E1000E` | `y` / `y` |
| `CONFIG_INPUT_EVDEV` / `KEYBOARD_ATKBD` / `MOUSE_PS2` | `y` / `y` / `y` |
| `CONFIG_VT` / `VT_CONSOLE` | `y` / `y` |
| `CONFIG_SERIAL_8250` / `SERIAL_8250_CONSOLE` | `y` / `y` |
| `CONFIG_VIRTIO_CONSOLE` | `y` |
| `CONFIG_CGROUPS` / `CGROUP_DEVICE` | `y` / `y` |
| `CONFIG_NAMESPACES` and UTS/IPC/PID/NET namespaces | `y` |
| `CONFIG_SECCOMP` / `SECCOMP_FILTER` | `y` / `y` |
| `CONFIG_MODULES` | `y` |
| `CONFIG_BINFMT_ELF` / `BINFMT_SCRIPT` | `y` / `y` |
| `CONFIG_TMPFS` / `TMPFS_XATTR` | `y` / `y` |
| `CONFIG_PROC_FS` / `SYSFS` | `y` / `y` |
| `CONFIG_SECURITY` / `SECURITY_SELINUX` | `y` / `y` |
| `CONFIG_ANDROID_BINDERFS` | `y` |

### 5.2 Missing — decisive

| Requirement | Value | Why it matters |
|-------------|-------|----------------|
| `CONFIG_SQUASHFS` | **not set** | The existing LEOS ISO contains `AIROOTFS.SFS` (SquashFS, 2,078,416,896 bytes). The kernel cannot mount it. |
| `CONFIG_EROFS_FS` | **not set** | The current `os/arch-base/profiles/{base,desktop}/profiledef.sh` set `airootfs_image_type="erofs"`. A newly built ISO cannot be mounted. |
| `CONFIG_OVERLAY_FS` | **not set** | ArchISO uses an overlay for a writable live root. Without it, the live environment cannot provide a writable root. |
| `CONFIG_USER_NS` | **not set** | Required for unprivileged containers and many sandboxing paths. The current container is privileged, so this is not its immediate boot blocker, but it prevents a secure container model. |
| `CONFIG_DRM_VMWGFX` | **not set** | VMware Workstation Pro is the project’s validation environment; no VMware SVGA display. |
| `CONFIG_VMXNET3` | **not set** | No VMware vmxnet3 NIC. |
| `CONFIG_VMWARE_PVSCSI` | **not set** | No VMware PVSCSI disk controller. |
| `CONFIG_FB` | **not set** | No framebuffer; no fallback console. |
| `CONFIG_FRAMEBUFFER_CONSOLE` | **absent** | No framebuffer console. |
| `CONFIG_FB_VESA` | **absent** | No VESA fallback. |

### 5.3 ISO evidence

The existing ISO
`builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso`
(2,170,415,104 bytes, 2026-12-06) contains:

```
AIROOTFS.SFS      2,078,416,896 bytes
VMLINUZ_.            17,441,280 bytes
SQUASH4.MOD              10,336 bytes
```

The ISO’s kernel is 17,441,280 bytes — the same size as
`/boot/vmlinuz-linux` — not the custom 13,157,376-byte `bzImage`. The current
profile has moved to EROFS, but the custom kernel supports neither SquashFS nor
EROFS.

**Conclusion:** deploying the custom kernel to the LEOS ISO would make the
live root filesystem unmountable. The kernel is **not bootable for LEOS** in
its current configuration, regardless of Binder support.

---

## 6. Module Tree

| Property | Value |
|----------|-------|
| Staging path | `kernel/install/lib/modules/6.6.164-dirty` |
| `.ko` count | **9** |
| Vermagic (samples) | `6.6.164-dirty SMP preempt mod_unload` |
| `modules.builtin` | includes `kernel/drivers/android/binder.ko`, `kernel/net/vmw_vsock/*.ko` |
| `modules.builtin.modinfo` | Binder license `GPL v2`; vsock 1.0.2.0-k metadata |

The module directory matches the kernel release and vermagic. Binder and vsock
are built-in, so their absence from the `.ko` file list is expected. The tree
is correctly staged under `kernel/install/`, **not** installed to
`/lib/modules`.

---

## 7. Deployment Status

| Check | Result |
|-------|--------|
| `/boot/vmlinuz-linux` | 17,441,280 bytes, mtime 2026-11-27 19:08:52 +07 — **not** the custom kernel |
| `/lib/modules` | only `6.18.54.1-microsoft-standard-WSL2` and `6.6.87.2-microsoft-standard-WSL2` |
| `/dev/binder*` on host | absent |
| `/dev/ashmem` on host | absent |
| Custom kernel in existing ISO | no; ISO contains a 17,441,280-byte kernel matching the size of `/boot/vmlinuz-linux` |
| GRUB/EFI/initramfs changes | none observed |
| Binderfs mounted | no |

The custom kernel exists only as a build artifact. It has never been deployed
or booted on the LEOS target or in the VMware validation VM.

---

## 8. Reproducibility and Provenance

| Requirement | Status |
|-------------|--------|
| Clean committed source | **NO** — 13 dirty files |
| Saved patch for dirty changes | **NO** |
| Build log preserved in kernel tree | **NO** — no `*.log` found |
| Build-time `.config` authoritative | **NO** — `.config` edited after `auto.conf` |
| Compiler/toolchain recorded | Partially: embedded in `vmlinux` strings |
| Checksums recorded | **YES** — this audit |
| Rebuild reproduces checksums | **UNVERIFIED / unlikely** |

A reproducible build requires: commit or patch the source, regenerate the
config, build from a clean tree, preserve `.config`, `auto.conf`,
`autoconf.h`, `vmlinux`, `bzImage`, `System.map`, modules, and a build log, and
record checksums.

---

## 9. Verdict

| Aspect | Verdict |
|--------|---------|
| Kernel identity | **VERIFIED** |
| Artifact checksums | **VERIFIED** |
| Binder built-in | **VERIFIED (config/artifact)** |
| vsock built-in | **VERIFIED (config/artifact)** |
| ASHMEM/FS_BINDER built-in | **FAILED** (symbols do not exist) |
| `.config` integrity | **FAILED** (post-build edit, dangling symbols) |
| Module tree match | **VERIFIED** |
| Bootable for existing SquashFS ISO | **FAILED** |
| Bootable for future EROFS profile | **FAILED** |
| VMware validation readiness | **FAILED** (vmwgfx/vmxnet3/pvscsi missing) |
| Deployed | **NOT PERFORMED / UNVERIFIED** |
| Reproducible | **FAILED** |

**Overall: PARTIALLY VERIFIED.** The artifact is genuine and contains working
Binder/vsock code, but it is not a deployable LEOS kernel.

---

## 10. Required Fixes Before Any Boot Claim

1. Reconcile the configuration with `make olddefconfig`; do not hand-add
   nonexistent symbols.
2. Enable at minimum:
   - `CONFIG_SQUASHFS=y`
   - `CONFIG_EROFS_FS=y`
   - `CONFIG_OVERLAY_FS=y`
   - `CONFIG_USER_NS=y`
   - `CONFIG_DRM_VMWGFX=y` (for VMware)
   - `CONFIG_VMXNET3=y` (for VMware)
   - `CONFIG_VMWARE_PVSCSI=y` (for VMware)
   - `CONFIG_DRM_FBDEV_EMULATION=y` and `CONFIG_FRAMEBUFFER_CONSOLE=y` (or use
     a serial console and QEMU virtio graphics)
3. Do **not** enable ASHMEM; use memfd for Android 14.
4. Keep `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`, and the
   `binder,hwbinder,vndbinder` device list.
5. Commit or patch the 13 dirty files; build from a clean, documented state.
6. Preserve the full build log and checksums.
7. Verify the built config with `scripts/extract-ikconfig arch/x86/boot/bzImage`.
8. Boot in a **disposable** VM with a snapshot; verify:
   - rootfs mount (SquashFS or EROFS),
   - overlay writable root,
   - `uname -a` = `6.6.164-dirty` (or a new clean release),
   - `mkdir /dev/binderfs && mount -t binder binder /dev/binderfs`,
   - `ls -l /dev/binderfs`.
9. Only then consider deployment to the LEOS target or VMware VM.

---

*End of kernel artifact verification.*
