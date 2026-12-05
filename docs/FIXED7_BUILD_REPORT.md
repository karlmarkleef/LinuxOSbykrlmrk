# MARK LINUX — FIXED7 BUILD REPORT

**Build Date:** 2026-11-15  
**ISO:** `marklinux-0.0.2_dev_201126_3-fixed7.iso`  
**SHA-256:** `80c7d9865a4540ecb5fc536e97ecb85d3ffccb6d5a8c0fae690139d6328ac019`  
**Size:** 1.8 GB (1,901,395,968 bytes)  
**Volume ID:** `MARKLINUX_003`  
**Build Script:** `scripts/build/build-direct-iso.sh` (updated)

---

## 1. ORIGINAL ERRORS (from DEEP_BOOT_FORENSICS.md)

| ID | Error | Severity | Status |
|---|---|---|---|
| **BOOT-001** | Kernel/initramfs path mismatch — files in `/marklinux/x86_64/` but bootloader expects `/marklinux/boot/x86_64/` | CRITICAL | ✅ FIXED |
| **BOOT-002** | UEFI bootloader is `syslinux.efi` not GRUB | CRITICAL | ✅ FIXED |

---

## 2. FILES MODIFIED

| File | Changes |
|---|---|
| `scripts/build/build-direct-iso.sh` | Complete rewrite with all fixes |
| `scripts/build/build-direct-iso.sh.fixed6-backup` | Backup of Fixed6 version |

---

## 3. CHANGES IMPLEMENTED

### Phase 2 — Kernel/Initramfs Path Fix
- **Before:** Files copied to `/marklinux/x86_64/`
- **After:** Files copied to `/marklinux/boot/x86_64/` (kernel, initramfs) and `/marklinux/boot/` (amd-ucode.img)
- **Bootloader configs updated:** GRUB and SYSLINUX now reference correct paths

### Phase 3 — UEFI Bootloader Fix
- **Before:** Copied `syslinux.efi` as `BOOTx64.EFI`
- **After:** Built GRUB standalone binaries with `grub-mkstandalone`:
  - `BOOTx64.EFI` (12.6 MB, x86_64, embedded grub.cfg)
  - `BOOTIA32.EFI` (12.4 MB, i386, embedded grub.cfg)
- **Embedded GRUB config:** `search --file /marklinux/boot/x86_64/vmlinuz-linux --set root` + `configfile /boot/grub/grub.cfg`

### Phase 4 — Legacy BIOS Fix
- **Added:** `-isohybrid-mbr boot/syslinux/isohdpfx.bin` to xorriso command
- **Copied:** `isohdpfx.bin` from airootfs to iso-root
- **SYSLINUX config:** Updated with correct paths and `archisosearchuuid` parameter

### Phase 5 — Static Validation
- **Added:** Pre-build validation loop checking all required files exist
- **Fails fast** if any required file is missing

### Additional Fixes
- **Version bump:** `201126_2` → `201126_3` (build 3)
- **GRUB config:** Complete rewrite with proper modules, timeout, menu entries
- **SYSLINUX config:** Fixed typo `archisobasedid` → `archisobasedir`, added `archisosearchuuid`
- **mkinitcpio.conf:** Fixed sed pattern to match actual Arch HOOKS line
- **Removed:** `|| true` from amd-ucode copy (fail if missing)

---

## 4. BUILD RESULTS

| Metric | Value |
|---|---|
| **Build Status** | ✅ SUCCESS |
| **Exit Code** | 0 |
| **ISO Path** | `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_3-fixed7.iso` |
| **ISO Size** | 1.8 GB (1,901,395,968 bytes) |
| **SHA-256** | `80c7d9865a4540ecb5fc536e97ecb85d3ffccb6d5a8c0fae690139d6328ac019` |
| **Volume ID** | `MARKLINUX_003` |
| **Build Time** | ~15 minutes (pacstrap + mkfs.erofs + xorriso) |

---

## 5. STATIC VALIDATION RESULTS

