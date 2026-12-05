//! MAI (Mark Android Integration) checkpoint integration.

use super::types::*;
use crate::error::*;
use chrono::{DateTime, Utc};
use mark_system_backend::run_command;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// MAI Checkpoint Status
// ---------------------------------------------------------------------------

/// Status of an MAI checkpoint operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaiCheckpointStatus {
    /// Checkpoint not requested.
    NotRequested,
    /// Checkpoint in progress.
    InProgress,
    /// Checkpoint completed successfully.
    Completed,
    /// Checkpoint failed.
    Failed,
    /// Checkpoint not supported in current environment.
    Unsupported,
}

/// MAI checkpoint result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaiCheckpointResult {
    pub checkpoint_id: String,
    pub status: MaiCheckpointStatus,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub size_bytes: u64,
    pub error_message: Option<String>,
}

/// MAI checkpoint request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaiCheckpointRequest {
    pub checkpoint_id: String,
    pub description: Option<String>,
    pub include_user_data: bool,
    pub include_app_data: bool,
    pub dry_run: bool,
}

// ---------------------------------------------------------------------------
// MAI Checkpoint Interface
// ---------------------------------------------------------------------------

/// Trait for MAI checkpoint providers.
#[async_trait::async_trait]
pub trait MaiCheckpointProvider: Send + Sync {
    /// Create a checkpoint of MAI data.
    async fn create_checkpoint(
        &self,
        request: MaiCheckpointRequest,
    ) -> Result<MaiCheckpointResult, SnapshotError>;

    /// Restore from a checkpoint.
    async fn restore_checkpoint(&self, checkpoint_id: &str) -> Result<(), SnapshotError>;

    /// List available checkpoints.
    async fn list_checkpoints(&self) -> Result<Vec<MaiCheckpointResult>, SnapshotError>;

    /// Delete a checkpoint.
    async fn delete_checkpoint(&self, checkpoint_id: &str) -> Result<(), SnapshotError>;

    /// Check if provider is available.
    fn is_available(&self) -> bool;
}

/// Default MAI checkpoint provider (stub for now).
pub struct DefaultMaiProvider;

impl DefaultMaiProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for DefaultMaiProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl MaiCheckpointProvider for DefaultMaiProvider {
    async fn create_checkpoint(
        &self,
        _request: MaiCheckpointRequest,
    ) -> Result<MaiCheckpointResult, SnapshotError> {
        Err(SnapshotError::MaiCheckpointUnavailable)
    }

    async fn restore_checkpoint(&self, _checkpoint_id: &str) -> Result<(), SnapshotError> {
        Err(SnapshotError::MaiCheckpointUnavailable)
    }

    async fn list_checkpoints(&self) -> Result<Vec<MaiCheckpointResult>, SnapshotError> {
        Ok(Vec::new())
    }

    async fn delete_checkpoint(&self, _checkpoint_id: &str) -> Result<(), SnapshotError> {
        Err(SnapshotError::MaiCheckpointUnavailable)
    }

    fn is_available(&self) -> bool {
        false
    }
}

/// MAI checkpoint manager.
pub struct MaiCheckpointManager {
    provider: Box<dyn MaiCheckpointProvider>,
}

impl MaiCheckpointManager {
    pub fn new(provider: Box<dyn MaiCheckpointProvider>) -> Self {
        Self { provider }
    }

    pub fn with_default_provider() -> Self {
        Self::new(Box::new(DefaultMaiProvider::new()))
    }

    /// Request a checkpoint before snapshot creation.
    pub async fn request_checkpoint(
        &self,
        snapshot_id: SnapshotId,
    ) -> Result<Option<MaiCheckpointResult>, SnapshotError> {
        if !self.provider.is_available() {
            return Ok(None);
        }

        let request = MaiCheckpointRequest {
            checkpoint_id: format!("mai-checkpoint-{}", snapshot_id),
            description: Some(format!("MAI checkpoint for snapshot {}", snapshot_id)),
            include_user_data: true,
            include_app_data: true,
            dry_run: false,
        };

        match self.provider.create_checkpoint(request).await {
            Ok(result) => Ok(Some(result)),
            Err(SnapshotError::MaiCheckpointUnavailable) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Restore MAI data from checkpoint.
    pub async fn restore_from_checkpoint(&self, checkpoint_id: &str) -> Result<(), SnapshotError> {
        self.provider.restore_checkpoint(checkpoint_id).await
    }

    /// List available checkpoints.
    pub async fn list_checkpoints(&self) -> Result<Vec<MaiCheckpointResult>, SnapshotError> {
        self.provider.list_checkpoints().await
    }
}

/// Request an MAI checkpoint for a snapshot.
pub async fn request_mai_checkpoint(
    snapshot_id: SnapshotId,
) -> Result<Option<MaiCheckpointResult>, SnapshotError> {
    let manager = MaiCheckpointManager::with_default_provider();
    manager.request_checkpoint(snapshot_id).await
}

/// MAI checkpoint status for snapshot metadata.
impl MaiCheckpointStatus {
    pub fn is_complete(&self) -> bool {
        matches!(self, MaiCheckpointStatus::Completed)
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, MaiCheckpointStatus::Failed)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            MaiCheckpointStatus::NotRequested => "not requested",
            MaiCheckpointStatus::InProgress => "in progress",
            MaiCheckpointStatus::Completed => "completed",
            MaiCheckpointStatus::Failed => "failed",
            MaiCheckpointStatus::Unsupported => "unsupported",
        }
    }
}

// ---------------------------------------------------------------------------
// MAI Data Separation
// ---------------------------------------------------------------------------

/// Verify MAI data separation is properly configured.
pub fn verify_mai_separation() -> Result<bool, SnapshotError> {
    // Check that MAI data LV exists and is separate from root
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_name",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_MAI_DATA_CONST),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    // Check it's a thick LV, not thin
    let output = run_command(
        "lvs",
        &[
            "--noheadings",
            "-o",
            "lv_attr",
            "--select",
            &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_MAI_DATA_CONST),
        ],
    )?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    let attr = output.1.trim();
    // Thick LV attr starts with 'l' or similar, thin starts with 'V'
    let is_thick = !attr.starts_with('V');

    Ok(is_thick)
}

/// Get MAI data LV path.
pub fn mai_data_lv_path() -> String {
    format!("/dev/{}/{}", VG_NAME_CONST, LV_MAI_DATA_CONST)
}

/// Check if MAI data LV exists and is mounted.
pub fn is_mai_data_mounted() -> bool {
    let output = run_command(
        "findmnt",
        &["--noheadings", "--source", &mai_data_lv_path()],
    )
    .unwrap_or_else(|_| (1, String::new(), String::new()));

    output.0 == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mai_checkpoint_status() {
        assert!(MaiCheckpointStatus::Completed.is_complete());
        assert!(MaiCheckpointStatus::Failed.is_failed());
        assert!(!MaiCheckpointStatus::InProgress.is_complete());
    }

    #[test]
    fn test_mai_checkpoint_request_default() {
        let req = MaiCheckpointRequest {
            checkpoint_id: "test".to_string(),
            description: None,
            include_user_data: true,
            include_app_data: true,
            dry_run: false,
        };
        assert!(req.include_user_data);
        assert!(req.include_app_data);
    }
}
