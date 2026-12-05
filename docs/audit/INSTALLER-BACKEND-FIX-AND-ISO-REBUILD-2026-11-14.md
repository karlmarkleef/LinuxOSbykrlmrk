# Mark Linux — Installer Backend Fix & ISO Rebuild Report

Date: 2026-11-14
Build: 0.0.1_dev_1101126_1
Project root: `H:\LinuxOSbykrlmrk`

---

## Root Cause

The Mark Linux Live ISO boots successfully, but the graphical installer fails with:

> "The Mark Linux installation backend did not complete. No disk writes were lost on purpose before confirmation."

**Root cause:** The installer backend `install.py` was never included in the live ISO image. The `mark-install` wrapper at `/usr/local/bin/mark-install` calls `/usr/bin/python /usr/share/marklinux/installer/install.py`, but the airootfs overlay only contained `gui.py` and `plan.py` in `/usr/share/marklinux/installer/`. When `pkexec /usr/local/bin/mark-install` ran, `install.py` did not exist, the Python process failed with a non-zero exit code, and `gui.py` displayed the error dialog.

Additionally, `gui.py` hardcoded `disk_path="/dev/sda"` instead of propagating the disk actually selected by the user in the GUI, which would have caused the installer to target the wrong disk even if the backend existed.

---

## Files Changed

| File | Action | Description |
|------|--------|-------------|
| `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/install.py` | **Added** | Real installation backend: partition, format, copy rootfs, configure system, install GRUB bootloader, verify. Privilege-gated (root required), ERASE confirmation required, mount/disk validation, refuses to overwrite live medium. |
| `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/partition.py` | **Added** | GPT partition planning engine: sector-aligned layout calculation, ESP + BIOS boot + swap + root partitions, disk validation without prefix collisions (e.g. `/dev/sda` vs `/dev/sdaa1`). |
| `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/gui.py` | **Patched** | Changed `disk_path="/dev/sda"` → `disk_path=str(disk["path"])` and `disk_size_bytes=20*1024**3` → `disk_size_bytes=int(disk["size"])` so the user-selected disk from `lsblk` is propagated to the backend config. |
| `installer/core/install.py` | **Already fixed** (earlier phase) | Source-of-truth copy staged into the ISO by the build script. |
| `installer/core/partition.py` | **Already fixed** (earlier phase) | Source-of-truth copy staged into the ISO by the build script. |

The build script `scripts/build/build-base-iso.sh` already stages `installer/core/install.py` and `partition.py` into `$profile/airootfs/usr/share/marklinux/installer/` before `mkarchiso` runs, so those source-of-truth files are what get baked into the ISO.

---

## Build Environment

**BLOCKED — no working Arch Linux build environment available.**

| Component | Status | Detail |
|-----------|--------|--------|
| WSL Arch root (`/var/tmp/marklinux-bootstrap/root.x86_64`) | Broken | `pacman` and all binaries fail with `undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE` — glibc symbol mismatch between the rootfs and the WSL host kernel/libc. |
| `mkarchiso` | Missing | Not present in the WSL root (`/var/tmp/marklinux-bootstrap/root.x86_64/usr/bin/mkarchiso` does not exist). |
| `pacman` | Non-functional | Symbol lookup error on `libc.so.6`. |
| `builds/iso/` | Does not exist | No ISO has ever been successfully built from this environment. |

Per the task directive: *"Do not attempt destructive package-manager repairs on that environment. Find a working Arch Linux build environment. If unavailable, stop and report the missing prerequisite."*

No alternative Arch Linux environment (physical machine, WSL2 with working Arch, or VM with Arch) is currently accessible. **ISO rebuild cannot proceed.**

---

## Build Output

**No build output produced.** The `mkarchiso` step was never reached because the build environment prerequisite is missing.

Expected output (not achieved):

```
builds/iso/marklinux-0.0.1_dev_1101126_1-x86_64.iso
builds/iso/marklinux-0.0.1_dev_1101126_1-x86_64.iso.sha256
```

---

## ISO Contents Verification

**Not performed — ISO was not rebuilt.**

The following files are confirmed present in the airootfs source overlay (which will be baked into the ISO once the build environment is repaired):

