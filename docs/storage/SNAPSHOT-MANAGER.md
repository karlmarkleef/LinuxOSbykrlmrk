# Mark Snapshot Manager (Milestone 4.5)

## Overview

The Mark Snapshot Manager provides controlled snapshot lifecycle management for ext4 root filesystem on LVM thin-provisioned storage. It integrates with thin pool monitoring, update transactions, MAI data separation, and recovery operations.

## Features Implemented

### Snapshot Creation
- **Types**: Pre-update, Post-update, Hourly, Daily, Weekly, Monthly, Manual, RecoveryCheckpoint, LastKnownGood
- **Consistency Levels**: CrashConsistent, FilesystemQuiesced, ApplicationConsistent
- **Pre/Post hooks**: Filesystem sync, application-specific quiesce hooks
- **Dry-run support**: Validate without creating

### Snapshot Metadata & Inventory
- Complete metadata stored in `/var/lib/mark/snapshots/`
- JSON serialization with serde
- Atomic writes via `mark-system-backend::atomic_write`
- Query by kind, state, health, time range, update transaction ID

### Health & Integrity Checks
- **Health states**: Healthy, Degraded, Corrupted, Unknown
- **Consistency verification**: fsck.ext4 read-only checks
- **LV existence verification**: LVM attribute checks
- **Filesystem type verification**: blkid TYPE=ext4 validation

### Retention Policy
Default retention counts:
| Type | Retention |
|------|-----------|
| Pre-update | 5 |
| Post-update | 5 |
| Hourly | 6 |
| Daily | 7 |
| Weekly | 4 |
| Monthly | 3 |

**Protected from auto-deletion**:
- Manual snapshots
- RecoveryCheckpoint
- LastKnownGood
- Snapshots referenced by pending rollback
- Only valid recovery checkpoint

### Thin Pool Pressure Integration
- Integrates with `mark-thin-pool-monitor`
- Blocks non-essential snapshots in Protection mode
- Pauses non-essential in High pressure
- Validates VG reserve maintained

### Update Transaction Integration
- Pre-update snapshot creation
- Post-update snapshot creation
- LastKnownGood promotion
- Rollback to pre-update on failure

### MAI Data Separation
- Verifies MAI data LV exists and is thick (not thin)
- Separate from root snapshot rollback
- MAI checkpoint coordination interface

### Rollback Orchestrator Contract (4.5 → 4.6)
Stable interface for 4.6 Rollback Orchestrator:
- `validate_rollback_candidate()` - Validate snapshot eligibility
- `get_rollback_candidates()` - List all valid candidates
- `prepare_rollback_request()` - Prepare rollback with authorization
- `submit_rollback_request()` - Submit to 4.6 (placeholder)
- `get_rollback_status()` - Query status (placeholder)

### Operation Journal
- Structured durable operation journal
- State transitions: Pending → Validating → PreMergeChecks → DeactivatingOrigin → Merging → PostMergeVerification → ReactivatingOrigin → Completed
- Uncertain outcome tracking
- Idempotency support
- Automatic cleanup (keep last N entries)

### Concurrency Control
- Per-resource locking (snapshot ID, VG name)
- Global lock manager with RAII guards
- Deadlock prevention via lock ordering

## API Reference

### Public Types (re-exported from crate root)
- `SnapshotId`, `UpdateTransactionId`
- `SnapshotKind`, `SnapshotState`, `SnapshotHealth`, `SnapshotConsistency`
- `SnapshotProtection`, `SnapshotMetadata`, `SnapshotInventory`
- `SnapshotFilter`, `SnapshotRetentionPolicy`, `RetentionPlan`
- `RollbackValidation`, `RollbackRequest`, `RollbackStatus`, `RollbackOperation`
- `VerificationStatus`, `ThinPoolSummary`, `VgSummary`

