# MAI M3.11 Phase 5 — Authorization Gate

**Status:** PENDING USER AUTHORIZATION  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Purpose

This document presents all facts required for the user to make an informed decision about authorizing destructive disk operations for MAI M3.10 native Linux deployment. **No destructive operation will be performed without explicit user authorization.**

A general request to "continue the project" does NOT constitute authorization to erase a disk.

## 2. Target Disk — Exact Details

| Field | Value | Source |
|-------|-------|--------|
| DeviceID | `\\.\PHYSICALDRIVE1` | WMI `Win32_DiskDrive` |
| Model | Lexar SSD NM620 256GB | WMI `Win32_DiskDrive` |
| SerialNumber | `0000_0006_2511_3012_CAF2_5B03_8000_028B.` | WMI `Win32_DiskDrive` |
| Capacity | 256,052,966,400 bytes (~256 GB) | WMI `Win32_DiskDrive` |
| FirmwareRevision | SN15117 | WMI `Win32_DiskDrive` |
| MediaType | Fixed hard disk media | WMI `Win32_DiskDrive` |
| InterfaceType | SCSI | WMI `Win32_DiskDrive` |
| Partitions | 1 | WMI `Win32_DiskDrive` |
| Status | OK | WMI `Win32_DiskDrive` |
| HealthStatus | Healthy | `Get-Volume` |

### 2.1 Existing Partition Layout

| Partition | Index | Size | Type | Bootable | Filesystem | Volume | Free Space |
|-----------|-------|------|------|----------|------------|--------|------------|
| Partition 0 | 0 | 256,042,336,256 bytes (~256 GB) | GPT: Basic Data | False | NTFS | N: ("New Volume") | ~82 GB |

**There is exactly one partition on PHYSICALDRIVE1.** It is an NTFS volume with no EFI System Partition.

## 3. Data That Would Be Erased

If PHYSICALDRIVE1 is reformatted for Linux:

| Item | Description |
|------|-------------|
| NTFS volume N: | ~256 GB NTFS volume, label "New Volume" |
| Used space | ~173 GB (256 GB total − 82 GB free) |
| Free space | ~82 GB |
| All files on N: | **All files, folders, and data on this volume would be permanently deleted** |

**WARNING:** Reformatting PHYSICALDRIVE1 will permanently destroy all data on volume N:. There is no undo. Back up any important data before authorization.

## 4. Proposed Partitions (After Linux Installation)

| Partition | Size | Type | Mount Point | Filesystem |
|-----------|------|------|-------------|------------|
| Partition 1 | 512 MB | EFI System | /boot/efi | FAT32 |
| Partition 2 | Remaining (~255.5 GB) | Linux filesystem | / | ext4 or btrfs |

## 5. EFI and Boot Configuration Changes

| Component | Current State | Proposed Change | Risk to Windows |
|-----------|--------------|-----------------|-----------------|
| PHYSICALDRIVE0 EFI partition | 100 MB, FAT32, Bootable | **NOT MODIFIED** | None |
| PHYSICALDRIVE0 Windows bootloader | Windows Boot Manager | **NOT MODIFIED** | None |
| PHYSICALDRIVE1 | No EFI partition | New 512 MB EFI partition | None (separate disk) |
| Secure Boot | Unknown (access denied) | **NOT MODIFIED** | None |
| BIOS/UEFI settings | Unknown | **NOT MODIFIED** | None |

**Boot selection method:** System firmware boot menu (typically F12, Esc, or F2 during POST) — user selects Windows (PHYSICALDRIVE0) or Linux (PHYSICALDRIVE1) at boot time. No changes to Windows Boot Configuration Data (BCD).

## 6. Recovery Procedure

| Scenario | Recovery Action |
|----------|----------------|
| Linux installation fails mid-way | Reinstall Linux on PHYSICALDRIVE1; Windows on PHYSICALDRIVE0 unaffected |
| Linux bootloader issues | Use firmware boot menu to select Windows; repair/reinstall Linux bootloader |
| Complete Linux system failure | Reinstall Linux on PHYSICALDRIVE1; Windows unaffected |
| Need to remove Linux entirely | Reformat PHYSICALDRIVE1 to NTFS; Windows unaffected |
| Accidental Windows damage | Not possible from Linux installation on separate disk |

## 7. Operations Requiring Authorization

The following operations **require explicit user authorization** before execution:

| # | Operation | Description | Destructive? |
|---|-----------|-------------|--------------|
| 1 | Reformat PHYSICALDRIVE1 | Erase NTFS volume N: (~173 GB used data) | **YES** — data loss |
| 2 | Install Linux OS | Install Arch Linux on PHYSICALDRIVE1 | **YES** (disk formatting) |
| 3 | Install NVIDIA drivers | Install nvidia-dkms, nvidia-utils kernel modules | No |
| 4 | Install Hyprland | Install Wayland compositor | No |
| 5 | Install Waydroid | Install Android container runtime | No |
| 6 | Load kernel modules | Load nvidia-drm, binder_linux, ashmem_linux | No |
| 7 | Deploy MAI agent | Cross-compile and deploy C++ agent | No |

## 8. Operations That Do NOT Require Authorization

| # | Operation | Description |
|---|-----------|-------------|
| 1 | Read-only hardware inspection | WMI queries, lspci, lsblk |
| 2 | Read-only file inspection | cat /proc/config.gz, ls -la |
| 3 | Cross-compilation of MAI agent | NDK r27c build on Linux host |
| 4 | Documentation writing | Markdown files |
| 5 | Regression testing | cargo test, cargo clippy, cargo fmt |

## 9. Authorization Statement

The user must explicitly authorize **each** destructive operation:

```
[ ] I authorize reformatting PHYSICALDRIVE1 (Lexar SSD NM620 256GB,
    SerialNumber: 0000_0006_2511_3012_CAF2_5B03_8000_028B.)
    I understand this will permanently erase ALL data on volume N:
    (~173 GB used, ~82 GB free).

[ ] I authorize installing Arch Linux on PHYSICALDRIVE1.

[ ] I understand the Windows system on PHYSICALDRIVE0 will NOT be modified.
    The Windows bootloader, EFI partition, and all Windows data will remain
    intact. Boot selection will be via the system firmware boot menu.

[ ] I have backed up any important data from PHYSICALDRIVE1 volume N:.
```

## 10. If Authorization Is NOT Granted

If the user does not authorize disk formatting:

| Item | Status |
|------|--------|
| MAI Rust code | Complete (139 tests passing) |
| MAI Android agent source | Complete (cross-compiles for both ABIs) |
| MAI documentation | Complete (M3.7–M3.11 docs) |
| Live Android agent execution | BLOCKED — no Android runtime |
| Live DMA-BUF import | BLOCKED — no compositor + no DMA-BUF fd |
| First real Android frame | BLOCKED — full pipeline unavailable |
| Final status | PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED |

## 11. Files Created

- `android/MAI_M3_11_AUTHORIZATION_GATE.md` — this document (within FINAL_REPORT)

No source code changes in this phase. No disks were formatted, repartitioned, or written to.

## 12. Final Classification

**READY FOR USER AUTHORIZATION**

All verification is complete. The target disk (PHYSICALDRIVE1, Lexar 256 GB SSD) has been fully verified. The installation plan is prepared. All destructive operations are explicitly identified and require user authorization before execution.
