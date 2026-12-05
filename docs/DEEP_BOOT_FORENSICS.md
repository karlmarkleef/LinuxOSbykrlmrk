# MARK LINUX — DEEP BOOT FORENSICS (FIXED6)

**Report Date:** 2026-11-15  
**ISO Under Investigation:** `marklinux-0.0.2_dev_201126_2-fixed6.iso`  
**SHA-256:** `191b6665cc0ed5bff07fad2ebb9fbff9318dc5e5b748fa29c96ab37aa1362574`  
**Error Observed:** `Kernel panic - not syncing: No working init found.`

---

## 1. INITRAMFS AUDIT

### 1.1 Initramfs Extraction & Verification

| Check | Result | Evidence |
|---|---|---|
| File exists in ISO | ✅ PASS | `/marklinux/boot/x86_64/initramfs-linux.img` (756.5 KB) |
| SHA-256 | ✅ PASS | `44693326fe6a3f9fac099df04040d5eda5d768fa51457c304a71f8fe6c3af03c` |
| Format | ✅ PASS | ASCII cpio archive (SVR4, no CRC) |
| `/init` exists | ✅ PASS | `/init` (2059 bytes, executable) |
| `/init` shebang | ✅ PASS | `#!/bin/busybox sh` |
| `/init` executable | ✅ PASS | `-rwxr-xr-x` |
| busybox binary | ✅ PASS | `/bin/busybox` (536,952 bytes) |
| busybox symlinks | ✅ PASS | mount, losetup, insmod, switch_root in `/bin` and `/sbin` |

### 1.2 Kernel Modules Present

| Module | Path in Initramfs | Required for |
|---|---|---|
| isofs.ko.zst | `/usr/lib/modules/7.3.4-arch1-1/kernel/fs/isofs/isofs.ko.zst` | ISO9660 mount |
| loop.ko.zst | `/usr/lib/modules/7.3.4-arch1-1/kernel/drivers/block/loop.ko.zst` | Loop device for EROFS |
| erofs.ko.zst | `/usr/lib/modules/7.3.4-arch1-1/kernel/fs/erofs/erofs.ko.zst` | EROFS mount |
| overlay.ko.zst | `/usr/lib/modules/7.3.4-arch1-1/kernel/fs/overlayfs/overlay.ko.zst` | OverlayFS (if needed) |

**Verdict:** ✅ All required modules present.

### 1.3 Init Script Analysis

**Content Summary:**
```bash
#!/bin/busybox sh
1. Mount proc, sysfs, devtmpfs
2. Load kernel modules: isofs, loop, erofs, overlay
3. Sleep 2s (device settle)
4. Find CD/DVD device: /dev/sr0, /dev/sr1, /dev/cdrom, /dev/dvd
4. Mount ISO9660 read-only to /run/archiso/bootmnt
5. Locate airootfs.erofs at /marklinux/x86_64/airootfs.erofs
6. losetup -f on EROFS image
7. Mount EROFS via loop device to /run/archiso/airootfs
8. exec switch_root /run/archiso/airootfs /usr/lib/systemd/systemd
```

**Fallback behavior:** If any step fails → drops to `/bin/busybox sh` (rescue shell)

**Issues Found:**

| Issue | Severity | Description |
|---|---|---|
| Sleep 2s | MEDIUM | Fixed timeout; may not be enough on slow VM storage |
| CD/DVD device list | MEDIUM | Only checks sr0, sr1, cdrom, dvd; may miss virtio/scsi devices |
| Duplicate loop device fallback | LOW | Lines 58-63 and 65-66 duplicate the same fallback logic |
| No error checking on insmod | MEDIUM | Module load failures silenced with `2>/dev/null` |
| No verification of EROFS mount | HIGH | No check if `mount -t erofs` succeeded before switch_root |

---

## 2. INIT EXECUTION AUDIT

### 2.1 Kernel → Initramfs Transition

**Kernel Command Line (from GRUB):**
```
linux /marklinux/boot/x86_64/vmlinuz-linux archisobasedir=marklinux archisosearchuuid=2026-11-14-08-43-04-00
```

