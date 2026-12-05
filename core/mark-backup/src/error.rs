//! Error types for the Backup subsystem.

use mark_recovery::error::RecoveryError;
use mark_snapshot_manager::SnapshotError;
use mark_system_backend;
use thiserror::Error;

/// All errors that can occur in the Backup subsystem.
#[derive(Debug, Error)]
pub enum BackupError {
    /// Snapshot Manager error
    #[error("Snapshot error: {0}")]
    Snapshot(#[from] SnapshotError),

    /// Recovery environment error
    #[error("Recovery error: {0}")]
    Recovery(#[from] RecoveryError),

    /// System backend error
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

    /// Repository not found
    #[error("Repository not found: {0}")]
    RepositoryNotFound(String),

    /// Repository identity mismatch
    #[error("Repository identity mismatch: expected {expected}, found {found}")]
    RepositoryIdentityMismatch { expected: String, found: String },

    /// Repository unavailable
    #[error("Repository unavailable: {0}")]
    RepositoryUnavailable(String),

    /// Invalid repository (corrupted or not a restic repo)
    #[error("Invalid repository: {0}")]
    InvalidRepository(String),

    /// Invalid password or credentials
    #[error("Invalid credentials: {0}")]
    InvalidCredentials(String),

    /// Credential storage error (keyring, etc.)
    #[error("Credential storage error: {0}")]
    CredentialStorage(String),

    /// Backup source error
    #[error("Backup source error: {0}")]
    SourceError(String),

    /// Backup source unavailable
    #[error("Backup source unavailable: {0}")]
    SourceUnavailable(String),

    /// MAI checkpoint required but unavailable
    #[error("MAI checkpoint required but unavailable")]
    MaiCheckpointRequired,

    /// MAI data separation not configured
    #[error("MAI data separation not configured: {0}")]
    MaiDataNotSeparated(String),

    /// Restore target error
    #[error("Restore target error: {0}")]
    RestoreTargetError(String),

    /// Restore target already exists and not empty
    #[error("Restore target not empty: {0}")]
    RestoreTargetNotEmpty(String),

    /// Restic command execution error
    #[error("Restic execution error: {0}")]
    ResticExecution(String),

    /// Restic command not found
    #[error("Restic executable not found: {0}")]
    ResticNotFound(String),

    /// Restic command timeout
    #[error("Restic command timed out: {0}")]
    ResticTimeout(String),

    /// Retention policy error
    #[error("Retention policy error: {0}")]
    RetentionError(String),

    /// Validation failed
    #[error("Validation failed: {0}")]
    ValidationFailed(String),

    /// Operation timeout
    #[error("Operation timed out: {0}")]
    Timeout(String),

    /// Operation cancelled
    #[error("Operation cancelled: {0}")]
    Cancelled(String),

    /// JSON error
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// UUID error
    #[error("UUID error: {0}")]
    Uuid(#[from] uuid::Error),

    /// Anyhow error
    #[error("Error: {0}")]
    Anyhow(#[from] anyhow::Error),

    /// Internal error
    #[error("Internal error: {0}")]
    Internal(String),
}

/// Result type for Backup operations
pub type BackupResult<T> = Result<T, BackupError>;
