# STORAGE IMPLEMENTATION PLAN — Phase 4

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.0 (complete) → 4.10  
**Status**: PLANNED

---

## Overview

This plan implements the Phase 4 storage architecture: ext4 on LVM Thin with
dynamic allocation, Mark Snapshot Manager, controlled rollback, thin pool
monitoring, ZRAM + disk swap, Restic backup, Recovery LV, and Recovery USB.

All storage operations must be implemented with a **plan-then-execute**
separation: dry-run planning mode first, explicit confirmation for destructive
operations, and post-operation verification.

---

## Approved Storage Architecture (Fixed)

| Component | Decision |
|-----------|----------|
| Partition table | GPT |
| EFI | FAT32 |
| `/boot` | Separate ext4 |
| Root filesystem | ext4 on LVM Thin |
| Volume manager | LVM Thin |
| Encryption | None |
| Snapshot manager | Mark Snapshot Manager (primary) |
| Snapper | Optional, PoC only |
| Recovery | Recovery LV + Recovery USB |
| Backup engine | Restic |
| Backup destinations | External Drive + NAS |

**VG**: `mark-vg`
**Thin Pool**: `mark-pool`
**LVs**: `lv-root`, `lv-home`, `lv-swap`, `lv-recovery`, `lv-mai-data`

---

## Milestone Execution Order

| Milestone | Description | State |
|-----------|-------------|-------|
| 4.0 | Storage Architecture Audit | COMPLETE |
| 4.1 | LVM Allocation Engine | PLANNED |
| 4.2 | Storage Backend (LVM operations, dry-run, confirmation) | PLANNED |
| 4.3 | ZRAM + Disk Swap | PLANNED |
| 4.4 | Thin Pool Monitoring | PLANNED |
| 4.5 | Mark Snapshot Manager | PLANNED |
| 4.6 | Rollback Orchestrator | PLANNED |
| 4.7 | Recovery LV | PLANNED |
| 4.8 | Restic Backup | PLANNED |
| 4.9 | Recovery USB | PLANNED |
| 4.10 | End-to-End Storage Validation | PLANNED |

---

## Milestone 4.1 — LVM Allocation Engine

**Goal**: Rust crate that calculates dynamic LVM Thin layouts.

**Files to create**:
- `core/mark-lvm-allocation/Cargo.toml`
- `core/mark-lvm-allocation/src/lib.rs`
- `core/mark-lvm-allocation/src/allocator.rs`
- `core/mark-lvm-allocation/src/layout.rs`
- `core/mark-lvm-allocation/src/tests.rs`

**Responsibilities**:
- Calculate usable extents from disk size
- Account for LVM metadata overhead
- Allocate in priority order: EFI → /boot → Recovery LV → Swap → MAI LV → Thin Pool → Home → VG reserve
- Root thin LV: 120 GiB virtual size
- Recovery LV: 8 GiB (4 GiB minimum on constrained disks)
- MAI LV: 16/32/32-64 GiB based on disk size
- Maintain 15–20% VG reserve
- Never silently consume reserve
- Prevent integer overflow, negative/zero allocations
- Produce preview before execution

**Tests**: small/medium/large disks, MAI on/off, insufficient space, extreme values, overflow, alignment/extent rounding.

---

## Milestone 4.2 — Storage Backend

**Goal**: Controlled LVM/storage operations with dry-run mode.

**Files to create**:
- `core/mark-storage-backend/Cargo.toml`
- `core/mark-storage-backend/src/lib.rs`
- `core/mark-storage-backend/src/operations.rs`
- `core/mark-storage-backend/src/dryrun.rs`
- `core/mark-storage-backend/src/verification.rs`

**Responsibilities**:
- GPT inspection and creation
- EFI (FAT32) creation
- Separate ext4 `/boot`
- LVM PV, VG, thin pool, thin LV, thick LV creation
- ext4 formatting
- Swap initialization
- Mount configuration, fstab generation
- Initramfs LVM integration
- Dry-run planning mode
- Precondition checks, failure handling, logging, post-verification
- Argument-safe process execution
- Confirmation token for destructive operations

**Reuses**: `installer/core/partition.py` sgdisk_commands pattern, `shared/system-backend` safe command execution.

---

## Milestone 4.3 — ZRAM + Disk Swap

**Goal**: Hybrid swap implementation.

**Files to create**:
- `core/mark-swap/Cargo.toml`
- `core/mark-swap/src/lib.rs`
- `core/mark-swap/src/zram.rs`
- `core/mark-swap/src/disk_swap.rs`

**Sizing**:
- ZRAM: `min(50% of RAM, 4 GiB)`
- Disk swap: 2–4 GiB (2–4 GiB RAM), 4 GiB (≥8 GiB RAM), 4–8 GiB (≥64 GiB RAM, no hibernate)
- Hibernate disabled by default

**Tests**: ZRAM start/stop, disk swap activation, priority ordering, memory pressure, boot persistence.

---

## Milestone 4.4 — Thin Pool Monitoring

**Goal**: Monitor Data and Metadata separately with thresholds.

**Files to create**:
- `core/mark-thin-pool-monitor/Cargo.toml`
- `core/mark-thin-pool-monitor/src/lib.rs`
- `core/mark-thin-pool-monitor/src/monitor.rs`
- `core/mark-thin-pool-monitor/src/thresholds.rs`