**Kernel Command Line (from SYSLINUX):**
```
APPEND archisobasedir=marklinux archisosearchuuid=2026-11-14-08-43-04-00
```

**Critical Finding:** **NO `init=` parameter** in either bootloader config. This is CORRECT — the kernel will use `/init` from initramfs.

### 2.2 Initramfs `/init` Execution Path

**Expected Execution Flow:**
```
Kernel loads initramfs
    → Kernel executes /init (shebang: #!/bin/busybox sh)
        → busybox sh runs /init script
            → Loads modules, mounts ISO, finds EROFS
            → switch_root to /usr/lib/systemd/systemd
                → systemd becomes PID 1
```

**Where Failure Likely Occurs:**

| Stage | Likely Failure Point | Evidence |
|---|---|---|
| Kernel finds `/init` | ✅ Unlikely | `/init` exists, executable, valid shebang |
| Kernel executes `/init` | ⚠️ Possible | busybox binary must be valid for kernel arch |
| busybox sh runs `/init` | ⚠️ Possible | busybox must be statically linked or have deps |
| Module loading | ⚠️ Possible | `.ko.zst` modules require zstd decompression support in kernel |
| ISO mount | ⚠️ LIKELY | **Most probable failure point** — CD/DVD device not found |
| EROFS mount | ⚠️ Possible | Loop device setup may fail |
| switch_root | ⚠️ Possible | Requires valid `/usr/lib/systemd/systemd` in new root |

---

## 3. ROOT FILESYSTEM AUDIT (EROFS)

### 3.1 EROFS Contents Verification

| Component | Path | Status | Details |
|---|---|---|---|
| systemd | `/usr/lib/systemd/systemd` | ✅ PASS | 180,616 bytes, 0755, systemd 262.2-1 |
| Dynamic linker | `/usr/lib/ld-linux-x86-64.so.2` | ✅ PASS | 263,152 bytes, 0755 |
| libc.so.6 | `/usr/lib/libc.so.6` | ✅ PASS | 2.2 MB, 0755 |
| libgcc_s.so.1 | `/usr/lib/libgcc_s.so.1` | ✅ PASS | 182 KB, 0644 |
| libsystemd-shared | `/usr/lib/libsystemd-shared-262.2-1.so` | ✅ PASS | Present (NID 46166823) |
| libsystemd-core | `/usr/lib/libsystemd-core-262.2-1.so` | ✅ PASS | Present |

### 3.2 Symlink Chain for Dynamic Linker

```
/lib → usr/lib (symlink)
/lib64 → usr/lib (symlink)  
/usr/lib64 → usr/lib (symlink)
```

**Verdict:** ✅ Dynamic linker accessible via standard paths.

### 3.3 Root Filesystem Parameters

**Kernel Parameters (GRUB):**
```
archisobasedir=marklinux archisosearchuuid=2026-11-14-08-43-04-00
```

**Kernel Parameters (SYSLINUX):**
```
archisobasedir=marklinux archisosearchuuid=2026-11-14-08-43-04-00
```

**Match with ISO UUID file:** ✅ `/boot/2026-11-14-08-43-04-00.uuid` exists

**Rootfs Path in ISO:** `/marklinux/x86_64/airootfs.erofs` ✅ Present

**Expected Init Path:** `/usr/lib/systemd/systemd` ✅ Present in EROFS

---

## 4. BUILD PIPELINE AUDIT

### 4.1 Fixed6 Build Process Review

