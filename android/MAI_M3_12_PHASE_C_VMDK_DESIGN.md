# MAI M3.12 Phase M3.11-C — VMDK Design

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.11):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the virtual disk for the new `marklinux-main` VMware VM. All design values are proposed only — no VMDK creation, no filesystem formatting, and no modification of existing VMDKs has been performed.

## 2. Proposed Virtual Disk Design

| Field | Value |
|-------|-------|
| VMDK filename | `marklinux-main.vmdk` |
| Location | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk` |
| Capacity | 100 GB maximum |
| Allocation | Growable (thin provisioned) |
| Disk type | New and empty |
| Reuses existing VMDK | No |
| Physical disk passthrough | No |
| VMware disk controller | SCSI (lsilogic) |

## 3. Virtual Disk Layout

The virtual disk will contain two partitions inside the guest:

| Partition | Proposed Size | Filesystem | Mount Point | Purpose |
|-----------|---------------|------------|-------------|---------|
| Partition 1 | 1 GB | FAT32 | /boot/efi | EFI System Partition |
| Partition 2 | Remaining (~99 GB) | Btrfs | / | Root filesystem |

### 3.1 EFI System Partition (Partition 1)

| Field | Value |
|-------|-------|
| Size | 1 GB |
| Type | EFI System (FAT32) |
| Mount point | /boot/efi |
| Purpose | Bootloader storage for Arch Linux |

### 3.2 Root Filesystem (Partition 2)

| Field | Value |
|-------|-------|
| Size | Remaining capacity (~99 GB) |
| Type | Btrfs |
| Mount point | / |
| Purpose | Root filesystem with subvolumes |

## 4. Proposed Btrfs Subvolume Layout

| Subvolume | Mount Point | Purpose |
|-----------|-------------|---------|
| @ | / | Root filesystem |
| @home | /home | User home directories |
| @snapshots | /.snapshots | Btrfs snapshot management |

**Note:** Subvolume layout is a design proposal. Actual subvolume creation occurs during Arch Linux installation, which requires separate authorization.

## 5. Storage Space Assessment

| Metric | Value |
|--------|-------|
| H: drive total | 462 GB |
| H: drive used | 348 GB |
| H: drive available | 115 GB |
| Proposed VMDK maximum | 100 GB (growable) |
| Estimated actual usage after Arch Linux install | 20-40 GB |

**Storage sufficiency: SUFFICIENT** — 115 GB available on H: drive is more than sufficient for a 100 GB growable VMDK. Thin provisioning means actual disk usage will start small and grow as data is written.

## 6. Files Created

- `android/MAI_M3_12_PHASE_C_VMDK_DESIGN.md` — this document

No source code changes. No VMDKs were created or modified. No filesystems were formatted.

## 7. Next Steps

Proceed to Phase M3.11-D — Arch Linux Deployment Design, to define the installation plan for the new VM.
