# M4.18.9D — Filesystem and VMware Driver Matrix

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9D — Kernel Configuration Repair
**Kernel source:** `kernel/linux-gregkh` (Linux 6.6.164)
**Config under test:** `kernel/build/m4.18.9d/config.validated`
  (SHA-256 `bba5591ccd9d1d652c3cc002c2337b3a16e86495e32fa92629c9b6348ef49e0d`)
**Date:** 2026-12-07
**Verdict:** every boot-critical filesystem and VMware symbol is present in the
validated config; runtime behavior is **UNVERIFIED** until M4.18.9E boots it.

---

## 1. Purpose

This matrix records, for each requirement of the LEOS live image and the
disposable VMware validation VM:

- the **actual** Kconfig symbol in this 6.6 tree,
- its source location,
- its dependencies and whether they are met,
- the as-found value and the validated value,
- what breaks if it is absent.

Symbol names were verified against the tree. No symbol here was inferred from
memory or copied from an Android vendor kernel.

---

## 2. Live-Root Filesystem Matrix

### 2.1 Requirements from the build profiles and ISO

| Source | Requirement |
|--------|-------------|
| `os/arch-base/profiles/base/profiledef.sh:13-14` | `airootfs_image_type="erofs"`, `-zlzma,109 -E ztailpacking` |
| `os/arch-base/profiles/desktop/profiledef.sh:13-14` | same EROFS/microLZMA profile |
| `builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso` | `/marklinux/x86_64/airootfs.sfs`: SquashFS, compression id 4 (XZ), block size 1 MiB |
| ArchISO live boot | writable overlay over the read-only root |

The kernel must therefore mount **both** EROFS/microLZMA (current profile) and
SquashFS/XZ (existing artifact). This dual requirement is why both filesystem
families are in the fragment.

### 2.2 Matrix

| Symbol | Kconfig location | Dependencies | Base | Validated | Failure mode if absent |
|--------|------------------|--------------|------|-----------|------------------------|
| `SQUASHFS` | `fs/squashfs/Kconfig:2` | `BLOCK` (y) | **n** | **y** | Existing ISO root cannot mount; boot stops in initramfs |
| `SQUASHFS_XZ` | `fs/squashfs/Kconfig:195` | `SQUASHFS` | absent | **y** | XZ-compressed `airootfs.sfs` cannot decompress |
| `SQUASHFS_XATTR` | `fs/squashfs/Kconfig:142` | `SQUASHFS` | absent | **y** | File capabilities/security xattrs lost on live root |
| `EROFS_FS` | `fs/erofs/Kconfig:3` | `BLOCK`; selects `FS_IOMAP`, `LIBCRC32C` | **n** | **y** | Current profile ISO cannot mount |
| `EROFS_FS_ZIP` | `fs/erofs/Kconfig:77` | `EROFS_FS` | absent | **y** | Compressed EROFS images unsupported |
| `EROFS_FS_ZIP_LZMA` | `fs/erofs/Kconfig:87` | `EROFS_FS_ZIP`; selects `XZ_DEC_MICROLZMA` | absent | **y** | `-zlzma,109` images cannot decompress |
| `OVERLAY_FS` | `fs/overlayfs/Kconfig:2` | — | **n** | **y** | No writable root over the read-only image |
| `USER_NS` | `init/Kconfig:1233` | `NAMESPACES` (y) | **n** | **y** | No unprivileged containers / userns root |
| `MEMCG` | `init/Kconfig:958` | `CGROUPS` (y) | **n** | **y** | No container memory limits/accounting |
| `BRIDGE` | `net/bridge/Kconfig:6` | `IPV6 \|\| IPV6=n`; selects `LLC`, `STP` | **n** | **y** | `lxcbr0` cannot be created |
| `VETH` | `drivers/net/Kconfig:425` | selects `PAGE_POOL` | **n** | **y** | Container veth pairs cannot be created |

### 2.3 Codec decision

Only the codecs with evidence of use are enabled:

| Codec | Enabled | Evidence |
|-------|---------|----------|
| SquashFS XZ | **yes** | Existing ISO superblock compression id 4 |
| SquashFS zlib | yes (default) | Kconfig default for `SQUASHFS`; harmless fallback |
| SquashFS ZSTD / LZ4 / LZO | no | No artifact or profile uses them |
| EROFS microLZMA | **yes** | `-zlzma,109` in both current profiles |
| EROFS DEFLATE | no | Not used by the profile |

