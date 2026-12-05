# SNAPSHOT MANAGER EXISTING CODE AUDIT

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Audit Date**: 2024  
**Milestone**: 4.5 — Mark Snapshot Manager

---

## 1. RELEVANT EXISTING CRATES

| Crate | Purpose | Key Types / Constants |
|-------|---------|----------------------|
| `mark-lvm-allocation` | LVM Thin allocation planning | `VG_NAME`, `THIN_POOL_NAME`, `LV_ROOT`, `LV_HOME`, `LV_SWAP`, `LV_RECOVERY`, `LV_MAI_DATA`, `VG_RESERVE_MIN_PERCENT`, `VG_RESERVE_MAX_PERCENT`, `AllocSwapConfig` |
| `mark-storage-backend` | Storage execution & authorization | `DeviceIdentity`, `StorageExecutionPlan`, `AuthorizationToken`, `StorageError`, `create_execution_plan`, `execute_storage_plan` |
| `mark-swap` | Hybrid swap (ZRAM + disk) | `SwapPlan`, `ZramConfig`, `DiskSwapConfig`, `SwapRuntimeStatus`, `SwapHealth` |
| `mark-thin-pool-monitor` | Thin pool monitoring & autoextend | `ThinPoolUsage`, `ThinPoolHealth`, `SnapshotPressure`, `VolumeGroupCapacity`, `AutoextendPlan`, `MonitoringPolicy`, `ThinPoolMonitorStatus` |

---

## 2. REUSABLE COMPONENTS

### Constants (from `mark-lvm-allocation`)
- `VG_NAME` = "mark-vg"
- `THIN_POOL_NAME` = "mark-pool"
- `LV_ROOT` = "lv-root"
- `LV_HOME` = "lv-home"
- `LV_SWAP` = "lv-swap"
- `LV_RECOVERY` = "lv-recovery"
- `LV_MAI_DATA` = "lv-mai-data"
- `VG_RESERVE_MIN_PERCENT` = 15
- `VG_RESERVE_MAX_PERCENT` = 20
- `THIN_POOL_NAME` = "mark-pool"
- `VG_NAME` = "mark-vg"

### Types & Interfaces (from `mark-thin-pool-monitor`)
- `ThinPoolUsage` — real-time pool usage with data/metadata percentages
- `ThinPoolHealth` — enum: `Healthy`, `Warning`, `High`, `Critical`, `Protection`, `Unknown`
- `SnapshotPressure` — enum: `None`, `PauseNonessential`, `PauseAndNotify`, `ProtectionMode`
- `SnapshotPressure::from_health()` — maps `ThinPoolHealth` to snapshot policy
- `ThinPoolMonitorStatus` — complete monitoring snapshot
- `MonitoringPolicy` — thresholds and autoextend config
- `ThinPoolUsage.data_percent`, `metadata_percent`
- `ThinPoolUsage.data_level`, `metadata_level` (independent Data/Metadata tracking)
- `ThinPoolHealth::from_levels(data, metadata)` — max of data/metadata levels

### Storage Authorization (from `mark-storage-backend`)
- `AuthorizationToken` — bound to device + plan hash + operations hash
- `StorageExecutionPlan` — complete execution plan with operations
- `AuthorizationToken` fields: `device_path`, `device_major`, `device_minor`, `plan_hash`, `operations_hash`, `created_at`, `expires_at`, `single_use`
- `StorageError` variants: `AuthorizationFailed`, `DeviceValidation`, `DeviceProtected`, `OperationFailed`, `VerificationFailed`

### LVM Constants (from `mark-lvm-allocation`)
- `VG_NAME` = "mark-vg"
- `THIN_POOL_NAME` = "mark-pool"
- `LV_ROOT` = "lv-root" (thin, ext4)
- `LV_HOME` = "lv-home" (thick, ext4)
- `LV_SWAP` = "lv-swap" (thick, swap)
- `LV_RECOVERY` = "lv-recovery" (thick, ext4)
- `LV_MAI_DATA` = "lv-mai-data" (thick, ext4, optional)
- `VG_RESERVE_MIN_PERCENT` = 15
- `VG_RESERVE_MAX_PERCENT` = 20

