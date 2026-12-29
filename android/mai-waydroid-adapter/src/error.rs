//! Waydroid Adapter Error Types

use std::path::PathBuf;
use thiserror::Error;

/// Waydroid Adapter specific errors
#[derive(Error, Debug)]
pub enum WaydroidAdapterError {
    #[error("Waydroid not installed or not in PATH")]
    NotInstalled,

    #[error("Waydroid version incompatible: {0}")]
    IncompatibleVersion(String),

    #[error("Adapter not initialized")]
    NotInitialized,

    #[error("Waydroid session not running: {0}")]
    SessionNotRunning(String),

    #[error("Waydroid session failed to start: {0}")]
    SessionStartFailed(String),

    #[error("Waydroid session failed to stop: {0}")]
    SessionStopFailed(String),

    #[error("Command execution failed: {command} - {reason}")]
    CommandFailed { command: String, reason: String },

    #[error("Command timed out: {command} after {timeout_secs}s")]
    CommandTimeout { command: String, timeout_secs: u64 },

    #[error("APK installation failed: {0}")]
    InstallFailed(String),

    #[error("APK removal failed: {0}")]
    RemoveFailed(String),

    #[error("Application launch failed: {0}")]
    LaunchFailed(String),

    #[error("Application not found: {0}")]
    AppNotFound(String),

    #[error("Property not found: {0}")]
    PropNotFound(String),

    #[error("Property set failed: {0}")]
    PropSetFailed(String),

    #[error("Health check failed: {0}")]
    HealthCheckFailed(String),

    #[error("Unsupported Waydroid version: {detected}, minimum required: {minimum}")]
    UnsupportedVersion { detected: String, minimum: String },

    #[error("Version parse error: {0}")]
    VersionParseError(String),

    #[error("JSON parse error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("UTF-8 conversion error: {0}")]
    Utf8Error(#[from] std::string::FromUtf8Error),

    #[error("Path error: {path} - {reason}")]
    PathError { path: PathBuf, reason: String },

    #[error("Mock backend error: {0}")]
    MockError(String),

    #[error("Concurrent operation conflict: {0}")]
    ConcurrencyError(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Waydroid CLI contract is unverified: {0}")]
    ContractUnverified(String),

    #[error(
        "{operation} was requested but Waydroid did not provide a confirmable result: {detail}"
    )]
    OperationUnconfirmed { operation: String, detail: String },

    #[error("Android Package Manager error: {0}")]
    PackageManagerError(String),

    #[error("Binder not available: {0}")]
    BinderUnavailable(String),

    #[error("Graphics not available: {0}")]
    GraphicsUnavailable(String),
}

impl From<WaydroidAdapterError> for mai_core::MaiError {
    fn from(err: WaydroidAdapterError) -> Self {
        use mai_core::MaiError;
        match err {
            WaydroidAdapterError::NotInstalled => {
                MaiError::ResourceUnavailable("Waydroid not installed".to_string())
            }
            WaydroidAdapterError::IncompatibleVersion(msg) => {
                MaiError::ConfigError(format!("Waydroid version incompatible: {}", msg))
            }
            WaydroidAdapterError::NotInitialized => {
                MaiError::ResourceUnavailable("Waydroid adapter not initialized".to_string())
            }
            WaydroidAdapterError::SessionNotRunning(msg) => {
                MaiError::ResourceUnavailable(format!("Waydroid session not running: {}", msg))
            }
            WaydroidAdapterError::SessionStartFailed(msg) => {
                MaiError::ProcessLaunchFailed(format!("Waydroid session start failed: {}", msg))
            }
            WaydroidAdapterError::SessionStopFailed(msg) => {
                MaiError::ProcessStopFailed(format!("Waydroid session stop failed: {}", msg))
            }
            WaydroidAdapterError::CommandFailed { command, reason } => {
                MaiError::ResourceUnavailable(format!("Command '{}' failed: {}", command, reason))
            }
            WaydroidAdapterError::CommandTimeout {
                command,
                timeout_secs,
            } => MaiError::Timeout(format!(
                "Command '{}' timed out after {}s",
                command, timeout_secs
            )),
            WaydroidAdapterError::InstallFailed(msg) => {
                MaiError::ProcessLaunchFailed(format!("APK install failed: {}", msg))
            }
            WaydroidAdapterError::RemoveFailed(msg) => {
                MaiError::ProcessStopFailed(format!("APK remove failed: {}", msg))
            }
            WaydroidAdapterError::LaunchFailed(msg) => {
                MaiError::ProcessLaunchFailed(format!("App launch failed: {}", msg))
            }
            WaydroidAdapterError::AppNotFound(msg) => MaiError::AppNotFound(msg),
            WaydroidAdapterError::PropNotFound(msg) => {
                MaiError::ResourceUnavailable(format!("Property not found: {}", msg))
            }
            WaydroidAdapterError::PropSetFailed(msg) => {
                MaiError::ConfigError(format!("Property set failed: {}", msg))
            }
            WaydroidAdapterError::HealthCheckFailed(msg) => {
                MaiError::ResourceUnavailable(format!("Health check failed: {}", msg))
            }
            WaydroidAdapterError::UnsupportedVersion { detected, minimum } => {
                MaiError::ConfigError(format!(
                    "Unsupported Waydroid version: {} (minimum: {})",
                    detected, minimum
                ))
            }
            WaydroidAdapterError::VersionParseError(msg) => {
                MaiError::ConfigError(format!("Version parse error: {}", msg))
            }
            WaydroidAdapterError::JsonError(e) => MaiError::SerializationError(e),
            WaydroidAdapterError::IoError(e) => MaiError::IpcError(e),
            WaydroidAdapterError::Utf8Error(e) => MaiError::SerializationError(
                serde_json::Error::io(std::io::Error::other(e.to_string())),
            ),
            WaydroidAdapterError::PathError { path, reason } => {
                MaiError::ConfigError(format!("Path error {}: {}", path.display(), reason))
            }
            WaydroidAdapterError::MockError(msg) => {
                MaiError::ResourceUnavailable(format!("Mock error: {}", msg))
            }
            WaydroidAdapterError::ConcurrencyError(msg) => {
                MaiError::ResourceUnavailable(format!("Concurrency error: {}", msg))
            }
            WaydroidAdapterError::InvalidArgument(msg) => MaiError::ConfigError(msg),
            WaydroidAdapterError::ContractUnverified(msg) => MaiError::ResourceUnavailable(msg),
            WaydroidAdapterError::OperationUnconfirmed { operation, detail } => {
                MaiError::ResourceUnavailable(format!("{operation}: {detail}"))
            }
            WaydroidAdapterError::PackageManagerError(msg) => {
                MaiError::ProcessLaunchFailed(format!("Package manager error: {}", msg))
            }
            WaydroidAdapterError::BinderUnavailable(msg) => {
                MaiError::ResourceUnavailable(format!("Binder unavailable: {}", msg))
            }
            WaydroidAdapterError::GraphicsUnavailable(msg) => {
                MaiError::ResourceUnavailable(format!("Graphics unavailable: {}", msg))
            }
        }
    }
}

/// Result type alias
pub type WaydroidResult<T> = Result<T, WaydroidAdapterError>;
