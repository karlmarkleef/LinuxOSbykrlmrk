# STORAGE DEPENDENCY MAP — Phase 4

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.0 (complete)  
**Status**: COMPLETE

---

## Crate Dependency Graph

```
mark-system-backend (shared/system-backend)
    ├── Safe command execution
    ├── Sysfs/procfs reading
    ├── Atomic writes
    └── Directory creation

mark-hardware-detect (core/hardware-detect)
    └── Storage device inventory (read-only)

├── mark-lvm-allocation (core/mark-lvm-allocation) [NEW]
│   └── Depends on: mark-system-backend
│   └── Purpose: Dynamic LVM Thin layout calculation

├── mark-storage-backend (core/mark-storage-backend) [NEW]
│   └── Depends on: mark-lvm-allocation, mark-system-backend
│   └── Purpose: Controlled LVM/storage operations with dry-run

├── mark-swap (core/mark-swap) [NEW]
│   └── Depends on: mark-system-backend
│   └── Purpose: ZRAM + disk swap hybrid

├── mark-thin-pool-monitor (core/mark-thin-pool-monitor) [NEW]
│   └── Depends on: mark-system-backend
│   └── Purpose: Thin pool Data/Metadata monitoring

├── mark-snapshot-manager (core/mark-snapshot-manager) [NEW]
│   └── Depends on: mark-storage-backend
│   └── Purpose: Snapshot create/retain/integrity/health/journal

├── mark-rollback-orchestrator (core/mark-rollback-orchestrator) [NEW]
│   └── Depends on: mark-snapshot-manager, mark-storage-backend
│   └── Purpose: Controlled rollback via LVM snapshot merge

├── mark-recovery (core/mark-recovery) [NEW]
│   └── Depends on: mark-snapshot-manager, mark-rollback-orchestrator
│   └── Purpose: Independent recovery environment

└── mark-restic-backup (core/mark-restic-backup) [NEW]
    └── Depends on: mark-system-backend
    └── Purpose: Restic backup integration
```

---

## Reused Components (No New Crate Needed)

| Component | Path | Reused For |
|-----------|------|------------|
| sgdisk_commands | `installer/core/install.py` | GPT partition command generation pattern |
| render_fstab | `installer/core/install.py` | fstab generation with UUID entries |
| CommandRunner | `installer/core/install.py` | Safe subprocess execution with logging pattern |
| validate_target_disk | `installer/core/partition.py` | Device validation pattern |
| calculate_erase_disk_layout | `installer/core/partition.py` | GPT layout calculation pattern (to extend for LVM) |
| mark-system-backend | `shared/system-backend/src/lib.rs` | Low-level system primitives |
| mark-hardware-detect | `core/hardware-detect/src/lib.rs` | Storage device discovery |

---

## Package Dependencies (Arch Linux)

| Package | Purpose | Phase |
|---------|---------|-------|
| lvm2 | LVM PV/VG/thin pool/LV management | 4.1, 4.2 |
| dosfstools | FAT32 EFI creation | 4.2 |
| efibootmgr | EFI boot management | 4.2 |
| gptfdisk | GPT partitioning (sgdisk) | 4.2 |
| grub | Bootloader | 4.2, 4.7 |
| mkinitcpio | Initramfs with LVM hooks | 4.2, 4.7 |
| zram-generator | ZRAM swap configuration | 4.3 |
| restic | Backup engine | 4.8 |
| rclone | Backup to NAS/external | 4.8 |
| e2fsprogs | ext4 tools | 4.2, 4.7 |
| device-mapper | Thin pool, dmeventd | 4.4 |

---

## Data Flow

```
Disk Discovery (mark-hardware-detect)
    ↓
LVM Layout Calculation (mark-lvm-allocation)
    ├── Calculate usable extents
    ├── Priority: EFI → /boot → Recovery → Swap → MAI → Thin Pool → Home → Reserve
    └── Output: LayoutPlan (preview only)

    ↓ [dry-run preview, user confirmation]

LVM Operations Execution (mark-storage-backend)
    ├── GPT partition creation
    ├── PV → VG → Thin Pool → Thin LVs
    ├── ext4 formatting
    ├── Swap initialization
    ├── fstab generation
    └── Initramfs LVM hooks

    ↓

Runtime Storage Services
    ├── ZRAM + disk swap (mark-swap)
    ├── Thin pool monitoring (mark-thin-pool-monitor)
    ├── Snapshot management (mark-snapshot-manager)
    ├── Rollback orchestration (mark-rollback-orchestrator)
    └── Restic backup (mark-restic-backup)

    ↓

Recovery
    ├── Recovery LV (mark-recovery)
    └── Recovery USB (build script)
```

---

## Interface Boundaries

### mark-lvm-allocation → mark-storage-backend
- Input: `LayoutPlan` (serializable struct with VG, pool, LV sizes)
- Output: Execution plan with device paths, sizes, mount points

### mark-storage-backend → mark-snapshot-manager
- Input: LV paths, snapshot names
- Output: Snapshot creation result, snapshot metadata

### mark-snapshot-manager → mark-rollback-orchestrator
- Input: Snapshot identity, target LV
- Output: Rollback result, journal entry

### mark-storage-backend → mark-thin-pool-monitor
- Input: Thin pool path
- Output: Data/Metadata usage percentages

### mark-restic-backup → external
- Input: Source paths, destination, password
- Output: Backup result, repository status

---

## Test Dependencies

| Test Suite | Depends On | Disposable Disk Required |
|------------|-----------|--------------------------|
| mark-lvm-allocation tests | None (pure calculation) | No |
| mark-storage-backend tests | mark-lvm-allocation | Yes (LVM operations) |
| mark-swap tests | None | Yes (zram/swap activation) |
| mark-thin-pool-monitor tests | mark-storage-backend | Yes (thin pool pressure) |
| mark-snapshot-manager tests | mark-storage-backend | Yes (snapshot LVs) |
| mark-rollback-orchestrator tests | mark-snapshot-manager | Yes (rollback LVs) |
| mark-recovery tests | mark-snapshot-manager, mark-rollback-orchestrator | Yes (recovery boot) |
| mark-restic-backup tests | None | Yes (repository on disposable disk) |
| Phase 4.10 e2e tests | All above | Yes (full disk workflow) |

---

*This dependency map completes Milestone 4.0. Proceed to Milestone 4.1.*