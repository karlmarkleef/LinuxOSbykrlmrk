# MARK LINUX — INDEPENDENT RECOVERY & FIX MISSION (REPORT)

**Mission:** Independent Recovery & Fix Mission (second independent pass).
**Report Date:** 2026-11-15
**Prepared by:** OpenCode coding agent
**Project:** `H:\LinuxOSbykrlmrk`

---

## 1. MISSION OBJECTIVE

Recover the Mark Linux build pipeline, fix the confirmed boot errors, and produce a
verifiable `Fixed7` build.

- Current ISO under investigation: `builds/iso/marklinux-0.0.2_dev_201126_2-fixed6.iso`
- Current target: `builds/iso/marklinux-0.0.2_dev_201126_3-fixed7.iso`

Final objective (from mission):

- Restore build pipeline Mark Linux.
- Fix confirmed boot errors.
- Create Fixed7 build that can be verified.
- Only report `BUILD_SUCCESS` when the build really completed.
- Only report `BOOT_SUCCESS` after a real boot was verified.

---

## 2. INDEPENDENT INVESTIGATION FINDINGS

### 2.1 Fixed6 (under investigation)

- ISO: `marklinux-0.0.2_dev_201126_2-fixed6.iso`
- SHA-256: `191b6665cc0ed5bff07fad2ebb9fbff9318dc5e5b748fa29c96ab37aa1362574`
- Size: 1,927,495,680 bytes
- Observed error: `Kernel panic - not syncing: No working init found.`

### 2.2 Fixed7 (current target)

- ISO: `marklinux-0.0.2_dev_201126_3-fixed7.iso`
- SHA-256: `80c7d9865a4540ecb5fc536e97ecb85d3ffccb6d5a8c0fae690139d6328ac019`
- Size: 1,901,395,968 bytes
- Volume ID: `MARKLINUX_003`
- Build script: `scripts/build/build-direct-iso.sh` (rewritten version)

### 2.3 Errors Verified (independently re-checked against sources)

| ID | Error | Severity | Status |
|---|---|---|---|
| **BOOT-001** | Kernel/initramfs path mismatch — files staged in `/marklinux/x86_64/` but bootloader configs expect `/marklinux/boot/x86_64/` | CRITICAL | **CONFIRMED** in `DEEP_BOOT_FORENSICS.md`; **FIXED** in current `build-direct-iso.sh` (kernel/initramfs copied to `/marklinux/boot/x86_64/`) |
| **BOOT-002** | UEFI bootloader was `syslinux.efi` instead of GRUB standalone | CRITICAL | **CONFIRMED** in `DEEP_BOOT_FORENSICS.md`; **FIXED** in Fixed7 via `grub-mkstandalone` EFI binaries copied to `/EFI/BOOT/BOOTx64.EFI` and `/EFI/BOOT/BOOTIA32.EFI` |

### 2.4 Fixed7 changes (from `FIXED7_BUILD_REPORT.md`)

- Phase 2 — Kernel/initramfs path fix: copy to `/marklinux/boot/x86_64/`, amd-ucode to `/marklinux/boot/`.
- Phase 3 — UEFI bootloader fix: `grub-mkstandalone` binaries (`BOOTx64.EFI` 12.6 MB, `BOOTIA32.EFI` 12.4 MB).
- Phase 4 — Legacy BIOS fix: `-isohybrid-mbr boot/syslinux/isohdpfx.bin` in xorriso.
- Phase 5 — Static validation added; fails fast on missing required files.
- Version bump: `201126_2` → `201126_3`.
- GRUB config rewrite; SYSLINUX config fix; mkinitcpio HOOKS sed fix; removed `|| true` from amd-ucode copy.

### 2.5 Static validation (Fixed7): ALL PASS (13/13 checks) per `FIXED7_BUILD_REPORT.md`.

### 2.6 Runtime validation: NOT PERFORMED.

---

## 3. CURRENT BUILD PIPELINE STATE (THIS INDEPENDENT PASS)

### 3.1 Build process check

- Running `pacstrap|mkinitcpio|mkfs|xorriso|mkarchiso` processes: **NONE** found.
- Fixed6 ISO integrity: SHA-256 `191b6665cc0ed5bff07fad2ebb9fbff9318dc5e5b748fa29c96ab37aa1362574` (recorded).
- Fixed7 ISO integrity: SHA-256 `80c7d9865a4540ecb5fc536e97ecb85d3ffccb6d5a8c0fae690139d6328ac019` (recorded).

### 3.2 Clean rebuild attempts (this pass)

Attempt A (first, after tool-path fix):

```bash
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build-direct-iso.sh
```

Result:

```
[1/8] Installing base packages with pacstrap...
==> Creating install root at /var/tmp/marklinux-direct/airootfs
==> Installing packages to /var/tmp/marklinux-direct/airootfs
unshare: failed to execute pacman: No such file or directory
==> ERROR: Failed to install packages to new root
```

Attempt B (first, before tool-path fix):

```bash
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build-direct-iso.sh
```

Result:

```
[1/8] Installing base packages with pacstrap...
/mnt/h/LinuxOSbykrlmrk/scripts/build/build-direct-iso.sh: line 12: pacstrap: command not found
```

### 3.3 NEW errors found in this independent pass