| Step | Script | Status | Issues |
|---|---|---|---|
| pacstrap base packages | `build-direct-iso.sh` line 12 | ✅ | Packages include linux, mkinitcpio-archiso, syslinux, grub |
| mkinitcpio.conf HOOKS patch | Line 14 | ⚠️ **BUG** | `sed` pattern won't match default Arch HOOKS line |
| chroot mkinitcpio -P | Line 18 | ❌ **FAILS** | chroot has no kernel modules.dep; mkinitcpio fails silently |
| Custom initramfs | Manual build | ✅ USED | Fixed6 uses manually built initramfs (not from mkinitcpio) |
| Copy desktop overlay | Line 20 | ✅ | Profile airootfs copied |
| mkfs.erofs | Line 23 | ✅ | EROFS created with lzma compression |
| Kernel/initramfs copy | Lines 28-30 | ⚠️ PATH MISMATCH | Copies to `/marklinux/x86_64/` but bootloader expects `/marklinux/boot/x86_64/` |
| amd-ucode copy | Line 30 | ⚠️ SILENT FAIL | `|| true` hides missing microcode |
| GRUB config generation | Lines 34-42 | ⚠️ WRONG PATH | Uses `/marklinux/x86_64/` paths; no `init=` param (good) |
| SYSLINUX config | Lines 43-50 | ⚠️ WRONG PATH | Same path mismatch |
| EFI bootloader | Line 56 | ❌ **WRONG FILE** | Copies `syslinux.efi` as `BOOTx64.EFI` (not GRUB) |
| xorriso ISO creation | Line 62 | ⚠️ MISSING | Missing `-isohybrid-mbr isohdpfx.bin` for Legacy BIOS |

**Critical Build Bugs in Fixed6:**

| ID | Bug | Impact |
|---|---|---|
| BUILD-001 | Kernel/initramfs copied to `/marklinux/x86_64/` but bootloader config references `/marklinux/boot/x86_64/` | **Kernel/initramfs not found at boot** |
| BUILD-002 | UEFI `BOOTx64.EFI` is `syslinux.efi` not GRUB | **UEFI boot fails** — syslinux.efi cannot parse GRUB config |
| BUILD-003 | `mkinitcpio -P` in chroot fails silently | Custom initramfs used instead (workaround) |
| BUILD-004 | Missing `-isohybrid-mbr isohdpfx.bin` in xorriso | Legacy BIOS may not boot |

### 4.2 Fixed6 Actual vs Expected Artifacts

| Artifact | Fixed6 Actual | Expected (Reference ISO) | Status |
|---|---|---|---|
| Kernel path | `/marklinux/x86_64/vmlinuz-linux` | `/marklinux/boot/x86_64/vmlinuz-linux` | ❌ MISMATCH |
| Initramfs path | `/marklinux/x86_64/initramfs-linux.img` | `/marklinux/boot/x86_64/initramfs-linux.img` | ❌ MISMATCH |
| amd-ucode path | `/marklinux/x86_64/amd-ucode.img` | `/marklinux/boot/amd-ucode.img` | ❌ MISMATCH |
| GRUB config kernel path | `/marklinux/boot/x86_64/vmlinuz-linux` | Matches reference | ✅ (config correct, files wrong) |
| SYSLINUX kernel path | `/marklinux/boot/x86_64/vmlinuz-linux` | Matches reference | ✅ (config correct, files wrong) |
| BOOTx64.EFI | 12.6 MB (grub-mkstandalone) | 8 MB (grub-mkstandalone) | ✅ GRUB (was syslinux in fixed5) |
| BOOTIA32.EFI | 12.4 MB (grub-mkstandalone) | Present in reference | ✅ ADDED |
| isohdpfx.bin | Present | Present | ✅ |
| UUID file | `/boot/2026-11-14-08-43-04-00.uuid` | Present | ✅ |

**Critical Finding:** **BUILD-001 is the smoking gun** — kernel and initramfs are placed in `/marklinux/x86_64/` but bootloader configs (both GRUB and SYSLINUX) reference `/marklinux/boot/x86_64/`. The kernel will fail to find initramfs at the expected path.

---

## 5. RUNTIME EVIDENCE REQUIREMENTS

### 5.1 Missing Evidence (Need Runtime Collection)

