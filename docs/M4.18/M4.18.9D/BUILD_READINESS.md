# M4.18.9D — Build Readiness

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9D — Kernel Configuration Repair
**Status:** repair config **READY**; kernel build **NOT AUTHORIZED / NOT STARTED**
**Date:** 2026-12-07

---

## 1. Purpose

This document is the build gate required by M4.18.9D §1.5. It states exactly
what would be built, from which source, with which configuration, where the
outputs would go, how much space and time it needs, and how to roll back.

Nothing in this document has been executed beyond the read-only checks named.
The kernel has **not** been built, installed, or booted.

---

## 2. Preflight (revalidated 2026-12-07)

| Item | Value | Source |
|------|-------|--------|
| H: free | **85 GiB** (462 GiB total, 82% used) | `df -h /mnt/h` |
| WSL free | **768 GiB** (1007 GiB total, 20% used) | `df -h /` |
| WSL distro | Debian 13 (trixie), kernel 6.18.54.1-microsoft-standard-WSL2 | `/etc/os-release`, `uname -a` |
| Build CPU/RAM | 12 vCPU, 15 GiB RAM | `nproc`, `free -h` |
| Toolchain | gcc 14.2.0, GNU ld 2.44, flex, bison, bc, openssl, pahole present | `command -v`, `gcc --version` |
| Kernel source | `kernel/linux-gregkh`, `v6.6.164-dirty` | `git describe` |
| Clean base commit | `5988c32aec6c8c13172e7cbec889a6f68e1baf6c` (= tag `v6.6.164`) | `git rev-parse` |
| Validated config | `kernel/build/m4.18.9d/config.validated`, SHA-256 `bba5591c…` | validation run |
| Existing artifacts | untouched (checksums/mtimes unchanged) | validation run |

Safety margins: the build must not start if H: free < **40 GiB** or WSL free
< **40 GiB**. Current values are well above both.

---

## 3. Source Definition

### 3.1 Recommended source tree: pristine `v6.6.164`

The working tree `kernel/linux-gregkh` has **13 uncommitted modifications**
(423 insertions / 796 deletions) in netfilter/UAPI/litmus files. They are
unrelated to LEOS boot, Binder, filesystems, or VMware, and they must not be
reverted or committed without authorization.

The build therefore uses a **pristine archive of tag `v6.6.164`** extracted into
WSL, not the dirty working tree:

```bash
mkdir -p /var/lib/leos-kernel/m4.18.9e/src
git -C /mnt/h/LinuxOSbykrlmrk/kernel/linux-gregkh \
    archive v6.6.164 | tar -x -C /var/lib/leos-kernel/m4.18.9e/src
```

- This does not modify the repository (no worktree metadata, no checkout).
- The extracted tree has no `.git`, so `setlocalversion` adds nothing; the
  release is controlled explicitly with `LOCALVERSION` (below).
- Source identity is recorded as the tag and commit hash in
  `kernel/build/m4.18.9e/SOURCE.txt`.

The 13 dirty files are preserved untouched in the original tree. If they are
ever needed, that is a separate, explicit decision.

### 3.2 Configuration

```bash
cp /mnt/h/LinuxOSbykrlmrk/kernel/build/m4.18.9d/config.validated \
   /var/lib/leos-kernel/m4.18.9e/src/.config
make -C /var/lib/leos-kernel/m4.18.9e/src olddefconfig
cmp /var/lib/leos-kernel/m4.18.9e/src/.config \
    /mnt/h/LinuxOSbykrlmrk/kernel/build/m4.18.9d/config.validated
```

`olddefconfig` must be a no-op. If `cmp` reports a difference, the build stops
and the difference is investigated; it is not silently accepted.

### 3.3 Version identity

To avoid colliding with the existing `6.6.164-dirty` module tree:

```bash
make -C /var/lib/leos-kernel/m4.18.9e/src \
     -j12 LOCALVERSION=-leos-m4.18.9e bzImage modules
```

Expected release: **`6.6.164-leos-m4.18.9e`**. No existing artifact uses this
release string.