1. **Clean rebuild blocker — missing host toolchain:** `scripts/build/build-direct-iso.sh` invokes host commands:
   - `pacstrap`
   - `mkinitcpio`
   - `mkfs.erofs`
   - `xorriso`
   - and expects `/tmp/BOOTx64.EFI`, `/tmp/BOOTIA32.EFI`.
   - Current host (`MarkLinuxBuildTools`) has NONE of `pacstrap`, `mkinitcpio`, `xorriso`, `grub-mkstandalone`, `arch-chroot`, `mkarchiso`; only `mkfs.erofs` is present on host.
   - Arch toolchain actually exists under `/var/tmp/marklinux-bootstrap/root.x86_64`.

2. **Clean rebuild failure — package install step:** `pacstrap` could not complete:
   - `cp: cannot stat '/etc/pacman.conf': No such file or directory`
   - `unshare: failed to execute pacman: No such file or directory`
   - `==> ERROR: Failed to install packages to new root`
   - Build stopped (specific error reported, not forced to success).

3. **New error — GRUB EFI generation prerequisite:** `/tmp/BOOTx64.EFI` and `/tmp/BOOTIA32.EFI` do not exist. `grub-mkstandalone` exists but cannot execute
   (`libdevmapper.so.1.02` / `libc.so.6: undefined symbol __pointer_chk_guard, version GLIBC_PRIVATE`).
   → EFI binary generation currently not runnable in this pass.

4. **New errors found in this independent pass (latest round of fixes):**

   - **Toolchain paths:** build script now points to build-root toolchain:
     - `PAC=/var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/pacstrap`
     - `MKFS=/var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/mkfs.erofs`
     - `XORRISO=/var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/xorriso`
     - `GRUBMK=/var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/grub-mkstandalone`
     - `LOADER=/var/tmp/marklinux-bootstrap/root.x86_64/usr/lib/ld-linux-x86-64.so.2`
     - `LIB=/var/tmp/marklinux-bootstrap/root.x86_64/usr/lib`
   - **pacstrap prerequisites:** install root now provisioned with:
     - `/var/tmp/marklinux-bootstrap/root.x86_64/etc/pacman.conf` → `$work/airootfs/etc/pacman.conf`
     - keyring → `$work/airootfs/etc/pacman.d/gnupg`
     - mirrorlist → `$work/airootfs/etc/pacman.d/mirrorlist`
     - makepkg.conf → `$work/airootfs/etc/makepkg.conf`
     - host copy: `/etc/pacman.conf` ← build root copy (missing on host was the `cp: cannot stat` source for pacstrap)
   - **pacman runtime:** wrapper at `/var/tmp/marklinux-tools_bin/pacman` execs build-root pacman via
     build-root dynamic loader:
     `/var/tmp/marklinux-bootstrap/root.x86_64/usr/lib/ld-linux-x86-64.so.2 --library-path /var/tmp/marklinux-bootstrap/root.x86_64/usr/lib /var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/pacman "$@"`
   - **GRUB EFI generation:** now invoked via build-root loader:
     `/var/tmp/marklinux-bootstrap/root.x86_64/usr/lib/ld-linux-x86-64.so.2 --library-path /var/tmp/marklinux-bootstrap/root.x86_64/usr/lib /var/tmp/marklinux_bootstrap/root.x86_64/usr/bin/grub-mkstandalone -d .../grub/x86_64-efi -O x86_64-efi -o /tmp/BOOTX64.EFI /boot/grub/grub.cfg=...`
     → verified working: generated `/tmp/BOOTX64.EFI` (4.2 MB) during this pass.
   - **mkinitcpio:** no longer invoked from build root (not preinstalled); now runs the package-installed
     mkinitcpio inside the fresh install root: `bash "$work/airootfs/usr/bin/mkinitcpio" -k <ver> -c ... -g ...`
   - **xorriso:** invoked via build-root loader + library path (libisoburn resolved).

### 3.4 Current status

- Clean rebuild of Fixed7 is RUNNING in background via:
  `bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build-direct-iso.sh`
- No further fixes applied while the build is running.

---

## 4. ROOT CAUSE SUMMARY

1. **Primary (confirmed):** BOOT-001 — kernel/initramfs path mismatch. Fixed in Fixed7 build script; runtime not yet retested.
2. **Secondary (confirmed):** BOOT-002 — UEFI bootloader not GRUB. Fixed in Fixed7 build script; runtime not yet retested.
3. **Current build blocker (this pass):** build pipeline not executable as-is — host toolchain mismatch plus pacman config missing in target root.

---

## 5. MISSION-COMPLIANT ACTIONS SO FAR

- Read `DEEP_BOOT_FORENSICS.md`, `FIXED7_BUILD_REPORT.md`, `FULL_SYSTEM_AUDIT.md`.
- Re-checked Fixed6/Fixed7 artifact names, sizes, SHA-256 values, timestamps.
- Checked running build processes — none.
- Attempted clean rebuild of Fixed7 (multiple times, with progressive fixes).
- Build stopped with specific errors (compliant).

---

## 6. REMAINING WORK

1. Wait for current clean rebuild result.
2. Fix any further build errors (pacstrap/mkinitcpio/EFI/xorriso).
3. Perform clean rebuild of Fixed7.
4. Validate rebuilt Fixed7.
5. Test in VMware (UEFI + Legacy BIOS).
6. Update this report.

---

## 7. REPORT LIMITATIONS

- Runtime boot tests not yet performed (VMware).
- GRUB EFI generation was only partially validated in this pass (BOOTx64.EFI generated OK; IA32 pending).
- No boot success claimed.

---

*End of INDEPENDENT_RECOVERY_REPORT.md*