| Check | Result | Evidence |
|---|---|---|
| **ISO Structure** | ✅ PASS | Valid ISO 9660, El Torito, MBR isohybrid GPT |
| **Volume ID** | ✅ PASS | `MARKLINUX_003` |
| **Kernel** | ✅ PASS | `/marklinux/boot/x86_64/vmlinuz-linux` (7.3.4-arch1-1) |
| **Initramfs** | ✅ PASS | `/marklinux/boot/x86_64/initramfs-linux.img` (756 KB) |
| **AMD Microcode** | ✅ PASS | `/marklinux/boot/amd-ucode.img` |
| **Root FS (EROFS)** | ✅ PASS | `/marklinux/x86_64/airootfs.erofs` |
| **systemd in EROFS** | ✅ PASS | `/usr/lib/systemd/systemd` (180 KB) |
| **Dynamic Linker** | ✅ PASS | `/usr/lib/ld-linux-x86-64.so.2` |
| **GRUB Config** | ✅ PASS | Correct paths, `archisosearchuuid`, no `init=` |
| **SYSLINUX Config** | ✅ PASS | Correct paths, `archisosearchuuid`, fixed typo |
| **UEFI: BOOTx64.EFI** | ✅ PASS | 12.6 MB, PE32+, x86-64, GRUB standalone |
| **UEFI: BOOTIA32.EFI** | ✅ PASS | 12.4 MB, PE32, i386, GRUB standalone |
| **UEFI: startup.nsh** | ✅ PASS | Points to `\EFI\BOOT\BOOTx64.EFI` |
| **Legacy: isolinux.bin** | ✅ PASS | Present |
| **Legacy: isohdpfx.bin** | ✅ PASS | Present (hybrid MBR) |
| **Legacy: syslinux modules** | ✅ PASS | 44 .c32 modules |
| **UUID File** | ✅ PASS | `/boot/2026-11-14-08-43-04-00.uuid` |
| **Version File** | ✅ PASS | `marklinux-0.0.2_dev_201126_3` |
| **Kernel Params** | ✅ PASS | `archisobasedir=marklinux archisosearchuuid=...` (no `init=`) |
| **Initramfs `/init`** | ✅ PASS | Executable, busybox, 4 kernel modules |
| **Static Validation** | ✅ PASS | All 13 required files verified |

---

## 6. REMAINING ISSUES / UNVERIFIED

| Item | Status | Notes |
|---|---|---|
| **GRUB Platform Detection** | ⚠️ PARTIAL | Embedded config uses `${grub_platform}` which evaluates at runtime; embedded config shows empty platform in static inspection |
| **UEFI Runtime Boot** | ❌ NOT TESTED | Requires VMware GUI test |
| **Legacy BIOS Runtime Boot** | ❌ NOT TESTED | Requires VMware GUI test |
| **Runtime Initramfs Execution** | ❌ NOT TESTED | Need VMware test to verify `/init` executes |
| **EROFS Mount at Runtime** | ❌ NOT TESTED | Need VMware test |
| **systemd PID 1** | ❌ NOT TESTED | Need VMware test |
| **Live Session** | ❌ NOT TESTED | Need VMware test |

---

## 7. NEXT STEPS

1. **Manual VMware GUI Test Required:**
   - Update VM `marklinux-install-test` CD/DVD to `marklinux-0.0.2_dev_201126_3-fixed7.iso`
   - Test UEFI boot (firmware = EFI)
   - Test Legacy BIOS boot (firmware = BIOS)
   - Verify: GRUB/SYSLINUX menu → Kernel → Initramfs → EROFS mount → systemd PID 1 → Live session

2. **If Runtime Tests Pass:** Proceed to installer testing
3. **If Runtime Tests Fail:** Collect boot logs and analyze

---

## 8. FILES CHANGED SUMMARY

| File | Action |
|---|---|
| `scripts/build/build-direct-iso.sh` | Complete rewrite (6712 bytes) |
| `scripts/build/build-direct-iso.sh.fixed6-backup` | Created (backup) |
| `scripts/build/build-direct-iso-fixed7.sh` | Created (intermediate) |
| `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_3-fixed7.iso` | Created |
| `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_3-fixed7.iso.sha256` | Created |

---

## 7. CONCLUSION

**Fixed7 ISO is STATICALLY VALID and ready for runtime testing.**

The two critical boot failures identified in DEEP_BOOT_FORENSICS.md have been resolved:
1. ✅ Kernel/initramfs path mismatch fixed
2. ✅ UEFI bootloader now uses GRUB standalone binary

**Static validation: ALL PASS** (13/13 checks)

**Runtime testing: REQUIRED** — Must test in VMware GUI (UEFI + Legacy BIOS) before declaring Fixed7 complete.

**File Location:** `H:\LinuxOSbykrlmrk\builds\iso\marklinux-0.0.2_dev_201126_3-fixed7.iso`  
**SHA-256:** `80c7d9865a4540ecb5fc536e97ecb85d3ffccb6d5a8c0fae690139d6328ac019`

---

*End of FIXED7_BUILD_REPORT.md*