Module signing is disabled (`CONFIG_MODULE_SIG` not set), debug info is off
(`CONFIG_DEBUG_INFO_NONE=y`), and modules are uncompressed
(`CONFIG_MODULE_COMPRESS_NONE=y`), so the build is comparatively fast and does
not generate keys.

---

## 4. Build Procedure (proposed, not executed)

```bash
set -euo pipefail
ROOT=/var/lib/leos-kernel/m4.18.9e
SRC=$ROOT/src
OUT=/mnt/h/LinuxOSbykrlmrk/kernel/build/m4.18.9e

# 1. Preflight
[ "$(df -BG --output=avail /mnt/h | tail -1 | tr -dc 0-9)" -ge 40 ]
[ "$(df -BG --output=avail / | tail -1 | tr -dc 0-9)" -ge 40 ]

# 2. Source and config
mkdir -p "$SRC" "$OUT"
git -C /mnt/h/LinuxOSbykrlmrk/kernel/linux-gregkh archive v6.6.164 \
    | tar -x -C "$SRC"
cp /mnt/h/LinuxOSbykrlmrk/kernel/build/m4.18.9d/config.validated "$SRC/.config"
make -C "$SRC" olddefconfig
cmp "$SRC/.config" /mnt/h/LinuxOSbykrlmrk/kernel/build/m4.18.9d/config.validated

# 3. Build
make -C "$SRC" -j12 LOCALVERSION=-leos-m4.18.9e bzImage modules \
    2>&1 | tee "$ROOT/build.log"

# 4. Stage modules
make -C "$SRC" INSTALL_MOD_PATH="$ROOT/modules" \
     LOCALVERSION=-leos-m4.18.9e modules_install

# 5. Copy artifacts to the versioned H: output
cp "$SRC/arch/x86/boot/bzImage" "$OUT/"
cp "$SRC/vmlinux" "$OUT/"
cp "$SRC/System.map" "$OUT/"
cp "$SRC/.config" "$OUT/config.build"
cp "$SRC/include/config/kernel.release" "$OUT/kernel.release"
cp -a "$ROOT/modules/lib" "$OUT/modules-lib"
sha256sum "$OUT"/bzImage "$OUT"/vmlinux "$OUT"/System.map \
          "$OUT"/config.build > "$OUT/SHA256SUMS"
```

The only writes outside WSL are into the new `kernel/build/m4.18.9e/` directory.
Every write inside WSL is confined to `/var/lib/leos-kernel/m4.18.9e/`.

---

## 5. Expected Resources

| Resource | Estimate | Basis |
|----------|----------|-------|
| Source extraction | ~1.4 GiB | 6.6 tree without `.git`, compressed archive |
| Object/build tree | 8–15 GiB | distro-style config, no debug info |
| Module staging | 0.3–1.0 GiB | most drivers built-in; uncompressed `.ko` |
| Peak WSL usage | **~20 GiB** (plan for 25 GiB) | source + objects + staging |
| H: output | **~0.5–1.5 GiB** | bzImage, vmlinux, System.map, modules |
| Build time | **15–40 min** on 12 vCPU | no debug info, no signing; hard stop at 90 min |
| Concurrency | `-j12` | matches vCPU count |
| RAM | < 8 GiB peak expected | 15 GiB available |

If the build exceeds the 90-minute hard stop or WSL free drops below 20 GiB,
it is stopped and the log preserved; it is not restarted blindly.

---

## 6. Output Location

Versioned, new directory (does not exist at the time of writing):

```
kernel/build/m4.18.9e/
├── SOURCE.txt          # tag, commit, extraction command
├── config.validated    # copy of the 9D validated config
├── config.build        # actual build .config (must equal config.validated)
├── kernel.release      # 6.6.164-leos-m4.18.9e
├── bzImage
├── vmlinux
├── System.map
├── modules-lib/modules/6.6.164-leos-m4.18.9e/…
├── build.log
└── SHA256SUMS
```

Existing paths are not reused:

- `kernel/install/lib/modules/6.6.164-dirty/` remains untouched.
- `kernel/linux-gregkh/arch/x86/boot/bzImage` remains untouched.
- `builds/iso/*.iso` remains untouched.

---

## 7. Post-Build Verification (before any boot)