### Public Functions
```rust
// Creation
pub async fn create_snapshot(request: SnapshotCreateRequest) -> Result<SnapshotCreateResult, SnapshotError>;
pub async fn validate_snapshot_creation(request: &SnapshotCreateRequest) -> Result<(), SnapshotError>;

// Inventory
pub fn list_snapshots(filter: Option<SnapshotFilter>) -> Result<Vec<SnapshotMetadata>, SnapshotError>;
pub fn get_snapshot_metadata(id: SnapshotId) -> Result<SnapshotMetadata, SnapshotError>;
pub fn get_snapshot_inventory(filter: Option<SnapshotFilter>) -> Result<SnapshotInventory, SnapshotError>;

// Retention
pub fn apply_retention_policy(inventory: &SnapshotInventory, policies: Option<Vec<SnapshotRetentionPolicy>>) -> Result<RetentionPlan, SnapshotError>;
pub fn is_snapshot_protected(snapshot: &SnapshotMetadata) -> bool;

// Update Integration
pub async fn prepare_pre_update_snapshot(tx_id: Option<UpdateTransactionId>, package_count: usize, packages: Vec<String>) -> Result<SnapshotCreateResult, SnapshotError>;
pub async fn complete_post_update_snapshot(tx_id: UpdateTransactionId) -> Result<SnapshotCreateResult, SnapshotError>;
pub async fn promote_to_last_known_good(snapshot_id: SnapshotId) -> Result<(), SnapshotError>;
pub fn get_last_known_good() -> Result<Option<SnapshotMetadata>, SnapshotError>;

// MAI Integration
pub async fn request_mai_checkpoint(snapshot_id: SnapshotId, description: Option<String>) -> Result<MaiCheckpointResult, SnapshotError>;
pub fn mai_checkpoint_status(snapshot_id: SnapshotId) -> Result<MaiCheckpointStatus, SnapshotError>;

// Recovery
pub fn list_recovery_candidates() -> Result<Vec<RecoveryCandidate>, SnapshotError>;
pub fn get_recovery_metadata(snapshot_id: SnapshotId) -> Result<RecoveryCandidate, SnapshotError>;
pub fn is_rollback_candidate(snapshot_id: SnapshotId) -> Result<bool, SnapshotError>;

// Rollback Contract
pub async fn validate_rollback_candidate(snapshot_id: SnapshotId) -> Result<RollbackValidation, SnapshotError>;
pub async fn get_rollback_candidates() -> Result<Vec<RollbackCandidate>, SnapshotError>;
pub fn prepare_rollback_request(snapshot_id: SnapshotId, auth: AuthorizationToken, reason: String) -> Result<RollbackRequest, SnapshotError>;
pub async fn submit_rollback_request(request: RollbackRequest) -> Result<Uuid, SnapshotError>;
pub async fn get_rollback_status(op_id: Uuid) -> Result<RollbackStatus, SnapshotError>;

// Journal
pub fn record_operation(op_type: OperationType, snapshot_id: Option<SnapshotId>, details: serde_json::Value, parent: Option<Uuid>) -> Option<Uuid>;
pub fn get_operation_log(op_id: Uuid) -> Vec<OperationJournalEntry>;

// Validation
pub async fn validate_snapshot_creation_prerequisites(request: &SnapshotCreateRequest) -> Result<(), SnapshotError>;
```

## Safety Guarantees

1. **No physical disk modifications** - All operations use LVM logical volumes
2. **No host bootloader modifications** - Pure LVM/userspace operations
3. **Authorization required** - All privileged operations require valid token
4. **No automatic destructive operations** - Retention requires explicit apply
5. **Rollback execution deferred to 4.6** - This crate only prepares/validates

## Testing

Run tests: `cargo test -p mark-snapshot-manager`

Tests cover:
- Snapshot creation with various kinds
- Inventory filtering and queries
- Retention policy application with protections
- Update transaction lifecycle
- MAI checkpoint coordination
- Recovery candidate listing
- Rollback contract validation
- Journal state transitions
- Validation prerequisites

## Integration

Dependencies:
- `mark-lvm-allocation` - Constants (VG_NAME, THIN_POOL_NAME, etc.)
- `mark-storage-backend` - AuthorizationToken, run_command, atomic_write
- `mark-thin-pool-monitor` - Thin pool status, pressure levels
- `mark-system-backend` - run_command, atomic_write, ensure_dir

## Configuration

No runtime configuration required. Constants defined in `mark-lvm-allocation`:
- `VG_NAME = "mark-vg"`
- `THIN_POOL_NAME = "mark-pool"`
- `LV_ROOT = "lv-root"`
- `VG_RESERVE_MIN_PERCENT = 15`
- `VG_RESERVE_MAX_PERCENT = 20`

## Limitations

- Application-consistent snapshots require application-specific hook integration (not included)
- MAI checkpoint provider is a stub (returns MaiCheckpointUnavailable)
- Rollback execution is deferred to Milestone 4.6
- Recovery environment integration is placeholder for 4.7
- Backup integration is placeholder for 4.8

## Future Work (Post 4.5)

- Application-specific consistency hooks (databases, etc.)
- MAI checkpoint provider implementation
- Full rollback execution in 4.6
- Recovery LV integration in 4.7
- Restic backup in 4.8
- Recovery USB in 4.9