**Thresholds**:
- <70%: Normal
- 70–79%: Warning
- 80–89%: Stop nonessential snapshots
- 90–94%: Critical warning
- 95%+: Protection Mode

**Requirements**:
- dmeventd integration
- VG free extents check
- Autoextend threshold 70%, increment 20%
- No automatic destructive cleanup

**Tests**: Data and Metadata pressure independently on disposable disks.

---

## Milestone 4.5 — Mark Snapshot Manager

**Goal**: Primary snapshot manager.

**Files to create**:
- `core/mark-snapshot-manager/Cargo.toml`
- `core/mark-snapshot-manager/src/lib.rs`
- `core/mark-snapshot-manager/src/creation.rs`
- `core/mark-snapshot-manager/src/metadata.rs`
- `core/mark-snapshot-manager/src/retention.rs`
- `core/mark-snapshot-manager/src/integrity.rs`
- `core/mark-snapshot-manager/src/health.rs`
- `core/mark-snapshot-manager/src/journal.rs`

**Retention**:
- Pre-update: 5 pairs
- Post-update: 5 pairs
- Hourly: 6
- Daily: 7
- Weekly: 4
- Monthly: 3

**Rules**: Never delete important snapshots, protect last-known-good, verify thin pool before creation, prevent concurrent operations.

---

## Milestone 4.6 — Rollback Orchestrator

**Goal**: Controlled rollback using LVM snapshot merge.

**Files to create**:
- `core/mark-rollback-orchestrator/Cargo.toml`
- `core/mark-rollback-orchestrator/src/lib.rs`
- `core/mark-rollback-orchestrator/src/orchestrator.rs`
- `core/mark-rollback-orchestrator/src/safety.rs`

**Steps**: Inspect state → Inspect LV → Inspect mount → Inspect open-device → Inspect thin pool → Verify snapshot → Verify target → Create checkpoint → Record intent → Merge → Verify fs → Verify boot → Verify generation → Journal → Reboot when safe.

**Abort on any safety precondition failure.**

---

## Milestone 4.7 — Recovery LV

**Goal**: Minimal independent recovery environment.

**Files to create**:
- `core/mark-recovery/Cargo.toml`
- `core/mark-recovery/src/lib.rs`
- `core/mark-recovery/src/recovery_env.rs`

**Contents**: Minimal Linux userspace, systemd, LVM2, ext4 tools, Mark Snapshot Manager recovery interface, Rollback Orchestrator, Boot Repair, Recovery Journal, Diagnostic logging.

**Must not depend on the root filesystem being repaired.**

---

## Milestone 4.8 — Restic Backup

**Goal**: Restic backup integration.

**Files to create**:
- `core/mark-restic-backup/Cargo.toml`
- `core/mark-restic-backup/src/lib.rs`
- `core/mark-restic-backup/src/repository.rs`
- `core/mark-restic-backup/src/schedule.rs`
- `core/mark-restic-backup/src/restore.rs`

**Back up**: /home, /etc, MAI data, package manifests, /boot, EFI recovery artifacts, LVM metadata, recovery metadata.
**Exclude**: /proc, /sys, /dev, /run.
**Retention**: Daily 14, Weekly 8, Monthly 12.

---

## Milestone 4.9 — Recovery USB

**Goal**: Recovery USB/Live ISO build configuration.

**Generate image as file** in project build directory (do not write to physical USB).
**Test** by attaching to disposable VM.

---

## Milestone 4.10 — End-to-End Storage Validation

**Goal**: Full storage workflow validation on disposable virtual disks.

**Tests**: GPT, EFI, /boot, PV, VG, thin pool, root LV, home LV, swap, recovery LV, MAI LV, ext4, mount, fstab, ZRAM, snapshot create/validate/retain, rollback, thin pool pressure, restic backup/restore, recovery LV boot, recovery USB boot.

---

## Dependencies

| Crate | Depends On | Purpose |
|-------|-----------|---------|
| mark-lvm-allocation | mark-system-backend | LVM layout calculation |
| mark-storage-backend | mark-lvm-allocation, mark-system-backend | LVM operations execution |
| mark-swap | mark-system-backend | ZRAM + disk swap |
| mark-thin-pool-monitor | mark-system-backend | Thin pool monitoring |
| mark-snapshot-manager | mark-storage-backend | Snapshot management |
| mark-rollback-orchestrator | mark-snapshot-manager, mark-storage-backend | Rollback |
| mark-recovery | mark-snapshot-manager, mark-rollback-orchestrator | Recovery environment |
| mark-restic-backup | mark-system-backend | Restic backup |

---

## Safety Requirements

- All destructive operations require explicit confirmation token
- Dry-run mode available for all operations
- Argument-safe process execution (no shell interpolation)
- Precondition checks before every operation
- Post-operation verification
- No automatic destructive cleanup
- Protect last-known-good snapshots and backups
- Use disposable virtual disks for all tests (never existing VMDKs)

---

## Integration with Existing Code

- Reuse `installer/core/partition.py` sgdisk_commands pattern for GPT
- Reuse `installer/core/install.py` render_fstab for LVM fstab
- Reuse `installer/core/install.py` CommandRunner pattern for safe command execution
- Reuse `shared/system-backend` for sysfs/procfs reading and atomic writes
- Reuse `core/hardware-detect` for storage device inventory
- Extend package manifests to include `lvm2`, `zram-generator`, `restic`, `rclone`

---

*This plan completes Milestone 4.0 planning. Proceed to Milestone 4.1 implementation.*