### LVM Command Execution (from `mark-system-backend`)
- `run_command` — safe argument-array execution
- `atomic_write` — atomic file writes
- `ensure_dir` — directory creation

---

## 3. MISSING INTERFACES (TO BE IMPLEMENTED IN MARK-SNAPSHOT-MANAGER)

### Snapshot Data Model
- `SnapshotId` — unique identifier (UUID + timestamp)
- `SnapshotMetadata` — full snapshot record
- `SnapshotKind` — `PreUpdate`, `PostUpdate`, `Hourly`, `Daily`, `Weekly`, `Monthly`, `Manual`, `RecoveryCheckpoint`, `LastKnownGood`
- `SnapshotState` — `Creating`, `Created`, `Deleting`, `Deleted`, `Merging`, `Merged`, `Error`, `Unknown`
- `SnapshotHealth` — `Healthy`, `Degraded`, `Corrupted`, `Unknown`
- `SnapshotConsistency` — `CrashConsistent`, `FilesystemQuiesced`, `ApplicationConsistent`, `Unknown`
- `SnapshotMetadata` fields: ID, LV name, origin LV, VG/pool, kind, timestamp, update_tx_id, state, pool usage at creation, consistency, creation result, health, retention protection, description

### Snapshot Operations
- `create_snapshot(request: SnapshotCreateRequest) -> SnapshotCreateResult`
- `list_snapshots() -> SnapshotInventory`
- `delete_snapshot(request: SnapshotDeleteRequest) -> Result`
- `get_snapshot(id: SnapshotId) -> Option<SnapshotMetadata>`
- `validate_snapshot_for_rollback(id: SnapshotId) -> Result`

### Retention & Protection
- `SnapshotRetentionPolicy` with defaults per category
- Protected snapshots: `Manual`, `RecoveryCheckpoint`, `LastKnownGood`, `PreUpdate` (until post-update confirmed)
- Never delete: only usable recovery checkpoint, current LastKnownGood, snapshot referenced by pending rollback

### Consistency Model
- `SnapshotConsistency` enum: `CrashConsistent`, `FilesystemQuiesced`, `ApplicationConsistent`, `Unknown`
- Quiesce hook interface (pre-snapshot/post-snapshot)
- Hook execution with timeouts and failure recording

### Update Integration API
- `prepare_pre_update_snapshot(tx_id: String) -> SnapshotCreateResult`
- `complete_post_update_snapshot(tx_id: String, success: bool) -> SnapshotCreateResult`
- `promote_to_last_known_good(snapshot_id: SnapshotId) -> Result`
- `get_last_known_good() -> Option<SnapshotMetadata>`

### MAI Integration
- `MaiCheckpoint` trait/interface
- Snapshot metadata tracks MAI checkpoint status
- Root rollback never implies MAI data rollback
- If `/var/lib/mai` missing, MAI refuses startup

### Recovery API
- `list_recovery_candidates() -> Vec<SnapshotMetadata>`
- `get_recovery_metadata(id: SnapshotId) -> Option<SnapshotMetadata>`
- `is_rollback_candidate(id: SnapshotId) -> Result<bool>`
- `prepare_rollback_request(snapshot_id: SnapshotId, auth: AuthorizationToken) -> RollbackRequest`

### Rollback Orchestrator Contract (for Milestone 4.6)
- `validate_rollback_candidate(snapshot_id: SnapshotId) -> Result<RollbackValidation>`
- `get_rollback_candidates() -> Vec<RollbackCandidate>`
- `prepare_rollback_request(snapshot_id: SnapshotId, auth: AuthorizationToken) -> RollbackRequest`
- `submit_rollback_request(request: RollbackRequest) -> Result<RollbackOperationId>`
- `get_rollback_status(op_id: RollbackOperationId) -> RollbackStatus`

**Boundary**: Snapshot Manager validates and prepares rollback requests but does NOT execute `lvconvert --merge`. Milestone 4.6 owns rollback execution.

### Operation Journal
- Structured operation log with unique operation IDs
- States: `NotStarted`, `Started`, `Completed`, `Failed`, `Uncertain`
- Idempotent operation handling
- Bounded retries, timeouts
- Locking for conflicting LVM operations

---