1. `cat kernel.release` equals `6.6.164-leos-m4.18.9e`.
2. `cmp config.build config.validated` succeeds.
3. `scripts/extract-vmlinux bzImage | strings | grep 'Linux version'` shows the
   expected release and build timestamp.
4. `nm vmlinux | grep -E 'binderfs_init|vmwgfx_init|squashfs'` shows the
   required subsystems are linked in.
5. `modinfo` on staged modules reports vermagic
   `6.6.164-leos-m4.18.9e SMP preempt mod_unload`.
6. `sha256sum -c SHA256SUMS` passes.
7. The original artifacts still match the 9D baseline checksums.

A build that fails any of these is **not** usable for M4.18.9E.

---

## 8. Rollback Strategy

| Change | Rollback |
|--------|----------|
| WSL build tree | `rm -rf /var/lib/leos-kernel/m4.18.9e` (only after artifacts are copied or the build is abandoned) |
| H: output | `rm -rf kernel/build/m4.18.9e` (new directory only) |
| Existing kernel tree | never modified; nothing to roll back |
| Existing modules | never modified; nothing to roll back |
| Host `/lib/modules`, GRUB, EFI | never touched; nothing to roll back |
| VMware VMs | not created in this phase |

No host package is installed, no service is changed, no bootloader is touched,
and no existing artifact is overwritten. The build is fully additive.

---

## 9. Risks

1. **Source archive vs dirty tree.** The build does not include the 13 local
   modifications. They are unrelated to this milestone. If any of them were
   required for LEOS, the build would differ; nothing in the 9D audit suggests
   they are.
2. **Toolchain differences.** The existing artifact was built with the same
   gcc 14.2.0/ld 2.44 on this host, so behavior should be comparable.
3. **EROFS microLZMA.** Experimental upstream; compile success does not prove
   mount success. M4.18.9E must test it.
4. **Disk on NTFS.** Building on `/mnt/h` would be slow and has had permission
   quirks (`root root 777`). The build is intentionally done on WSL ext4 and
   only the outputs are copied to H:.
5. **Module count.** Most VMware/filesystem drivers are `=y`, so the module
   tree is small; a larger-than-expected `modules_install` is a signal to
   inspect, not to delete.

---

## 10. Exact Authorization Request

Two separate operations are required, and each needs explicit approval:

### A. Kernel build (this phase)

- **Operation:** extract pristine `v6.6.164` into WSL, apply the 9D validated
  config, run `make -j12 bzImage modules`, stage modules, copy versioned
  artifacts to `kernel/build/m4.18.9e/`.
- **Reason:** M4.18.9D is complete only when the validated config is built;
  M4.18.9E cannot start without a bootable image.
- **Risk:** CPU/RAM saturation for 15–40 min; up to ~25 GiB WSL and ~1.5 GiB
  H: space; no host or bootloader changes.
- **Rollback:** delete the two new build directories; nothing else changes.

### B. Disposable VMware VM (next phase, after A succeeds)

- **Operation:** create a new VM under `MAI/VMs` with a new virtual disk,
  attach a versioned test ISO/initramfs built from the new kernel, boot it, and
  run the Binder/filesystem/VMware checks.
- **Reason:** kernel configuration and compilation are not boot proof.
- **Risk:** new VM files consume disk; existing VMs are not touched.
- **Rollback:** power off and delete only the new VM directory; existing VMs
  and ISOs remain untouched.

Neither operation is performed until approved. If only A is approved, the work
stops after post-build verification and reports B as blocked.

---

## 11. Verdict

| Question | Verdict |
|----------|---------|
| Is the source identity exact? | **YES — tag + commit recorded** |
| Is the config reproducible? | **YES — fragment + script + checksum** |
| Are dependencies and toolchain present? | **YES — verified** |
| Is disk sufficient? | **YES — 85 GiB H:, 768 GiB WSL** |
| Is the build authorized? | **NO — awaiting explicit approval** |
| Is the VM authorized? | **NO — separate approval required** |
| Has anything been built? | **NO** |

**M4.18.9D deliverables are complete. The build gate is the only remaining
step in this milestone.**