If a future ISO switches codec, the fragment must be extended; the kernel will
otherwise fail to mount that image. This is recorded as a known constraint, not
hidden.

---

## 3. VMware Virtual Hardware Matrix

### 3.1 Graphics

| Symbol | Kconfig location | Dependency chain | Base | Validated |
|--------|------------------|------------------|------|-----------|
| `DRM` | `drivers/gpu/drm/Kconfig` | `PCI`/`AGP` depending on arch | y | y |
| `DRM_VMWGFX` | `drivers/gpu/drm/vmwgfx/Kconfig:2` | `DRM && PCI && MMU && (X86 && HYPERVISOR_GUEST)`; selects `DRM_TTM`, `DRM_TTM_HELPER`, `MAPPING_DIRTY_HELPERS`, `DRM_KMS_HELPER` | **n** | **y** |
| `DRM_FBDEV_EMULATION` | `drivers/gpu/drm/Kconfig:135` | `DRM`; `select FB_CORE if DRM_FBDEV_EMULATION` (Kconfig:13) | **n** | **y** |
| `FRAMEBUFFER_CONSOLE` | `drivers/video/console/Kconfig:73` | `FB_CORE && !UML`; selects `VT_HW_CONSOLE_BINDING`, `CRC32`, `FONT_SUPPORT` | **n** | **y** |
| `FB_CORE` | selected | selected by `DRM_FBDEV_EMULATION` | absent | **y** |

Verified dependency values in the base config: `DRM=y`, `PCI=y`, `MMU=y`,
`X86=y`, `X86_64=y`, `HYPERVISOR_GUEST=y`, `PARAVIRT=y`. All met.

`DRM_FBDEV_EMULATION` matters even though LEOS runs Wayland: it provides the
kernel console and the legacy fbdev compatibility path used during early boot
and recovery, before the compositor starts. `FRAMEBUFFER_CONSOLE` makes that
console usable.

### 3.2 Networking

| Symbol | Kconfig location | Dependencies | Base | Validated |
|--------|------------------|--------------|------|-----------|
| `VMXNET3` | `drivers/net/Kconfig:592` | `PCI && INET && PAGE_SIZE_LESS_THAN_64KB`; selects `PAGE_POOL` | **n** | **y** |

Verified: `PCI=y`, `INET=y`, `PAGE_SIZE_LESS_THAN_64KB=y`. The VM can use the
paravirtual vmxnet3 NIC instead of emulated e1000.

### 3.3 Storage

| Symbol | Kconfig location | Dependencies | Base | Validated |
|--------|------------------|--------------|------|-----------|
| `SCSI` | `drivers/scsi/Kconfig:21` | `BLOCK` | y | y |
| `VMWARE_PVSCSI` | `drivers/scsi/Kconfig:559` | `PCI && SCSI` | **n** | **y** |

`SCSI=y` and `PCI=y` are already present, so PVSCSI is available for the
validation VM's virtual disk.

### 3.4 Input

| Symbol | Kconfig location | Dependencies | Base | Validated |
|--------|------------------|--------------|------|-----------|
| `MOUSE_PS2` | `drivers/input/mouse/Kconfig` | `INPUT && !UML` | y | y |
| `MOUSE_PS2_VMMOUSE` | `drivers/input/mouse/Kconfig:187` | `MOUSE_PS2 && X86 && HYPERVISOR_GUEST` | **n** | **y** |

The in-kernel vmmouse driver gives absolute pointer positioning in VMware
Workstation. The Kconfig help warns that the user-space `xf86-input-vmmouse`
driver must be removed or upgraded; LEOS runs Wayland/libinput, so this is an
X11-only concern and is recorded for completeness.

---

## 4. Android Binder Matrix