| Path | Status |
|------|--------|
| `/usr/share/marklinux/installer/install.py` | Present in airootfs source |
| `/usr/share/marklinux/installer/partition.py` | Present in airootfs source |
| `/usr/share/marklinux/installer/gui.py` | Present in airootfs source (disk path propagation fixed) |
| `/usr/share/marklinux/installer/plan.py` | Present in airootfs source (pre-existing) |
| `/usr/local/bin/mark-install` | Present (bash wrapper calling `install.py`) |

Python import chain verified by inspection: `install.py` imports from `partition` (same directory), `gui.py` imports `install as install_backend` (staged next to it). Both modules use only Python standard library plus system binaries (`sgdisk`, `mkfs.*`, `grub-install`, `chroot`, etc.) that are part of the live ISO package manifest.

---

## Installer Dependency Verification

**Partially verified (source inspection only — not runtime-tested).**

| Dependency | Status |
|------------|--------|
| Python 3 standard library | Available in live ISO |
| `sgdisk`, `wipefs`, `mkfs.fat`, `mkfs.ext4`, `mkfs.btrfs`, `mkswap` | In `REQUIRED_TOOLS` list; checked by `_validate_target()` before any write |
| `grub-install`, `grub-mkconfig`, `mkinitcpio` | In `REQUIRED_TOOLS` list |
| `pkexec` | Used by `gui.py` `launch_backend()` to escalate to root |
| `zenity` | Used by `gui.py` for all dialogs |
| `lsblk` | Used by `eligible_disks()` |
| `blockdev`, `partprobe`, `udevadm`, `findmnt`, `blkid` | In `REQUIRED_TOOLS` list |

Safety checks that remain intact:
- ERASE confirmation token required before `--yes` is honored
- Target disk mount check
- Read-only disk check
- Live medium overwrite refusal (`_live_medium_source()` check)
- Minimum 20 GiB disk size check
- No host physical disk passthrough assumption

---

## VMware Readiness

**Not ready — ISO not rebuilt.**

| Item | Status |
|------|--------|
| New ISO attached to `MarkLinux installer test` | Not done (no new ISO exists) |
| Stale `I:\linux.iso` reference removed | Not done |
| New 100 GB VMDK separate from existing disks | Already done (created in earlier phase) |
| VNC disabled (native console) | Already done |
| Native keyboard input in Live Desktop verified | Not done (VM not started with new ISO) |

---

## Remaining Blockers

1. **Build environment missing** — No working Arch Linux system with `mkarchiso` and `pacman` available. The WSL Arch root is broken with a glibc symbol error and must not be destructively repaired per the task directive.

2. **ISO not rebuilt** — Until #1 is resolved, the fixed `install.py`, `partition.py`, and `gui.py` changes cannot be baked into a new ISO.

3. **Installation not tested** — The VMware end-to-end installation test cannot proceed without a rebuilt ISO.

---

## Status Summary

| Milestone | Status |
|-----------|--------|
| Root cause identified | ✅ Done |
| Installer backend `install.py` added to airootfs | ✅ Done |
| Partition engine `partition.py` added to airootfs | ✅ Done |
| GUI disk path propagation fixed in `gui.py` | ✅ Done |
| Build environment repair | ❌ BLOCKED (no working Arch Linux with `mkarchiso`) |
| ISO rebuild | ❌ Not started (blocked by build environment) |
| ISO contents verification | ❌ Not done (no ISO built) |
| VMware preparation | ❌ Not done (no ISO to attach) |
| Installation test | ❌ Not done |
| First boot verification | ❌ Not done |

**Distinction:** BUILD SUCCESS has NOT been achieved (ISO not rebuilt). INSTALLATION SUCCESS has NOT been achieved (no installation attempted). Neither can be claimed until a working Arch Linux build environment is obtained and `mkarchiso` is run successfully.

**Next step:** Obtain a working Arch Linux build environment (physical machine, WSL2 with a functional Arch root, or an Arch VM) with `archiso`/`mkarchiso` installed, then run `bash scripts/build/build-desktop-iso.sh` from `H:/LinuxOSbykrlmrk`.
