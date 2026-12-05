# Rollback Orchestrator (Milestone 4.6)

## Overview

The Rollback Orchestrator executes validated rollback requests from the Snapshot Manager (Milestone 4.5). It coordinates the complete LVM thin snapshot merge operation with full safety guarantees.

## Responsibilities

1. **Validate rollback candidates** - Re-verify snapshot eligibility at execution time
2. **Validate exact origin and snapshot identity** - Ensure no unrelated snapshots merged
3. **Check VG and Thin Pool health** - Verify capacity, reserve, pool health
4. **Check snapshot health and eligibility** - Verify state, health, consistency
5. **Validate authorization** - Confirm token matches device and plan
6. **Coordinate filesystem and volume state** - Unmount, deactivate, merge, reactivate
7. **Execute controlled rollback operations** - LVM thin snapshot merge via lvconvert
8. **Journal every state transition** - Durable operation log for recovery
9. **Recover safely from interrupted operations** - State machine with retry logic
10. **Provide recovery status to Recovery environment** - Status API for 4.7

## Architecture

### State Machine

```
Pending → Validating → PreMergeChecks → DeactivatingOrigin → Merging
                                                            ↓
                                              PostMergeVerification → ReactivatingOrigin → Completed
                                                            ↓
                                                        Failed → (Recoverable)
```

### State Definitions

| State | Description | Progress | Cancellable |
|-------|-------------|----------|-------------|
| Pending | Operation initialized | 0% | Yes |
| Validating | Re-validate candidate | 10% | Yes |
| PreMergeChecks | Pool health, reserve, LV checks | 20% | Yes |
| DeactivatingOrigin | Unmount & deactivate origin LV | 35% | No |
| Merging | Execute lvconvert --merge | 55% | No |
| PostMergeVerification | fsck, LV active check | 75% | No |
| ReactivatingOrigin | Activate origin LV | 90% | No |
| Completed | All phases complete | 100% | No |
| Failed | Error occurred | - | No |
| Cancelled | User cancelled | - | N/A |
| Recovered | Recovered from interruption | - | No |

## Safety Guarantees

### Never Merge Unrelated Snapshot
- Validates snapshot ID matches authorized request
- Verifies origin LV matches snapshot metadata
- Confirms VG and thin pool identity

### Never Operate on Unrelated VG/LV
- Validates VG name matches `mark-vg`
- Validates thin pool name matches `mark-pool`
- Verifies origin LV is `lv-root`

### Never Force-Deactivate Mounted Volume
- Checks mount status with `findmnt`
- Only unmounts if in recovery environment
- Returns error if mounted in normal operation

### Never Automatically Reboot
- All operations are userspace LVM commands
- No system reboot triggered
- Recovery environment handles boot if needed

### Never Modify Physical EFI/Windows Boot Manager
- Pure LVM/userspace operations
- No partition table modifications
- No EFI variable manipulation

### Never Assume LVM Merge Completed
- Polls `lvs` until snapshot LV disappears
- Verifies origin LV active after merge
- Runs fsck.ext4 read-only verification

## API Reference

### Public Types

```rust
// State machine
RollbackState, RollbackOperation, RollbackStateMachine

// Validation
ValidationResult, ValidationChecks

// Execution
execute_rollback(), execute_rollback_phases()

// Status & Control
get_rollback_status(), cancel_rollback()

// Journal
record_operation(), get_operation_log()

// Recovery
check_recovery_status(), recover_rollback(), export_recovery_metadata()
```

### Public Functions

