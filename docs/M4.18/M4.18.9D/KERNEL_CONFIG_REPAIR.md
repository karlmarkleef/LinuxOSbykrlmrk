# M4.18.9D — Kernel Configuration Repair

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9D
**Kernel source:** `kernel/linux-gregkh` (Linux 6.6.164)
**Repair artifact:** `kernel/configs/leos-m4.18.9d.fragment`
**Validated config:** `kernel/build/m4.18.9d/config.validated`
**Validation script:** `scripts/kernel/validate-m4.18.9d-config.sh`
**Date:** 2026-12-07
**Verdict:** configuration repair **COMPLETE and VALIDATED**. Kernel build
**BLOCKED pending separate authorization**.

---

## 1. Repair Approach

The repair is a **Kconfig-native fragment**, not hand-edited `.config` lines:

1. The base is the as-found live `.config`, copied verbatim to
   `kernel/build/m4.18.9d/config.base`
   (SHA-256 `c8fd8cf4…`).
2. The fragment is merged with the kernel's own
   `scripts/kconfig/merge_config.sh -m`.
3. `make olddefconfig` resolves dependencies and drops unknown symbols.
4. The result is validated symbol-by-symbol and written to a versioned
   artifact.

This avoids the M4.18.9B failure mode: hand-added symbols such as
`CONFIG_ASHMEM=y` and `CONFIG_FS_BINDER=y` that do not exist in Linux 6.6 and
never reached the build.

The live `.config` and all existing build artifacts were checksummed and
timestamped before and after validation; they are unchanged.

---

## 2. Repair Fragment

`kernel/configs/leos-m4.18.9d.fragment`:

```kconfig
# Live ISO root filesystems
CONFIG_SQUASHFS=y
CONFIG_SQUASHFS_XZ=y
CONFIG_SQUASHFS_XATTR=y
CONFIG_EROFS_FS=y
CONFIG_EROFS_FS_ZIP=y
CONFIG_EROFS_FS_ZIP_LZMA=y
CONFIG_OVERLAY_FS=y

# Namespaces, containers, LXC networking
CONFIG_USER_NS=y
CONFIG_MEMCG=y
CONFIG_BRIDGE=y
CONFIG_VETH=y

# Android Binder
CONFIG_ANDROID_BINDER_IPC=y
CONFIG_ANDROID_BINDERFS=y
CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"

# VMware virtual hardware
CONFIG_DRM_VMWGFX=y
CONFIG_DRM_FBDEV_EMULATION=y
CONFIG_FRAMEBUFFER_CONSOLE=y
CONFIG_VMXNET3=y
CONFIG_VMWARE_PVSCSI=y
# VMware absolute pointer for the validation VM
CONFIG_MOUSE_PS2_VMMOUSE=y
```

### 2.1 Why these values

| Group | Rationale |
|-------|-----------|
| `SQUASHFS` + `SQUASHFS_XZ` + `SQUASHFS_XATTR` | The existing ISO (`M4.17.1-hotfix2`) contains a SquashFS `airootfs.sfs` whose superblock reports compression id 4 (**XZ**). XATTR preserves file capabilities/security labels used by the live root. |
| `EROFS_FS` + `EROFS_FS_ZIP` + `EROFS_FS_ZIP_LZMA` | Current `os/arch-base/profiles/{base,desktop}/profiledef.sh` build EROFS with `-zlzma,109`, which requires EROFS microLZMA support. |
| `OVERLAY_FS` | ArchISO mounts a writable overlay over the read-only live root. |
| `USER_NS` | Required for unprivileged containers and sandboxing; was absent even though `NAMESPACES`, UTS/IPC/PID/NET namespaces were present. |
| `MEMCG` | Memory controller for container limits; `CGROUPS` and `CGROUP_PIDS` were present but memory accounting/limits were not. |
| `BRIDGE` + `VETH` | LXC `lxcbr0` and container veth pairs. Both were entirely absent. |
| Binder symbols | Binder was already built-in and working; the fragment preserves it and keeps the three-device list. No ASHMEM/FS_BINDER is added. |
| `DRM_VMWGFX` + `DRM_FBDEV_EMULATION` + `FRAMEBUFFER_CONSOLE` | VMware SVGA display, DRM fbdev emulation, and a framebuffer console during validation. `DRM_VMWGFX` selects `DRM_TTM`, `DRM_TTM_HELPER`, and `MAPPING_DIRTY_HELPERS`. |
| `VMXNET3` | VMware paravirtual NIC; dependency `PCI && INET && PAGE_SIZE_LESS_THAN_64KB` is satisfied. |
| `VMWARE_PVSCSI` | VMware paravirtual SCSI controller; dependency `PCI && SCSI` is satisfied. |
| `MOUSE_PS2_VMMOUSE` | VMware absolute pointer (`vmmouse`) for the validation VM. Dependency `MOUSE_PS2 && X86 && HYPERVISOR_GUEST` is satisfied. Without it the VM falls back to a relative PS/2 pointer, which complicates desktop interaction testing. |

