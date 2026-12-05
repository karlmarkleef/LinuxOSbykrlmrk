# Phase 4 Integration Matrix

**Project:** Mark Linux  
**Version:** `0.0.3_dev`  
**Build:** `021226_11911`  

---

## Cross-Component Integration Points

| Component A | Component B | Interface | Status | Test Coverage |
|-------------|-------------|-----------|--------|---------------|
| mark-lvm-allocation | mark-storage-backend | `AllocationPlan` → `LvmLayout` | ✅ | UNIT |
| mark-storage-backend | mark-thin-pool-monitor | `LvmLayout` → `MonitoringPolicy` | ✅ | UNIT |
| mark-thin-pool-monitor | mark-snapshot-manager | `ThinPoolHealth` → `SnapshotPressure` | ✅ | MOCKED |
| mark-snapshot-manager | mark-rollback-orchestrator | `SnapshotMetadata` → `RollbackOperation` | ✅ | MOCKED |
| mark-rollback-orchestrator | mark-recovery | `RollbackOperation` → CLI | ✅ | MOCKED |
| mark-recovery | mark-backup | `BackupExecutor` → CLI | ✅ | MOCKED |
| mark-backup | mark-storage-backend | Repository on LV | ⏳ | REAL CMD NEEDED |
| mark-recovery-usb | mark-recovery | Embedded CLI binary | ⏳ | REAL CMD NEEDED |
| mark-recovery-usb | mark-snapshot-manager | Embedded CLI binary | ⏳ | REAL CMD NEEDED |
| mark-recovery-usb | mark-rollback-orchestrator | Embedded CLI binary | ⏳ | REAL CMD NEEDED |
| mark-recovery-usb | mark-backup | Embedded CLI binary | ⏳ | REAL CMD NEEDED |
| mark-storage-backend | initramfs | `InitramfsConfig` → hooks | ✅ | UNIT |
| mark-recovery-usb | initramfs | `create_initramfs_config()` | ✅ | UNIT |
| mark-lvm-allocation | GRUB | Partition layout → boot config | ✅ | MOCKED |
| mark-recovery-usb | GRUB | `generate_grub_config()` | ✅ | MOCKED |

---

## Data Flow Validation

### 1. Disk → LVM Allocation → Storage Backend
```
Input: disk_size_gib, mai_enabled, hibernate
    ↓ mark-lvm-allocation
AllocationPlan: {vg_size, lv_sizes, thin_pool, reserve}
    ↓ mark-storage-backend
LvmLayout: {pv, vg, thin_pool, lvs, operations}
    ↓ mark-storage-backend
Operations: [pvcreate, vgcreate, lvcreate, mkfs, mount]
```
**Validation:** `total_allocated_equals_disk_minus_unallocated` test

### 2. Storage Backend → Thin Pool Monitor
```
Input: LvmLayout (thin_pool, lvs)
    ↓ mark-thin-pool-monitor
MonitoringPolicy: {thresholds, reserve, actions}
    ↓ mark-thin-pool-monitor
Dmeventd Service: systemd unit for monitoring
```
**Validation:** `dmeventd_service_generation` test

### 3. Thin Pool Monitor → Snapshot Manager
```
Input: ThinPoolHealth, UsageLevel, SnapshotPressure
    ↓ mark-snapshot-manager
SnapshotCreateRequest: {kind, size, name}
    ↓ mark-snapshot-manager
SnapshotMetadata: {id, origin, size, timestamp, health}
```
**Validation:** `mai_checkpoint_status`, `retention_plan_new` tests

### 4. Snapshot Manager → Rollback Orchestrator
```
Input: SnapshotMetadata, origin LV
    ↓ mark-rollback-orchestrator
RollbackOperation: {id, snapshot_id, state, auth_token}
    ↓ mark-rollback-orchestrator
State Machine: PLANNED → EXECUTING → COMMITTED/ROLLED_BACK
```
**Validation:** `valid_transitions`, `journal_creation` tests

### 5. Rollback Orchestrator → Recovery CLI
```
Input: RollbackOperation
    ↓ mark-recovery CLI
Commands: rollback plan/execute/list/status
    ↓ mark-recovery CLI
Output: JSON status, progress, errors
```
**Validation:** `rollback_command_list_args`, `integration_mock_rollback_execution_flow` tests

### 6. Recovery CLI → Backup Executor
```
Input: BackupRepository, RestoreRequest
    ↓ mark-backup executor
Backup/Restore: restic commands
    ↓ mark-backup executor
Result: BackupResult / RestoreResult
```
**Validation:** `integration_mock_backup_restore_flow` test

### 7. Recovery USB → Embedded Components
```
Input: RecoveryUsbConfig
    ↓ mark-recovery-usb build_image()
Components embedded:
- mark-recovery binary
- mark-snapshot-manager (via mark-recovery)
- mark-rollback-orchestrator (via mark-recovery)
- mark-backup (via mark-recovery)
- LVM tools, restic, jq
    ↓ mark-recovery-usb validation
Output: Bootable ISO/IMG with checksums
```
**Validation:** `validate_image()`, `verify_checksums()` in validation.rs

---

## Configuration Consistency

