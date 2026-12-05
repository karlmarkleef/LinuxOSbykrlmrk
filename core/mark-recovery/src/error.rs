//! Error types for the Recovery environment.

use mark_rollback_orchestrator::RollbackError;
use mark_snapshot_manager::SnapshotError;
use mark_storage_backend::StorageError;
use thiserror::Error;

/// All errors that can occur in the Recovery environment.
#[derive(Debug, Error)]
pub enum RecoveryError {
    /// Snapshot Manager error
    #[error("Snapshot error: {0}")]
    Snapshot(#[from] SnapshotError),

    /// Rollback Orchestrator error
    #[error("Rollback error: {0}")]
    Rollback(#[from] RollbackError),

    /// Storage Backend error
    #[error("Storage error: {0}")]
    Storage(#[from] StorageError),

    /// System backend error (IO)
    #[error("System error: {0}")]
    System(#[from] std::io::Error),

    /// Configuration error
    #[error("Configuration error: {0}")]
    Config(String),

    /// Invalid arguments
    #[error("Invalid arguments: {0}")]
    InvalidArguments(String),

    /// Authorization failed
    #[error("Authorization failed: {0}")]
    AuthorizationFailed(String),

    /// Snapshot not found
    #[error("Snapshot not found: {0}")]
    SnapshotNotFound(String),

    /// Validation failed
    #[error("Validation failed: {0}")]
    ValidationFailed(String),

    /// Execution failed
    #[error("Execution failed: {0}")]
    ExecutionFailed(String),

    /// Operation timeout
    #[error("Operation timed out: {0}")]
    Timeout(String),

    /// Operation cancelled
    #[error("Operation cancelled: {0}")]
    Cancelled(String),

    /// Recovery needed
    #[error("Recovery needed: {0}")]
    RecoveryNeeded(String),

    /// JSON error
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// UUID error
    #[error("UUID error: {0}")]
    Uuid(#[from] uuid::Error),

    /// Anyhow error (for config loading, etc.)
    #[error("Error: {0}")]
    Anyhow(#[from] anyhow::Error),

    /// Internal error
    #[error("Internal error: {0}")]
    Internal(String),
}

/// Result type for Recovery operations
pub type RecoveryResult<T> = Result<T, RecoveryError>;