### 2.2 Deliberate non-changes

- **No ASHMEM / FS_BINDER.** They do not exist as Kconfig symbols in Linux 6.6.
  Android 14 uses `memfd`/`ASharedMemory`.
- **No SquashFS ZSTD/LZ4/LZO.** The existing ISO is XZ; the current profile is
  EROFS. Enabling unused codecs would add code without evidence of need. If a
  future ISO uses one of them, extend the fragment.
- **No `CONFIG_FB` / `FB_VESA`.** fbcon works on `FB_CORE` selected by
  `DRM_FBDEV_EMULATION`; VMware uses `vmwgfx`, not VESA. `VGA_CONSOLE` remains
  for early text output.
- **No unrelated feature removal.** The only removed `=y` entries are the two
  dangling symbols and one hidden auto-select (`FONT_AUTOSELECT`, replaced by
  `FONT_8x8` as part of fbcon).
- **No changes to the dirty source files.** The 13 netfilter/UAPI/litmus
  modifications are untouched.

---

## 3. Application Procedure

From the repository root (WSL):

```bash
scripts/kernel/validate-m4.18.9d-config.sh
```

The script performs exactly:

```bash
cp kernel/linux-gregkh/.config kernel/build/m4.18.9d/config.base   # first run only
kernel/linux-gregkh/scripts/kconfig/merge_config.sh -m -O kernel/build/m4.18.9d \
    kernel/build/m4.18.9d/config.base \
    kernel/configs/leos-m4.18.9d.fragment
make -C kernel/linux-gregkh KCONFIG_CONFIG=kernel/build/m4.18.9d/.config olddefconfig
cp kernel/build/m4.18.9d/.config kernel/build/m4.18.9d/config.validated
diff -u --label config.base --label config.validated \
    kernel/build/m4.18.9d/config.base \
    kernel/build/m4.18.9d/config.validated
```

`merge_config.sh` emits “redefined by fragment” notices for every option that
was previously disabled. Those notices are expected: they confirm the fragment
actually changed the value.

---

## 4. Validation Results

Command output (2026-12-07, host local):

```
OK   CONFIG_SQUASHFS=y
OK   CONFIG_SQUASHFS_XZ=y
OK   CONFIG_EROFS_FS=y
OK   CONFIG_EROFS_FS_ZIP=y
OK   CONFIG_EROFS_FS_ZIP_LZMA=y
OK   CONFIG_OVERLAY_FS=y
OK   CONFIG_USER_NS=y
OK   CONFIG_MEMCG=y
OK   CONFIG_BRIDGE=y
OK   CONFIG_VETH=y
OK   CONFIG_ANDROID_BINDER_IPC=y
OK   CONFIG_ANDROID_BINDERFS=y
OK   CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"
OK   CONFIG_DRM_VMWGFX=y
OK   CONFIG_DRM_FBDEV_EMULATION=y
OK   CONFIG_FRAMEBUFFER_CONSOLE=y
OK   CONFIG_FB_CORE=y
OK   CONFIG_VMXNET3=y
OK   CONFIG_VMWARE_PVSCSI=y
OK   CONFIG_MOUSE_PS2_VMMOUSE=y
OK   ASHMEM / FS_BINDER absent
OK   kernel build artifacts unchanged
VALIDATION PASSED
```

Validated config SHA-256:

```
bba5591ccd9d1d652c3cc002c2337b3a16e86495e32fa92629c9b6348ef49e0d
```

The config has 4,283 symbols (base: 4,221). `config.diff` is 270 lines.

### 4.1 Dependency validation performed by Kconfig

`make olddefconfig` resolved and enabled the required hidden/selected symbols:

- `CONFIG_MEMCG_KMEM=y`, `CONFIG_CGROUP_WRITEBACK=y`
- `CONFIG_MAPPING_DIRTY_HELPERS=y` (selected by vmwgfx)
- `CONFIG_DRM_TTM_HELPER=y` (selected by vmwgfx)
- `CONFIG_FB_CORE=y` + CFB/SYS helpers (selected by `DRM_FBDEV_EMULATION`)
- `CONFIG_VT_HW_CONSOLE_BINDING=y` (selected by `FRAMEBUFFER_CONSOLE`)
- `CONFIG_STP=y`, `CONFIG_LLC=y`, `CONFIG_BRIDGE_IGMP_SNOOPING=y` (selected by `BRIDGE`)
- `CONFIG_PAGE_POOL=y` (selected by `VETH`/`VMXNET3`)
- `CONFIG_LIBCRC32C=y` (selected by `EROFS_FS`)
- `CONFIG_XZ_DEC_MICROLZMA=y` (selected by `EROFS_FS_ZIP_LZMA`)
- `CONFIG_EROFS_FS_XATTR/POSIX_ACL/SECURITY=y` (defaults)
- `CONFIG_SQUASHFS_ZLIB=y` (codec default)