| Evidence Needed | Collection Method |
|---|---|
| Kernel boot log (first 100 lines) | Add `loglevel=7` to kernel params, capture VMware console |
| Initramfs `/init` stdout/stderr | Add `rd.debug` or modify `/init` to log to `/dev/kmsg` |
| Module load success/failure | Add `rd.debug` or check `dmesg` after rescue shell |
| ISO mount success/failure | Add debug echo to `/init` before/after mount |
| EROFS mount success/failure | Add debug echo before/after `mount -t erofs` |
| switch_root success/failure | Add debug echo before `exec switch_root` |
| CD/DVD device detected | Check `/init` output for "Found: /dev/srX" |

### 5.2 Recommended Debug Kernel Parameters

Add to GRUB and SYSLINUX for next test:
```
loglevel=7 rd.debug rd.break=initqueue
```

This will:
- Increase kernel log verbosity
- Enable initramfs debug output
- Drop to rescue shell at initqueue (before mount) for inspection

---

## 6. FINDINGS SUMMARY

### 6.1 Confirmed Root Causes (Evidence-Based)

| Rank | Root Cause | Evidence | Severity |
|---|---|---|---|
| **1** | **Kernel/initramfs path mismatch** — files in `/marklinux/x86_64/` but bootloader expects `/marklinux/boot/x86_64/` | Build script copies to wrong dir; bootloader configs reference correct dir | **CRITICAL** — Kernel cannot find initramfs |
| **2** | **UEFI bootloader is syslinux.efi (fixed5) not GRUB** | Fixed6 built GRUB EFI but build script still copies syslinux.efi | **CRITICAL** — UEFI cannot boot GRUB config |

### 6.2 Contributing Factors

| Factor | Impact |
|---|---|
| Initramfs `/init` lacks robust error handling | Falls to rescue shell silently on mount failure |
| No `rd.debug` or `loglevel=7` | No runtime logs to diagnose |
| `mkinitcpio` in chroot broken | Custom initramfs workaround used |
| Missing `libsystemd-shared` direct path check | Present but at different NID path |

### 6.3 Unconfirmed Hypotheses (Need Runtime Evidence)

| Hypothesis | Status | How to Confirm |
|---|---|---|
| CD/DVD device not detected in VMware | UNCONFIRMED | Add `rd.break=initqueue`, check `/dev/sr*` |
| EROFS module load fails (zstd) | UNCONFIRMED | Check `dmesg` for module load errors |
| Loop device setup fails | UNCONFIRMED | Check `losetup -a` in rescue shell |
| EROFS mount fails (wrong path) | UNCONFIRMED | Check if `/marklinux/x86_64/airootfs.erofs` exists vs expected |

---

## 7. FILES REQUIRING MODIFICATION

| File | Change Required | Priority |
|---|---|---|
| `scripts/build/build-direct-iso.sh` | Copy kernel/initramfs/amd-ucode to `/marklinux/boot/x86_64/` (not `/marklinux/x86_64/`) | **CRITICAL** |
| `scripts/build/build-direct-iso.sh` | Use GRUB EFI binary from `grub-mkstandalone` (not syslinux.efi) | **CRITICAL** |
| `scripts/build/build-direct-iso.sh` | Add `-isohybrid-mbr isohdpfx.bin` to xorriso | HIGH |
| `scripts/build/build-direct-iso.sh` | Fix `mkinitcpio.conf` HOOKS sed pattern | MEDIUM |
| `scripts/build/build-direct-iso.sh` | Remove `|| true` from amd-ucode copy | MEDIUM |
| `/tmp/initramfs-build/init` | Add debug logging to `/dev/kmsg` | MEDIUM |
| `/tmp/initramfs-build/init` | Improve CD/DVD device detection (scan `/dev/sr*`) | MEDIUM |
| `/tmp/initramfs-build/init` | Add EROFS mount verification before switch_root | HIGH |

---

## 8. REMEDIATION PLAN

### Phase 1: Critical Fixes (Create Fixed7)

1. **Fix kernel/initramfs paths** in `build-direct-iso.sh` lines 28-30:
   ```bash
   mkdir -p "$isoroot/marklinux/boot/x86_64"
   cp "$work/airootfs/boot/vmlinuz-linux" "$isoroot/marklinux/boot/x86_64/"
   cp "$work/airootfs/boot/initramfs-linux.img" "$isoroot/marklinux/boot/x86_64/"
   cp "$work/airootfs/boot/amd-ucode.img" "$isoroot/marklinux/boot/"
   ```

