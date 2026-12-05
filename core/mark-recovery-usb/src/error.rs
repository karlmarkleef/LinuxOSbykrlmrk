//! Error types for the Recovery USB generator.

use anyhow;
use mark_backup::error::BackupError;
use mark_recovery::error::RecoveryError;
use mark_rollback_orchestrator::error::RollbackError;
use mark_snapshot_manager::error::SnapshotError;
use mark_storage_backend::StorageError;
use thiserror::Error;

/// All errors that can occur in the Recovery USB generator.
#[derive(Debug, Error)]
pub enum RecoveryUsbError {
    /// Recovery crate error
    #[error("Recovery error: {0}")]
    Recovery(#[from] RecoveryError),

    /// Backup crate error
    #[error("Backup error: {0}")]
    Backup(#[from] BackupError),

    /// Snapshot Manager error
    #[error("Snapshot error: {0}")]
    Snapshot(#[from] SnapshotError),

    /// Rollback Orchestrator error
    #[error("Rollback error: {0}")]
    Rollback(#[from] RollbackError),

    /// Storage Backend error
    #[error("Storage error: {0}")]
    Storage(#[from] StorageError),

    /// IO error
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON error
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// TOML error
    #[error("TOML error: {0}")]
    Toml(#[from] toml::ser::Error),

    /// TOML deserialize error
    #[error("TOML deserialize error: {0}")]
    TomlDeserialize(#[from] toml::de::Error),

    /// UUID error
    #[error("UUID error: {0}")]
    Uuid(#[from] uuid::Error),

    /// Walkdir error
    #[error("Walkdir error: {0}")]
    Walkdir(#[from] walkdir::Error),

    /// Hex decode error
    #[error("Hex error: {0}")]
    Hex(#[from] hex::FromHexError),

    /// SHA2 error
    #[error("SHA2 error: {0}")]
    Sha2(String),

    /// Configuration error
    #[error("Configuration error: {0}")]
    Config(String),

    /// Invalid arguments
    #[error("Invalid arguments: {0}")]
    InvalidArguments(String),

    /// Image creation error
    #[error("Image creation error: {0}")]
    ImageCreation(String),

    /// Partition error
    #[error("Partition error: {0}")]
    Partition(String),

    /// Filesystem error
    #[error("Filesystem error: {0}")]
    Filesystem(String),

    /// Bootloader error
    #[error("Bootloader error: {0}")]
    Bootloader(String),

    /// Kernel error
    #[error("Kernel error: {0}")]
    Kernel(String),

    /// Population error
    #[error("Population error: {0}")]
    Population(String),

    /// Validation error
    #[error("Validation error: {0}")]
    Validation(String),

    /// ISO creation error
    #[error("ISO creation error: {0}")]
    IsoCreation(String),

    /// Command execution error
    #[error("Command execution error: {0}")]
    CommandExecution(String),

    /// Resource not found
    #[error("Resource not found: {0}")]
    NotFound(String),

    /// Permission denied
    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    /// Unsupported operation
    #[error("Unsupported operation: {0}")]
    Unsupported(String),

    /// Internal error
    #[error("Internal error: {0}")]
    Internal(String),

    /// Anyhow error (for context/wrap errors)
    #[error("Error: {0}")]
    Anyhow(#[from] anyhow::Error),
}

/// Result type for Recovery USB operations
pub type RecoveryUsbResult<T> = Result<T, RecoveryUsbError>;
