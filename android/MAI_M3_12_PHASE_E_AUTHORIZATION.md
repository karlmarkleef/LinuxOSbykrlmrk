# MAI M3.12 Phase M3.11-E — Authorization Gate

**Status:** PENDING USER AUTHORIZATION  
**Date:** 2026-11-20  
**Baseline status (M3.11):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Purpose

This document presents all facts required for the user to make an informed decision about authorizing VM creation and Arch Linux installation inside VMware Workstation. **No VM creation, no VMDK creation, and no Linux installation will be performed without explicit user authorization.**

A general request to "continue the project" does NOT constitute authorization to create VMs or install Linux.

## 2. Target VM — Exact Details

| Field | Value |
|-------|-------|
| VM name | `marklinux-main` |
| Proposed directory | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\` |
| Hypervisor | VMware Workstation |
| Guest OS | Arch Linux 64-bit |
| vCPUs | 4 |
| RAM | 8 GB |
| Firmware | EFI |
| Virtual disk | `marklinux-main.vmdk` (new, growable, 100 GB max) |
| Disk controller | SCSI |
| Network | NAT |
| Graphics | VMware virtual graphics (SVGA) |

## 3. Virtual Disk Details

| Field | Value |
|-------|-------|
| VMDK filename | `marklinux-main.vmdk` |
| Location | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` |
| Capacity | 100 GB maximum |
| Allocation | Growable (thin provisioned) |
| Disk type | New and empty |
| Reuses existing VMDK | No |
| Physical disk passthrough | No |

### 3.1 Data That Would Be Written

If VM creation and Arch Linux installation proceed:

| Item | Description |
|------|-------------|
| New VMDK file(s) | `marklinux-main.vmdk` and segment files under `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\` |
| VMX configuration | `marklinux-install-test.vmx` equivalent under `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\` |
| Arch Linux root filesystem | ~20-40 GB inside the VMDK |
| EFI system partition | ~1 GB inside the VMDK |

**No physical disks are formatted or modified.** All writes occur inside the VMware virtual disk on H:.

## 4. Proposed Partitions (Inside VM Virtual Disk)

| Partition | Size | Type | Mount Point | Filesystem |
|-----------|------|------|-------------|------------|
| Partition 1 | 1 GB | EFI System | /boot/efi | FAT32 |
| Partition 2 | Remaining (~99 GB) | Linux filesystem | / | Btrfs |

## 5. Operations Requiring Authorization

| # | Operation | Description | Destructive? |
|---|-----------|-------------|--------------|
| 1 | Create new VM | Create VMX and VMDK files under `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\` | Yes (creates new files on H:) |
| 2 | Install Arch Linux | Install Arch Linux into VM virtual disk | Yes (writes to VMDK) |
| 3 | Install NVIDIA drivers | Install nvidia-dkms, nvidia-utils kernel modules | No (inside VM) |
| 4 | Install Hyprland | Install Wayland compositor | No (inside VM) |
| 5 | Install Waydroid | Install Android container runtime | No (inside VM) |
| 6 | Deploy MAI agent | Cross-compile and deploy C++ agent | No (inside VM) |

## 6. Operations That Do NOT Require Authorization

| # | Operation | Description |
|---|-----------|-------------|
| B1 | Read-only hardware inspection | WMI queries, lspci, lsblk |
| B2 | Read-only file inspection | cat /proc/config.gz, ls -la |
| B3 | Read-only VMware configuration | VMX, VMXF files |
| B4 | Inspecting existing VM files | Directory listing, file metadata |
| B7 | Cross-compilation of MAI agent | NDK r27c build on Linux host |
| B8 | Documentation writing | Markdown files |
| B9 | Regression testing | cargo test, cargo clippy, cargo fmt |

## 7. Authorization Statement

The user must explicitly authorize **each** destructive operation:

```
[ ] I authorize creating a new VM `marklinux-main` under
    `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\`.
    I understand this will create new VMDK files and consume disk space
    on H: (approximately 20-40 GB expected usage after Arch Linux install).

[ ] I authorize installing Arch Linux inside the `marklinux-main` VM.
    I understand this will write to the VM virtual disk, not to any
    physical disk.

[ ] I understand the Windows system on PHYSICALDRIVE0 will NOT be modified.
    The Windows bootloader, EFI partition, and all Windows data will remain
    intact. Boot selection will be via the VMware firmware boot menu.

[ ] I understand PHYSICALDRIVE1 (Lexar SSD) will NOT be formatted or
    modified under this VMware deployment plan.

[ ] I have backed up any important data on H: before proceeding.
```

## 8. If Authorization Is NOT Granted

| Item | Status |
|------|--------|
| MAI Rust code | Complete (139 tests passing) |
| MAI Android agent source | Complete (cross-compiles for both ABIs) |
| MAI documentation | Complete (M3.7–M3.12 docs) |
| Live Android agent execution | BLOCKED — no Android runtime |
| Live DMA-BUF import | BLOCKED — no compositor + no DMA-BUF fd |
| First real Android frame | BLOCKED — full pipeline unavailable |
| Final status | PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED |

## 9. Files Created

- `android/MAI_M3_12_PHASE_E_AUTHORIZATION.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to. No VMs were created or modified.

## 10. Final Classification

**READY FOR USER AUTHORIZATION**

All pre-installation verification is complete. The target VM configuration has been verified. The installation plan is prepared. The authorization gate presents all facts. No destructive operation will proceed without explicit user authorization.