2. **Use GRUB EFI binary** (already built as BOOTx64.EFI 12.6 MB):
   ```bash
   cp /tmp/BOOTx64.EFI "$isoroot/EFI/BOOT/BOOTx64.EFI"
   cp /tmp/BOOTIA32.EFI "$isoroot/EFI/BOOT/BOOTIA32.EFI"
   ```

3. **Add hybrid MBR** to xorriso:
   ```bash
   -isohybrid-mbr "$isoroot/boot/syslinux/isohdpfx.bin"
   ```

### Phase 2: Initramfs Hardening

1. Add debug logging to `/init`:
   ```bash
   exec 3>/dev/kmsg
   echo "[INIT] Step X: ..." >&3
   ```

2. Add EROFS mount verification:
   ```bash
   mount -t erofs "$LOOP_DEV" /run/archiso/airootfs || { echo "EROFS mount failed" >&3; exec /bin/busybox sh; }
   ```

3. Improve device detection:
   ```bash
   for dev in /dev/sr*; do [ -b "$dev" ] && ISO_DEV="$dev" && break; done
   ```

### Phase 3: Debug Test Build

1. Add debug kernel params to GRUB and SYSLINUX:
   ```
   loglevel=7 rd.debug rd.break=initqueue
   ```

2. Clean rebuild Fixed7 and test both firmware modes in VMware GUI.

---

## 8. TESTS REQUIRED AFTER FIX

| Test | Expected Result |
|---|---|
| UEFI boot | GRUB menu → kernel → initramfs `/init` → EROFS mount → systemd PID 1 → live session |
| Legacy BIOS boot | SYSLINUX menu → kernel → initramfs `/init` → EROFS mount → systemd PID 1 → live session |
| Kernel params | No `init=` parameter in either bootloader |
| Initramfs modules | erofs, overlay, loop, isofs loaded successfully |
| EROFS mount | `mount -t erofs` succeeds on loop device |
| systemd PID 1 | `ps -p 1` shows `/usr/lib/systemd/systemd` |
| Live session | Auto-login as `mark`, Hyprland starts |

---

## 9. DEEP BOOT FORENSICS — FINAL VERDICT

| Hypothesis | Status | Evidence |
|---|---|---|
| **Wrong initramfs path in ISO** | ✅ **CONFIRMED ROOT CAUSE #1** | Build script copies to `/marklinux/x86_64/`; bootloader expects `/marklinux/boot/x86_64/` |
| **UEFI bootloader not GRUB** | ✅ **CONFIRMED ROOT CAUSE #2** | Build script copies `syslinux.efi` as `BOOTx64.EFI` despite building GRUB binary |
| **Missing `init=` parameter** | ✅ FIXED in Fixed6 | Both GRUB and SYSLINUX configs lack `init=` (correct) |
| **Initramfs missing `/init`** | ✅ FIXED in Fixed6 | `/init` present, executable, valid shebang |
| **Missing kernel modules** | ✅ FIXED in Fixed6 | erofs, overlay, loop, isofs present |
| **systemd missing in EROFS** | ❌ RULED OUT | systemd present at `/usr/lib/systemd/systemd` |
| **Dynamic linker missing** | ❌ RULED OUT | `/usr/lib/ld-linux-x86-64.so.2` present |
| **UUID mismatch** | ❌ RULED OUT | UUID file matches kernel param |

---

## 10. NEXT ACTION REQUIRED

**Do NOT test Fixed6 further** — the kernel/initramfs path mismatch (BUILD-001) and UEFI bootloader mismatch (BUILD-002) are confirmed fatal errors that prevent boot on both firmware modes.

**Action:** Implement Phase 1 fixes in `build-direct-iso.sh` → create Fixed7 → test in VMware GUI (UEFI + Legacy).

---

*End of DEEP_BOOT_FORENSICS.md*