## 4. COMPATIBILITY CONCERNS

| Concern | Assessment |
|---------|------------|
| LVM command execution | Reuse `mark-system-backend::run_command` — consistent argument-array pattern |
| Authorization | Use `mark-storage-backend::AuthorizationToken` pattern for snapshot operations |
| Thin pool pressure | Use `mark-thin-pool-monitor::SnapshotPressure::from_health()` |
| VG/Pool identity | Use constants from `mark-lvm-allocation` (`VG_NAME`, `THIN_POOL_NAME`, `LV_ROOT`) |
| VG reserve | Use `VG_RESERVE_MIN_PERCENT` / `VG_RESERVE_MAX_PERCENT` constants |
| LVM command execution | Use `mark-system-backend::run_command` for safe argument-array execution |
| Authorization tokens | Follow `mark-storage-backend::AuthorizationToken` pattern (device + plan hash) |
| Snapshot pressure integration | Use `mark-thin-pool-monitor::SnapshotPressure::from_health()` |
| MAI data separation | Snapshot metadata tracks MAI checkpoint status separately |
| Authorization | Snapshot operations require explicit authorization tokens |
| Rollback boundary | Snapshot Manager prepares requests; Milestone 4.6 executes merge |

---

## 5. PLANNED CRATE ARCHITECTURE

```
core/mark-snapshot-manager/
├── Cargo.toml
└── src/
    ├── lib.rs              # Public API re-exports
    ├── types.rs            # Core data types (SnapshotId, SnapshotMetadata, etc.)
    ├── kinds.rs            # SnapshotKind, SnapshotState, SnapshotHealth, SnapshotConsistency
    ├── metadata.rs         # SnapshotMetadata, SnapshotCreateRequest, SnapshotCreateResult
    ├── retention.rs        # SnapshotRetentionPolicy, protected snapshot logic
    ├── consistency.rs      # SnapshotConsistency, quiesce hook interface
    ├── creation.rs         # Snapshot creation workflow
    ├── inventory.rs        # SnapshotInventory, listing, filtering
    ├── retention_engine.rs # Retention enforcement, protected snapshot logic
    ├── update_integration.rs # Pre/Post update snapshot API
    ├── mai_integration.rs  # MAI checkpoint interface
    ├── recovery.rs         # Recovery API, rollback candidate validation
    ├── rollback_contract.rs # Rollback Orchestrator interface (for 4.6)
    ├── journal.rs          # Operation journal, concurrency, idempotency
    ├── validation.rs       # Pre-snapshot validation (VG, pool, origin, health)
    ├── error.rs            # SnapshotError types
    └── tests/
        ├── unit_tests.rs
        └── integration_tests.rs
```

---

## 6. POTENTIAL CONFLICTS WITH EXISTING STORAGE POLICIES

| Policy | Conflict Risk | Mitigation |
|--------|--------------|------------|
| VG reserve 15-20% | Snapshot creation consumes pool space; may trigger autoextend | Check reserve before creation; pause nonessential snapshots at ≥80% |
| Autoextend at 70% | Snapshot creation may push pool over threshold | Check pool pressure before creation; integrate with `SnapshotPressure` |
| MAI data separation | Root snapshot must not include MAI data | MAI data on separate thick LV; snapshot metadata tracks MAI checkpoint separately |
| Pre-update snapshots | Must survive update failure | Mark as protected until post-update confirmed |
| Recovery LV | Snapshot Manager must not modify recovery LV | Recovery LV is separate thick LV; only referenced for recovery metadata |
| Rollback boundary | Snapshot Manager prepares, 4.6 executes | Clear API boundary documented in `rollback_contract.rs` |
| Authorization | Follow `mark-storage-backend::AuthorizationToken` pattern | Use device + plan hash + operations hash binding |

---

## 6. AUDIT CONCLUSION

**Reusable**: 90% of constants, types, and infrastructure from existing crates.
**Missing**: 100% of snapshot-specific data model, lifecycle, retention, consistency, update integration, MAI separation, recovery API, rollback contract, journaling.
**No conflicts**: Design aligns with existing storage policies. All integration points use existing constants and interfaces.

**Ready to implement**: `core/mark-snapshot-manager/` crate with modular architecture as specified.