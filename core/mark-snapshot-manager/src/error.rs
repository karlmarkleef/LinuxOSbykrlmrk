//! Error types for the Snapshot Manager.

use std::fmt;
use thiserror::Error;

/// All errors from the Snapshot Manager.
#[derive(Debug, Error)]
pub enum SnapshotError {
    #[error("LVM command not found: {0}")]
    LvmNotFound(String),

    #[error("VG not found: {0}")]
    VgNotFound(String),

    #[error("Thin pool not found: {0}")]
    PoolNotFound(String),

    #[error("Origin LV not found: {0}")]
    OriginNotFound(String),

    #[error("LVM command failed: {0}")]
    LvmCommandFailed(String),

    #[error("invalid LVM output: {0}")]
    InvalidLvmOutput(String),

    #[error("invalid snapshot ID: {0}")]
    InvalidSnapshotId(String),

    #[error("snapshot not found: {0}")]
    SnapshotNotFound(String),

    #[error("snapshot already exists: {0}")]
    SnapshotAlreadyExists(String),

    #[error("snapshot is protected from deletion: {0}")]
    SnapshotProtected(String),

    #[error(
        "snapshot is in invalid state for operation: snapshot_id={snapshot_id}, current={current}, expected={expected}"
    )]
    InvalidSnapshotState {
        snapshot_id: String,
        current: String,
        expected: String,
    },

    #[error("VG identity mismatch: expected {expected}, found {found}")]
    VgIdentityMismatch { expected: String, found: String },

    #[error("Pool identity mismatch: expected {expected}, found {found}")]
    PoolIdentityMismatch { expected: String, found: String },

    #[error("Origin LV identity mismatch: expected {expected}, found {found}")]
    OriginIdentityMismatch { expected: String, found: String },

    #[error("VG reserve would be violated: need {needed}%, have {available}%")]
    ReserveViolation { needed: u8, available: u8 },

    #[error("Thin pool pressure prevents operation: {0}")]
    PoolPressure(String),

    #[error("Thin pool in protection mode: snapshot operations restricted")]
    ProtectionMode,

    #[error("VG reserve would be violated: need {needed}%, would leave {remaining}%")]
    ReserveViolationAfter { needed: u8, remaining: u8 },

    #[error("MAI checkpoint required but unavailable")]
    MaiCheckpointUnavailable,

    #[error("MAI checkpoint failed: {0}")]
    MaiCheckpointFailed(String),

    #[error("Update transaction not found: {0}")]
    UpdateTransactionNotFound(String),

    #[error("Update transaction already has pre-update snapshot: {0}")]
    PreUpdateSnapshotExists(String),

    #[error("Update transaction missing pre-update snapshot: {0}")]
    PreUpdateSnapshotMissing(String),

    #[error("LastKnownGood snapshot not found")]
    LastKnownGoodNotFound,

    #[error("Rollback candidate validation failed: {0}")]
    RollbackValidationFailed(String),

    #[error("Rollback request preparation failed: {0}")]
    RollbackRequestFailed(String),

    #[error("Operation journal error: {0}")]
    JournalError(String),

    #[error("Concurrency lock acquisition failed: {0}")]
    LockError(String),

    #[error("Operation timeout: {0}")]
    Timeout(String),

    #[error("Hook execution failed: {hook} - {details}")]
    HookFailed { hook: String, details: String },

    #[error("Hook timeout: {0}")]
    HookTimeout(String),

    #[error("LVM command failed: {command} - {details}")]
    LvmCommandFailedWithDetails { command: String, details: String },

    #[error("Rollback orchestrator error: {0}")]
    RollbackOrchestratorError(String),

    #[error("Invalid snapshot metadata: {0}")]
    InvalidMetadata(String),

    #[error("Snapshot creation requires valid authorization")]
    AuthorizationRequired,

    #[error("Authorization token invalid or expired")]
    InvalidAuthorization,

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("UUID error: {0}")]
    Uuid(#[from] uuid::Error),

    #[error("Allocation error: {0}")]
    Allocation(#[from] mark_lvm_allocation::AllocationError),

    #[error("Thin pool monitor error: {0}")]
    ThinPoolMonitor(#[from] mark_thin_pool_monitor::MonitorError),

    #[error("Storage backend error: {0}")]
    StorageBackend(#[from] mark_storage_backend::StorageError),

    #[error("System backend error: {0}")]
    SystemBackend(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),
}

impl SnapshotError {
    /// Check if this error is retryable.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            SnapshotError::LvmCommandFailed(_)
                | SnapshotError::LvmCommandFailedWithDetails { .. }
                | SnapshotError::Timeout(_)
                | SnapshotError::LockError(_)
        )
    }

    /// Check if this error indicates a permanent failure that should not be retried.
    pub fn is_permanent(&self) -> bool {
        matches!(
            self,
            SnapshotError::InvalidSnapshotId(_)
                | SnapshotError::InvalidSnapshotState { .. }
                | SnapshotError::SnapshotProtected(_)
                | SnapshotError::SnapshotProtected(_)
                | SnapshotError::VgIdentityMismatch { .. }
                | SnapshotError::PoolIdentityMismatch { .. }
                | SnapshotError::OriginIdentityMismatch { .. }
                | SnapshotError::InvalidSnapshotId(_)
                | SnapshotError::InvalidMetadata(_)
                | SnapshotError::InvalidArgument(_)
        )
    }
}
