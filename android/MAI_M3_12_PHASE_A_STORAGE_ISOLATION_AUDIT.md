# MAI M3.12 Phase M3.11-A — Storage Isolation Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.12):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase performs read-only inspection of the storage environment for MAI M3.12 VMware Workstation deployment. No physical disks were formatted, repartitioned, or written to. No VMs were created or modified. All observations are read-only.

## 2. Physical Disk Inventory

| Disk | Model | Size | MediaType | InterfaceType | Partitions | Status |
|------|-------|------|-----------|---------------|------------|--------|
| PHYSICALDRIVE0 | KINGSTON OM8PCP3512F-AI1 | 512,105,932,800 bytes (~512 GB) | Fixed hard disk media | SCSI | 7 | OK |
| PHYSICALDRIVE1 | Lexar SSD NM620 256GB | 256,052,966,400 bytes (~256 GB) | Fixed hard disk media | SCSI | 1 | OK |
| PHYSICALDRIVE2 | JMicron Generic SCSI Disk Device | 500,105,249,280 bytes (~500 GB) | External hard disk media | SCSI | 2 | OK |

### 2.1 PHYSICALDRIVE0 — Windows System Disk

Contains Windows 11 IoT Enterprise LTSC Evaluation with 7 partitions including EFI system partition (Bootable). **Must not be touched.**

### 2.2 PHYSICALDRIVE1 — Lexar SSD NM620 256GB

Single NTFS partition (~256 GB, ~82 GB free, ~173 GB used). **Must not be touched.**

### 2.3 PHYSICALDRIVE2 — JMicron Generic SCSI Disk

Two NTFS partitions (~495 GB and ~4 GB). **Must not be touched.**

## 3. VMware Workstation Installation

| Component | Value | Source |
|-----------|-------|--------|
| Installation path | `C:\Program Files\VMware\VMware Workstation\` | File system scan |
| vmware.exe | Present (2,169,776 bytes) | File system scan |
| vmrun.exe | Present (653,232 bytes) | File system scan |
| VMware NAT Service | Running | `Get-Service` |
| VMware Autostart Service | Stopped | `Get-Service` |

### 3.1 VMware Configuration Directories on C:

| Directory | Contents | Policy |
|-----------|----------|--------|
| `C:\ProgramData\VMware\` | logs, VMware KVM, VMware USB Arbitration Service, VMware Workstation, vnckeymap, vmnetdhcp.conf, vmnetnat.conf | Read-only observation |
| `C:\Users\Admin\AppData\Roaming\VMware\` | inventory.vmls (8 registered VMs), preferences.ini, ovftool_SSLDB | Read-only observation |
| `C:\Users\Admin\AppData\Local\VMware\` | workstation.log, workstationUploadedData.log, vmware-custData-*, vmware-download-* | Read-only observation |

**Policy:** These are system-managed locations. No project files or VM files will be written to C:.

## 4. Existing Virtual Machine: marklinux-install-test

| Field | Value |
|-------|-------|
| VMX path | `H:\LinuxOSbykrlmrk\tools\marklinux-install-test.vmx` |
| Display name | "MarkLinux installer test" |
| Guest OS | other6xlinux-64 |
| vCPUs | 8 |
| RAM | 16 GB |
| Firmware | EFI |
| Virtual disk controller | LSI Logic SCSI |
| Virtual disk | marklinux-install-test.vmdk (split, 27 segment files) |
| Network | NAT |
| Clean shutdown | TRUE |
| Registered in VMware inventory | Yes (ItemID 9) |

### 4.1 Existing VM Virtual Disk Files

| File | Size | Last Modified |
|------|------|---------------|
| marklinux-install-test.vmx | 3,569 bytes | 11/19/2026 12:12 PM |
| marklinux-install-test.vmdk | 1,866 bytes | 11/14/2026 3:39 PM |
| marklinux-install-test-s001.vmdk through s026.vmdk | 524,288 bytes each (s026: 131,072 bytes) | 11/14/2026 3:29 PM |
| marklinux-install-test.nvram | 270,840 bytes | 11/19/2026 12:10 PM |
| marklinux-install-test.vmsd | 0 bytes | 11/14/2026 3:30 PM |
| marklinux-install-test.vmxf | 277 bytes | 11/14/2026 3:30 PM |
| marklinux-install-test.vmx.lck | 0 bytes | 11/20/2026 12:45 PM |
| marklinux-install-test-0/1/2.scoreboard | ~7.8 KB each | 11/18-19/2026 |

**Policy: IMMUTABLE** — This VM and all its files must not be modified, moved, or deleted.

## 5. H: Drive Storage

| Metric | Value |
|--------|-------|
| Total size | 462 GB |
| Used | 348 GB |
| Available | 115 GB |
| Usage | 76% |

### 5.1 H:\LinuxOSbykrlmrk\MAI\VMs Directory

| Check | Result |
|-------|--------|
| Directory exists | No |
| Creation required | Yes (for new VM storage) |
| Authorization required | Yes (directory creation on H:) |

## 6. VMware Global Storage Paths on C:

| Path | Contents | Policy |
|------|----------|--------|
| `C:\ProgramData\VMware\` | logs, VMware KVM, VMware USB Arbitration Service, VMware Workstation, vnckeymap, vmnetdhcp.conf, vmnetnat.conf | Read-only observation |
| `C:\Users\Admin\AppData\Roaming\VMware\` | inventory.vmls (8 registered VMs), preferences.ini, ovftool_SSLDB | Read-only observation |
| `C:\Users\Admin\AppData\Local\VMware\` | workstation.log, workstationUploadedData.log, vmware-custData-*, vmware-download-* | Read-only observation |

**Policy:** These are system-managed locations. No project files or VM files will be written to C:.

## 7. Arch Linux ISO

| Path | Size | Last Modified |
|------|------|---------------|
| `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` | 1,317,568,512 bytes (~1.3 GB) | 11/14/2026 5:11 PM |

ISO is available and ready for VM installation.

## 8. Files Created

- `android/MAI_M3_12_PHASE_A_STORAGE_ISOLATION_AUDIT.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to. No VMs were created or modified.

## 9. Next Steps

Proceed to Phase M3.11-B — VM Creation, to create the new `marklinux-main` VM at `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\` with 4 vCPUs, 8 GB RAM, UEFI, SCSI controller, 100 GB growable VMDK, NAT networking, and VMware SVGA graphics.
