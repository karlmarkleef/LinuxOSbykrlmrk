# MAI Storage Protection Policy

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Project:** MAI (Mark Linux / MAI project)  
**Project Root:** `H:\LinuxOSbykrlmrk`

## 1. Purpose

This policy formally defines storage protection rules for the MAI project to prevent accidental or unauthorized modification of physical disks, partitions, and system-critical locations.

## 2. Absolute Disk Protection (Non-Negotiable)

### 2.1 Prohibited Operations

The following operations are **strictly prohibited** under any circumstances:

| # | Prohibited Operation | Applies To |
|---|---------------------|------------|
| R1 | Formatting any physical disk or partition | ALL physical disks |
| R2 | Deleting physical partitions | ALL physical disks |
| R3 | Recreating physical partitions | ALL physical disks |
| R4 | Shrinking physical partitions | ALL physical disks |
| R5 | Extending physical partitions | ALL physical disks |
| R6 | Changing partition tables (MBR/GPT) | ALL physical disks |
| R7 | Reinitializing disks | ALL physical disks |
| R8 | Overwriting existing physical disk data | ALL physical disks |
| R9 | Installing Linux directly onto any physical disk | ALL physical disks |
| R10 | Using VMware physical disk passthrough | ALL physical disks |
| R11 | Modifying Windows bootloader | PHYSICALDRIVE0 |
| R12 | Modifying EFI/system partitions | PHYSICALDRIVE0 |
| R13 | Running destructive disk-management commands | ALL physical disks |
| R14 | Deleting existing VM files, snapshots, or virtual disks | ALL VM files |
| R15 | Running installation scripts that automatically modify physical disks | ALL installation scripts |

This restriction applies to:
- **PHYSICALDRIVE0** — Kingston OM8PCP3512F-AI1, 512 GB (Windows system disk)
- **PHYSICALDRIVE1** — Lexar SSD NM620 256GB, ~82 GB free (proposed Linux target)
- **PHYSICALDRIVE2** — JMicron Generic SCSI Disk, 500 GB, 122 GB free (external)
- All other currently connected or subsequently detected physical disks

### 2.2 C: Drive Protection

**C: drive is protected.** No project files, VM files, ISO files, temporary project data, or configuration changes may be written to C: without explicit user authorization.

If VMware or Windows requires a component on C::
1. Stop before performing the operation.
2. Identify the exact component.
3. Explain why C: is required.
4. Report expected changes and storage requirements.
5. Request explicit user authorization.

Never assume that permission to inspect or develop the project grants permission to modify C:.

### 2.3 H: Drive Policy

**H:\LinuxOSbykrlmrk** is the primary project storage location. H: must not be formatted or have its existing partitions modified. All new VM files must be stored under `H:\LinuxOSbykrlmrk\`.

Current H: drive status:
- Total: 462 GB
- Used: 348 GB
- Available: 115 GB
- Usage: 76%

## 3. VMware Workstation Storage Policy

### 3.1 VM File Locations

All VM files must be stored under `H:\LinuxOSbykrlmrk\`:

| Acceptable Location | Purpose |
|---------------------|---------|
| `H:\LinuxOSbykrlmrk\MAI\VMs\` | Primary VM storage (preferred) |
| `H:\LinuxOSbykrlmrk\tools\` | Existing VM location (acceptable) |
| `H:\LinuxOSbykrlmrk\builds\iso\` | ISO images |

### 3.2 Prohibited VM File Locations

| Location | Reason |
|----------|--------|
| `C:\Users\Admin\Documents\Virtual Machines\` | Default VMware location on C: — not permitted for MAI VMs |
| `C:\Program Files\VMware\` | VMware application directory — not for project files |
| `C:\ProgramData\VMware\` | VMware shared data — not for project files |
| `C:\Users\Admin\AppData\Roaming\VMware\` | VMware user configuration — not for project files |
| `C:\Users\Admin\AppData\Local\VMware\` | VMware user cache/logs — not for project files |

### 3.3 VMware Default Paths

VMware Workstation installs to `C:\Program Files\VMware\VMware Workstation\` by default. This is standard and does not violate the C: protection policy **as long as no project files or VM files are written to C:**.

## 4. Physical Disk Inventory

| Disk | Model | Size | Role | Protection Level |
|------|-------|------|------|------------------|
| PHYSICALDRIVE0 | KINGSTON OM8PCP3512F-AI1 | 512 GB | Windows system | MAXIMUM — contains OS and bootloader |
| PHYSICALDRIVE1 | Lexar SSD NM620 256GB | 256 GB | Proposed Linux target | HIGH — contains user data (~173 GB used) |
| PHYSICALDRIVE2 | JMicron Generic SCSI Disk | 500 GB | External storage | HIGH — external disk |

## 5. Authorization Gates

### 5.1 Operations Requiring Explicit User Authorization

| # | Operation | Description |
|---|-----------|-------------|
| A1 | Creating a new VM | New VMX and VMDK files |
| A2 | Modifying an existing VM | Changing VMX configuration |
| A3 | Moving VM files | Relocating VMX/VMDK files |
| A4 | Creating or modifying virtual disks | New VMDK or resizing existing |
| A5 | Installing Arch Linux | OS installation into VM |
| A6 | Modifying VMware global settings | Changing VMware Workstation preferences |
| A7 | Writing to C: | Any project files on C: drive |

### 5.2 Operations NOT Requiring Authorization

| # | Operation | Description |
|---|-----------|-------------|
| B1 | Read-only inspection | WMI queries, lspci, lsblk |
| B2 | Reading project documentation | Markdown files |
| B3 | Reading VMware configuration | VMX, VMXF files |
| B4 | Inspecting existing VM files | Directory listing, file metadata |
| B5 | Checking virtual disk metadata | VMDK descriptor inspection |
| B6 | Generating written assessment | Documentation on H: |

### 5.3 Physical Disk Formatting

**Physical disk formatting remains prohibited regardless of ordinary deployment authorization.** No user authorization for VM creation or Linux installation extends to formatting physical disks.

## 6. Recovery Procedure

| Scenario | Recovery Action |
|----------|----------------|
| Linux installation fails | Reinstall Linux on VM virtual disk; Windows unaffected |
| Linux bootloader issues | Use VMware firmware boot menu; repair/reinstall Linux bootloader |
| Complete Linux system failure | Reinstall Linux on VM virtual disk; Windows unaffected |
| Need to remove Linux | Delete VM files from H:; Windows unaffected |
| Accidental Windows damage | Not possible from VM installation on separate virtual disk |

## 7. Files Created

- `android/MAI_STORAGE_PROTECTION_POLICY.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to.

## 8. Mirror Verification

This document is mirrored to `/home/workspace/android/` and verified byte-identical with the copy in `H:\LinuxOSbykrlmrk\android\`.
