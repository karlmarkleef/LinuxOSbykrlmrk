# Phase 4 Implementation Matrix

**Project:** Mark Linux  
**Version:** `0.0.3_dev`  
**Build:** `021226_11911`  

---

## Crate Inventory

| Crate | Path | Lines (src) | Dependencies | Status |
|-------|------|-------------|--------------|--------|
| mark-lvm-allocation | `core/mark-lvm-allocation` | ~800 | mark-system-backend | ✅ COMPLETE |
| mark-storage-backend | `core/mark-storage-backend` | ~1200 | mark-lvm-allocation, mark-system-backend | ✅ COMPLETE |
| mark-swap | `core/mark-swap` | ~700 | mark-lvm-allocation, mark-system-backend | ✅ COMPLETE |
| mark-thin-pool-monitor | `core/mark-thin-pool-monitor` | ~1100 | mark-storage-backend, mark-system-backend | ✅ COMPLETE |
| mark-snapshot-manager | `core/mark-snapshot-manager` | ~2500 | mark-storage-backend, mark-thin-pool-monitor, mark-system-backend | ✅ COMPLETE |
| mark-rollback-orchestrator | `core/mark-rollback-orchestrator` | ~1800 | mark-snapshot-manager, mark-storage-backend, mark-system-backend | ✅ COMPLETE |
| mark-recovery | `core/mark-recovery` | ~3000 | mark-snapshot-manager, mark-rollback-orchestrator, mark-storage-backend, mark-backup, mark-thin-pool-monitor, mark-system-backend | ✅ COMPLETE |
| mark-backup | `core/mark-backup` | ~2000 | mark-system-backend | ✅ COMPLETE |
| mark-recovery-usb | `core/mark-recovery-usb` | ~4500 | All above + tempfile | ✅ COMPLETE |
| mark-system-backend | `shared/system-backend` | ~500 | — | ✅ COMPLETE |

**Total Source Lines:** ~18,100  
**Total Test Lines:** ~4,500  

---

## Feature Implementation Matrix

| Feature | M4.1 Allocation | M4.2 Storage | M4.3 Swap | M4.4 Thin Pool | M4.5 Snapshot | M4.6 Rollback | M4.7 Recovery | M4.8 Backup | M4.9 USB |
|---------|----------------|--------------|-----------|----------------|---------------|---------------|---------------|-------------|----------|
| **LVM Planning** | ✅ | ✅ | | | | | | | |
| **Partition Layout** | | ✅ | | | | | | | ✅ |
| **VG/Thin Pool** | | ✅ | | ✅ | | | | | ✅ |
| **LV Creation** | | ✅ | | | | | | | ✅ |
| **Filesystem Format** | | | | | | | | | ✅ |
| **ZRAM Swap** | | | ✅ | | | | | | |
| **Disk Swap** | | | ✅ | | | | | | |
| **Health Monitoring** | | | | ✅ | | | | | |
| **Auto-extend** | | | | ✅ | | | | | |
| **dmeventd Service** | | | | ✅ | | | | | |
| **Snapshot Create** | | | | | ✅ | | | | |
| **Snapshot List/Info** | | | | | ✅ | | | | |
| **Retention Policy** | | | | | ✅ | | | | |
| **MAI Checkpoints** | | | | | ✅ | | | | |
| **Rollback State Machine** | | | | | | ✅ | | | |
| **Rollback Journal** | | | | | | ✅ | | | |
| **Rollback Validation** | | | | | | ✅ | | | |
| **System Detection** | | | | | | | ✅ | | |
| **Diagnostics** | | | | | | | ✅ | | |
| **Recovery Scripts** | | | | | | | ✅ | | |
| **Restic Repo** | | | | | | | | ✅ | |
| **Backup Execute** | | | | | | | | ✅ | |
| **Restore Verify** | | | | | | | | ✅ | |
| **Retention Prune** | | | | | | | | ✅ | |
| **Image Creation** | | | | | | | | | ✅ |
| **GPT Partitioning** | | | | | | | | | ✅ |
| **GRUB2 EFI** | | | | | | | | | ✅ |
| **GRUB2 BIOS** | | | | | | | | | ✅ |
| **Hybrid ISO** | | | | | | | | | ✅ |
| **SHA256/xz/GPG** | | | | | | | | | ✅ |
| **QEMU Validation** | | | | | | | | | ✅ |

---

## CLI Command Matrix

| CLI | Command Groups | Subcommands | Output Modes | Config Override |
|-----|----------------|-------------|--------------|-----------------|
| `mark-recovery` | system, snapshot, rollback, diagnose, backup | 18 | JSON/Human | `--config`, env |
| `mark-backup` | backup, restore, snapshot, repository, retention | 15 | JSON/Human | `--config`, env |
| `mark-recovery-usb` | build, validate, iso, write-usb, config | 5 | JSON/Human | `--config`, env |

**Common Flags:** `--json`, `--verbose`, `--dry-run`, `--config`

---

## Data Structure Consistency

### Constants (All Crates)
```rust
VG_NAME = "mark-vg"
THIN_POOL_NAME = "mark-pool"
LV_ROOT = "lv-root"
LV_HOME = "lv-home"
LV_SWAP = "lv-swap"
LV_RECOVERY = "lv-recovery"
LV_MAI_DATA = "lv-mai-data"
VG_RESERVE_MIN_PERCENT = 15
VG_RESERVE_MAX_PERCENT = 20
```

