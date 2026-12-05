//! Error types for the Rollback Orchestrator.

use mark_snapshot_manager::SnapshotError;
use mark_storage_backend::StorageError;
use mark_thin_pool_monitor::MonitorError;
use std::io;
use thiserror::Error;

/// All errors that can occur during rollback orchestration.
#[derive(Debug, Error)]
pub enum RollbackError {
    /// Validation errors from snapshot manager
    #[error("Snapshot validation failed: {0}")]
    SnapshotValidation(#[from] SnapshotError),

    /// Storage backend errors
    #[error("Storage operation failed: {0}")]
    Storage(#[from] StorageError),

    /// System backend errors
    #[error("System operation failed: {0}")]
    System(#[from] io::Error),

    /// Thin pool monitor errors
    #[error("Thin pool monitor error: {0}")]
    Monitor(#[from] MonitorError),

    /// Invalid rollback state transition
    #[error("Invalid state transition: {0}")]
    InvalidStateTransition(String),

    /// Rollback operation not found
    #[error("Rollback operation not found: {0}")]
    OperationNotFound(String),

    /// Rollback already in progress for this snapshot
    #[error("Rollback already in progress for snapshot {0}")]
    AlreadyInProgress(String),

    /// Snapshot not eligible for rollback
    #[error("Snapshot not eligible for rollback: {0}")]
    NotEligible(String),

    /// Authorization failed or missing
    #[error("Authorization failed: {0}")]
    AuthorizationFailed(String),

    /// LVM merge operation failed
    #[error("LVM merge failed: {0}")]
    MergeFailed(String),

    /// Filesystem check failed
    #[error("Filesystem check failed: {0}")]
    FilesystemCheckFailed(String),

    /// Volume not in expected state
    #[error("Volume not in expected state: {0}")]
    VolumeStateMismatch(String),

    /// Rollback operation cancelled
    #[error("Rollback operation cancelled: {0}")]
    Cancelled(String),

    /// Rollback operation timed out
    #[error("Rollback operation timed out: {0}")]
    Timeout(String),

    /// Internal error
    #[error("Internal error: {0}")]
    Internal(String),

    /// Recovery environment error
    #[error("Recovery environment error: {0}")]
    RecoveryError(String),

    /// Insufficient VG reserve for rollback
    #[error("Insufficient VG reserve: {0}")]
    InsufficientReserve(String),

    /// Origin LV mismatch
    #[error("Origin LV mismatch: {0}")]
    OriginMismatch(String),

    /// Thin pool health check failed
    #[error("Thin pool health check failed: {0}")]
    ThinPoolUnhealthy(String),
}

impl From<RollbackError> for SnapshotError {
    fn from(err: RollbackError) -> Self {
        SnapshotError::RollbackOrchestratorError(err.to_string())
    }
}

/// Result type for rollback operations
pub type RollbackResult<T> = Result<T, RollbackError>;