| Parameter | Source Crate | Consumed By | Consistency Check |
|-----------|-------------|-------------|-------------------|
| `VG_NAME` | mark-lvm-allocation | All | Constant `"mark-vg"` |
| `THIN_POOL_NAME` | mark-lvm-allocation | All | Constant `"mark-pool"` |
| `LV_ROOT` | mark-lvm-allocation | All | Constant `"lv-root"` |
| `LV_HOME` | mark-lvm-allocation | All | Constant `"lv-home"` |
| `LV_SWAP` | mark-lvm-allocation | All | Constant `"lv-swap"` |
| `LV_RECOVERY` | mark-lvm-allocation | All | Constant `"lv-recovery"` |
| `LV_MAI_DATA` | mark-lvm-allocation | All | Constant `"lv-mai-data"` |
| `VG_RESERVE_MIN/MAX` | mark-lvm-allocation | thin-pool-monitor | 15% / 20% |
| `RECOVERY_LV_SIZE` | mark-lvm-allocation | recovery-usb | 8 GiB default |
| `EFI_PARTITION_SIZE` | recovery-usb config | partition.rs | 100 MiB |
| `KERNEL_CMDLINE` | recovery-usb config | bootloader.rs | `recovery=1 root=UUID=...` |

---

## CLI Interface Consistency

| Command | Crate | Subcommands | Output Format |
|---------|-------|-------------|---------------|
| `mark-recovery` | mark-recovery | system/snapshot/rollback/diagnose/backup | JSON/Human |
| `mark-backup` | mark-backup | backup/restore/snapshot/repository/retention | JSON/Human |
| `mark-recovery-usb` | mark-recovery-usb | build/validate/iso/write-usb/config | JSON/Human |

All CLIs share:
- `--json` flag for JSON output
- `--verbose` for debug logging
- `--dry-run` for simulation
- `--config` for config file override
- Consistent error codes (1 = error, 0 = success)

---

## Error Handling Chain

```
External Command Failure
    ↓ std::process::Command
anyhow::Error (via .with_context())
    ↓ RecoveryUsbError::CommandExecution
    ↓ mark-recovery-usb CLI
OutputHandler::error() → JSON/Human
    ↓ Exit code 1
```

| Layer | Error Type | Conversion |
|-------|------------|------------|
| std/io | `std::io::Error` | `From` impl |
| anyhow | `anyhow::Error` | `From` impl |
| serde | `serde_json::Error` | `From` impl |
| toml | `toml::ser/de::Error` | `From` impl |
| uuid | `uuid::Error` | `From` impl |
| hex | `hex::FromHexError` | `From` impl |
| walkdir | `walkdir::Error` | `From` impl |
| Custom | `RecoveryUsbError` variants | Direct |

---

## State Machine Consistency

### Rollback State Machine (mark-rollback-orchestrator)
```
PLANNED → EXECUTING → COMMITTED
    ↓           ↓
CANCELLED   ROLLED_BACK
```

Valid transitions tested:
- `PLANNED → EXECUTING`
- `EXECUTING → COMMITTED`
- `EXECUTING → ROLLED_BACK`
- `PLANNED → CANCELLED`
- `EXECUTING → CANCELLED` (not allowed)

### Recovery State Machine (mark-recovery)
```
DETECTING → DIAGNOSING → RECOVERING → COMPLETED
    ↓           ↓           ↓
  FAILED     FAILED      FAILED
```

---

## Boot Configuration Consistency

| Component | GRUB Config | Kernel Params | Initramfs |
|-----------|-------------|---------------|-----------|
| Recovery USB | `generate_grub_config()` | `recovery=1 root=UUID=...` | `mkinitcpio.conf.recovery` |
| Installed System | mark-storage-backend | Same | mark-storage-backend |

Both use:
- `recovery=1` flag
- `root=UUID=RECOVERY_UUID` / `UUID=ROOT_UUID`
- `rw rootflags=defaults,noatime`
- LVM2, thin pool, ext4 modules in initramfs

---

## Test Gap Analysis

| Integration Point | Unit Test | Mocked Integration | Real Command | Disposable Disk | Disposable VM |
|-------------------|-----------|-------------------|--------------|-----------------|---------------|
| Allocation → Storage | ✅ | ❌ | N/A | N/A | N/A |
| Storage → Thin Pool | ✅ | ✅ | N/A | N/A | N/A |
| Thin Pool → Snapshot | ✅ | ✅ | N/A | N/A | N/A |
| Snapshot → Rollback | ✅ | ✅ | N/A | N/A | N/A |
| Rollback → Recovery CLI | ✅ | ✅ | ⏳ | N/A | N/A |
| Recovery CLI → Backup | ✅ | ✅ | ⏳ | ⏳ | N/A |
| USB → Embedded CLI | ✅ | ✅ | ⏳ | ⏳ | ⏳ |
| USB → GRUB | ✅ | ✅ | ⏳ | ⏳ | ⏳ |
| USB → Initramfs | ✅ | ✅ | ⏳ | ⏳ | N/A |
| Backup → Restic | ✅ | ✅ | ⏳ | ⏳ | N/A |
| Restore → Verify | ✅ | ✅ | ⏳ | ⏳ | N/A |
| QEMU UEFI Boot | N/A | N/A | N/A | N/A | ⏳ |
| QEMU BIOS Boot | N/A | N/A | N/A | N/A | ⏳ |

**Legend:**
- ✅ = Implemented and passing
- ⏳ = Framework ready, needs Linux execution
- N/A = Not applicable at this level