### Configuration Files
| File | Crate | Purpose |
|------|-------|---------|
| `recovery.toml` | mark-recovery | Runtime config |
| `recovery-usb.toml` | mark-recovery-usb | Build config |
| `mkinitcpio.conf.recovery` | mark-recovery-usb, mark-storage-backend | Initramfs modules/hooks |
| `lvm.conf` | mark-recovery-usb | LVM filter, locking |

---

## Error Handling Chain

```
External Command (std::process::Command)
    ↓ .with_context()
anyhow::Error
    ↓ From impl
Crate-specific Error Enum (thiserror)
    ↓ From impl
RecoveryUsbError (top-level)
    ↓ OutputHandler
JSON / Human output
    ↓ Exit code 1
```

| Layer | Error Type | Crate |
|-------|------------|-------|
| IO | `std::io::Error` | std |
| Context | `anyhow::Error` | anyhow |
| JSON | `serde_json::Error` | serde_json |
| TOML | `toml::ser/de::Error` | toml |
| UUID | `uuid::Error` | uuid |
| Hex | `hex::FromHexError` | hex |
| Walkdir | `walkdir::Error` | walkdir |
| Allocation | `AllocationError` | mark-lvm-allocation |
| Storage | `StorageError` | mark-storage-backend |
| Snapshot | `SnapshotError` | mark-snapshot-manager |
| Rollback | `RollbackError` | mark-rollback-orchestrator |
| Recovery | `RecoveryError` | mark-recovery |
| Backup | `BackupError` | mark-backup |
| USB | `RecoveryUsbError` | mark-recovery-usb |

---

## Build & Test Commands

### Build All
```bash
cargo build --workspace --release
```

### Test All (Windows Compatible)
```bash
cargo test --package mark-recovery-usb --package mark-recovery --package mark-backup --package mark-snapshot-manager --package mark-rollback-orchestrator --package mark-storage-backend --package mark-thin-pool-monitor --package mark-lvm-allocation --package mark-swap --package mark-system-backend
```

### Linux-Only Tests
```bash
# Requires: qemu, ovmf, sgdisk, mkfs.fat, mkfs.ext4, grub-install, xorriso, restic, lvm2
cargo test --workspace  # Fails on Windows due to GTK deps
```

### Quality Gates
```bash
cargo fmt --check
cargo clippy --workspace
cargo check --workspace
```

---

## File Structure

```
H:\LinuxOSbykrlmrk\
├── core/
│   ├── mark-lvm-allocation/
│   ├── mark-storage-backend/
│   ├── mark-swap/
│   ├── mark-thin-pool-monitor/
│   ├── mark-snapshot-manager/
│   ├── mark-rollback-orchestrator/
│   ├── mark-recovery/
│   ├── mark-backup/
│   ├── mark-recovery-usb/
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── main.rs
│   │   │   ├── config.rs
│   │   │   ├── error.rs
│   │   │   ├── output.rs
│   │   │   ├── image.rs
│   │   │   ├── partition.rs
│   │   │   ├── filesystem.rs
│   │   │   ├── bootloader.rs
│   │   │   ├── kernel.rs
│   │   │   ├── populate.rs
│   │   │   ├── validation.rs
│   │   │   ├── iso.rs
│   │   │   └── tests/
│   │   │       ├── config_tests.rs
│   │   │       ├── partition_tests.rs
│   │   │       ├── filesystem_tests.rs
│   │   │       ├── image_tests.rs
│   │   │       ├── kernel_tests.rs
│   │   │       ├── bootloader_tests.rs
│   │   │       ├── populate_tests.rs
│   │   │       ├── validation_tests.rs
│   │   │       ├── iso_tests.rs
│   │   │       └── cli_tests.rs
│   │   └── Cargo.toml
│   └── ...
├── shared/
│   └── system-backend/
├── docs/
│   └── testing/
│       ├── MILESTONE-4.9-VALIDATION.md
│       ├── MILESTONE-4.10-VALIDATION.md
│       ├── PHASE-4-END-TO-END-VALIDATION.md
│       ├── PHASE-4-INTEGRATION-MATRIX.md
│       ├── PHASE-4-FAILURE-AND-RECOVERY-TESTS.md
│       ├── PHASE-4-FINAL-AUDIT.md
│       ├── PHASE-4-IMPLEMENTATION-MATRIX.md
│       ├── PHASE-4-KNOWN-LIMITATIONS.md
│       └── PHASE-4-RELEASE-READINESS.md
├── Cargo.toml
└── ...
```

---

## Dependency Graph

```
mark-lvm-allocation
    ↓
mark-storage-backend ← mark-system-backend
    ↓
mark-thin-pool-monitor
    ↓
mark-snapshot-manager
    ↓
mark-rollback-orchestrator
    ↓
mark-recovery ← mark-backup
    ↓
mark-recovery-usb (depends on ALL above)
```

**External Dependencies:** sgdisk, mkfs.fat, mkfs.ext4, grub-install, xorriso, restic, lvm2, qemu-system-x86_64, ovmf