| Symbol | Kconfig location | Dependencies | Base | Validated |
|--------|------------------|--------------|------|-----------|
| `ANDROID_BINDER_IPC` | `drivers/android/Kconfig:4` | `MMU` | y | y |
| `ANDROID_BINDERFS` | `drivers/android/Kconfig:16` | `ANDROID_BINDER_IPC` | y | y |
| `ANDROID_BINDER_DEVICES` | `drivers/android/Kconfig:28` | `ANDROID_BINDER_IPC` | `"binder,hwbinder,vndbinder"` | same |
| `ANDROID_BINDER_IPC_SELFTEST` | `drivers/android/Kconfig` | `ANDROID_BINDER_IPC` | n | n (intentional) |

`ASHMEM` and `FS_BINDER` are **not symbols in this tree**. The base `.config`
contained hand-added lines for both; the validated config removes them.

Detailed semantics and the runtime test plan are in
`BINDER_KCONFIG_VERIFICATION.md`.

---

## 5. Boot-Chain Trace

| Stage | Component | Kernel requirement | Validated | Runtime proof |
|-------|-----------|--------------------|-----------|---------------|
| 1 | Firmware → GRUB/Syslinux | `EFI`, `EFI_STUB` / BIOS boot | present | 9E (VM boot) |
| 2 | Bootloader loads kernel + initramfs | `BLK_DEV_INITRD` | present | 9E |
| 3 | initramfs mounts live root | `SQUASHFS`+`XZ` or `EROFS`+`LZMA` | **added** | 9E |
| 4 | Writable root | `OVERLAY_FS` | **added** | 9E |
| 5 | `switch_root` → systemd | `DEVTMPFS`, `DEVTMPFS_MOUNT`, `TMPFS`, `PROC_FS`, `SYSFS` | present | 9E |
| 6 | Graphical console | `DRM_VMWGFX`, `DRM_FBDEV_EMULATION`, `FRAMEBUFFER_CONSOLE` | **added** | 9E |
| 7 | Network | `VMXNET3`, `INET`, `NET_NS` | **added** / present | 9E |
| 8 | Disk | `SCSI`, `VMWARE_PVSCSI` | **added** | 9E |
| 9 | Container runtime | `USER_NS`, `MEMCG`, `BRIDGE`, `VETH`, `CGROUP_*` | **added** / present | 9E–9F |
| 10 | Android IPC | `ANDROID_BINDER_IPC`, `ANDROID_BINDERFS` | present | 9E |

“Validated” means the symbol has the correct value in
`config.validated` after `olddefconfig`. It does **not** mean the stage works.

---

## 6. Non-Goals and Deliberate Omissions

| Omission | Reason |
|----------|--------|
| `SQUASHFS_ZSTD`, `SQUASHFS_LZ4`, `SQUASHFS_LZO` | No artifact uses them |
| `EROFS_FS_ZIP_DEFLATE` | Profile uses LZMA |
| `FB` / `FB_VESA` | vmwgfx + DRM fbdev is the VMware path; VGA text console remains as fallback |
| `DRM_VMWGFX_MKSSTATS` | Instrumentation only, default n |
| `ANDROID_BINDER_IPC_SELFTEST` | Runs on every ioctl; production cost, test-only |
| `ASHMEM`, `FS_BINDER` | Do not exist in Linux 6.6 |

---

## 7. Verification Method

1. Symbol existence and dependency text read from the actual Kconfig files
   listed above.
2. Base values read from `kernel/build/m4.18.9d/config.base`.
3. Validated values read from `kernel/build/m4.18.9d/config.validated` after
   `scripts/kconfig/merge_config.sh -m` + `make olddefconfig`.
4. Boot-critical symbols asserted by
   `scripts/kernel/validate-m4.18.9d-config.sh`; the run ended with
   `VALIDATION PASSED`.
5. Artifact immutability checked by timestamp/size comparison before and after;
   result `OK kernel build artifacts unchanged`.

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Are all symbols real in this tree? | **YES — VERIFIED** |
| Are filesystem requirements covered? | **YES — config; runtime 9E** |
| Are VMware display/NIC/storage/input covered? | **YES — config; runtime 9E** |
| Is Binder covered? | **YES — config; runtime 9E** |
| Is any required dependency unmet? | **NO — `olddefconfig` accepted all values** |
| Has any of this booted? | **NO — M4.18.9E** |

**Overall: configuration coverage COMPLETE; runtime coverage UNVERIFIED.**