No unmet dependency, no unknown fragment symbol, and no fragment value was
silently dropped.

---

## 5. Configuration Delta

| Category | Count | Detail |
|----------|-------|--------|
| Direct value changes | **15** | `SQUASHFS`, `EROFS_FS`, `OVERLAY_FS`, `USER_NS`, `MEMCG`, `BRIDGE`, `VETH`, `DRM_VMWGFX`, `DRM_FBDEV_EMULATION`, `VMWARE_PVSCSI`, `VMXNET3`, `MOUSE_PS2_VMMOUSE` plus selected `LIBCRC32C`, `VT_HW_CONSOLE_BINDING`, `XZ_DEC_MICROLZMA` |
| Dependency-visible additions | **66** | Sub-options and hidden selects made visible by the new features (EROFS/SquashFS options, FB helpers, bridge helpers, EROFS codec, vmmouse-related input options, etc.) |
| Removed entries | **4** | `CONFIG_ASHMEM` (dangling), `CONFIG_FS_BINDER` (dangling), `CONFIG_FONT_AUTOSELECT` (hidden, replaced by `FONT_8x8`), `CONFIG_VGA_SWITCHEROO` (hidden because `FRAMEBUFFER_CONSOLE=y && FB=n`) |

No existing `=y` driver or filesystem feature was disabled by this repair.
The full diff is in `KERNEL_CONFIG_DIFF.md` and
`kernel/build/m4.18.9d/config.diff`.

---

## 6. Reproducibility

| Item | Value |
|------|-------|
| Base commit | `5988c32aec6c8c13172e7cbec889a6f68e1baf6c` (`v6.6.164`) |
| Dirty source | 13 files, 423 insertions / 796 deletions (preserved; not used in the recommended clean build) |
| Fragment | `kernel/configs/leos-m4.18.9d.fragment` (20 options) |
| Validated config | `kernel/build/m4.18.9d/config.validated` (`bba5591c…`) |
| Base config | `kernel/build/m4.18.9d/config.base` (`c8fd8cf4…`) |
| Diff | `kernel/build/m4.18.9d/config.diff` (270 lines) |
| Validation script | `scripts/kernel/validate-m4.18.9d-config.sh` |
| Existing artifacts | unchanged (verified before/after) |

The build plan uses a clean `v6.6.164` worktree and this validated config, so
the `-dirty` source is not required to reproduce the repair. See
`BUILD_READINESS.md`.

---

## 7. Risks and Limitations

1. **Kconfig validity is not boot proof.** The config is internally consistent,
   but EROFS/SquashFS/overlay/VMware runtime behavior must be proven in the
   disposable VM (M4.18.9E).
2. **EROFS microLZMA is experimental upstream.** The Kconfig help marks LZMA
   support experimental. It is required by the current profile
   (`-zlzma,109`). The alternative is changing the profile to LZ4, which is a
   separate decision.
3. **SquashFS codec coverage is minimal by design.** Only XZ (and the default
   zlib) are enabled. The existing ISO is XZ; no evidence requires ZSTD/LZ4/LZO.
4. **No framebuffer fallback driver.** If `vmwgfx` fails to bind, the console
   falls back to VGA text (`VGA_CONSOLE=y`), not `FB_VESA`. This is acceptable
   for a VMware target and avoids speculative drivers.
5. **The current live `.config` remains inconsistent.** The repair does not
   overwrite it; the validated config is versioned separately. This is
   deliberate artifact preservation.
6. **The build is not performed.** M4.18.9D stops at a validated patch, as
   required by the milestone's build gate.

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Is the repair a Kconfig-validated patch? | **YES — COMPLETE** |
| Does it remove dangling symbols? | **YES — VERIFIED** |
| Does it add nonexistent symbols? | **NO — VERIFIED** |
| Are all required dependencies met? | **YES — VALIDATED** |
| Were existing artifacts modified? | **NO — VERIFIED** |
| Is the kernel built? | **NO — BLOCKED on authorization** |
| Is the kernel booted? | **NO — not attempted** |

**M4.18.9D: COMPLETE** (validated configuration repair). The next gate is the
separately authorized kernel build and disposable-VM boot in M4.18.9E.

---

*End of kernel configuration repair.*