```rust
// Execute full rollback
pub async fn execute_rollback(
    snapshot_id: SnapshotId,
    authorization_token: AuthorizationToken,
    reason: String,
) -> Result<RollbackOperation, RollbackError>;

// Execute from existing operation (for recovery)
pub async fn execute_rollback_phases(operation: RollbackOperation) -> Result<RollbackOperation, RollbackError>;

// Status
pub fn get_rollback_status(operation_id: Uuid) -> Option<RollbackOperation>;

// Control
pub fn cancel_rollback(operation_id: Uuid) -> Result<RollbackOperation, RollbackError>;

// Recovery
pub async fn check_recovery_status(operation_id: Uuid) -> Result<RecoveryStatus, RollbackError>;
pub async fn recover_rollback(operation_id: Uuid) -> Result<RollbackOperation, RollbackError>;
pub fn export_recovery_metadata(operation_id: Uuid) -> Result<RecoveryMetadata, RollbackError>;

// Journal
pub fn record_operation(op_type: OperationType, snapshot_id: Option<SnapshotId>, details: Value, parent: Option<Uuid>) -> Option<Uuid>;
pub fn get_operation_log(op_id: Uuid) -> Vec<RollbackJournalEntry>;
```

## Error Handling

All errors use `RollbackError` enum with variants:
- `SnapshotValidation` - From Snapshot Manager validation
- `Storage` - From storage backend
- `System` - IO errors
- `Monitor` - Thin pool monitor errors
- `InvalidStateTransition` - Invalid state machine transition
- `OperationNotFound` - Operation ID not found
- `AlreadyInProgress` - Concurrent rollback for same snapshot
- `NotEligible` - Snapshot failed validation
- `AuthorizationFailed` - Token invalid or missing
- `MergeFailed` - lvconvert --merge failed
- `FilesystemCheckFailed` - fsck failed
- `VolumeStateMismatch` - Unexpected LV state
- `Cancelled` - User cancelled
- `Timeout` - Operation timed out
- `Internal` - Internal errors
- `RecoveryError` - Recovery environment errors
- `InsufficientReserve` - VG reserve not maintained
- `OriginMismatch` - Origin LV doesn't match
- `ThinPoolUnhealthy` - Pool in protection/critical state

## Recovery Integration

### Interrupted Operation Recovery
1. Recovery environment calls `check_recovery_status(operation_id)`
2. Returns `RecoveryStatus` with `recoverable` flag and `recommended_action`
3. If `recoverable`, call `recover_rollback(operation_id)`
3. State machine resumes from last completed step:
   - Failed during merge → resume at PostMergeVerification
   - Failed during deactivate → resume at Merging
   - Failed during pre-checks → resume at DeactivatingOrigin
   - Failed during validation → resume at PreMergeChecks

### Recovery Metadata Export
```rust
pub fn export_recovery_metadata(operation_id: Uuid) -> Result<RecoveryMetadata, RollbackError>;
```
Exports complete operation state, snapshot metadata, journal entries for recovery environment diagnostics.

## Testing

Run tests: `cargo test -p mark-rollback-orchestrator`

Tests cover:
- State machine creation and valid transitions
- Invalid transition rejection
- Cancellation from non-terminal states
- Terminal state detection
- Validation result construction
- Recovery action determination
- Recoverability determination
- Journal creation and transition recording
- Global state machine access

## Configuration

No runtime configuration. Uses constants from `mark-lvm-allocation`:
- VG: `mark-vg`
- Thin pool: `mark-pool`
- Origin LV: `lv-root`

## Dependencies

- `mark-snapshot-manager` - Snapshot metadata, validation, types
- `mark-storage-backend` - AuthorizationToken, verify_authorization
- `mark-thin-pool-monitor` - Pool status, health checks
- `mark-system-backend` - run_command, atomic_write
- `mark-lvm-allocation` - AllocationPlan (for plan creation)

## Safety Notes

1. **No automatic retries on merge failure** - Requires manual intervention via recovery
2. **No silent data loss** - All failures produce detailed errors
3. **Idempotent operations** - Journal tracks completed steps
4. **Audit trail** - Every state transition journaled with timestamp
5. **Concurrency safe** - Per-resource locking prevents concurrent rollbacks

## Limitations

- Single rollback at a time (per-resource locking)
- No automatic filesystem remount after reactivation (handled by recovery env)
- No application-level consistency (deferred to 4.5 hooks)
- Recovery environment integration is basic (enhanced in 4.7)

## Future Work (Post 4.6)

- Multi-snapshot rollback support
- Parallel rollback for independent volumes
- Integration with systemd for service coordination
- Automated rollback testing in CI
- Performance optimization for large snapshots