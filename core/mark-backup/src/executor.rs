//! Backup execution orchestration.

use crate::config::{BackupConfig, BackupSettings};
use crate::credentials::{CompositeCredentialProvider, CredentialProvider};
use crate::error::{BackupError, BackupResult as ErrorBackupResult};
use crate::output::OutputHandler;
use crate::repository::{RepositoryManager, RetentionPolicy};
use crate::retention::RetentionManager;
use crate::sources::SourceValidator;
use async_process::Command;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;
use uuid::Uuid;

/// Backup result summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResultSummary {
    pub success: bool,
    pub backup_type: String,
    pub timestamp: String,
    pub duration_seconds: u64,
    pub repository: String,
    pub snapshot_id: Option<String>,
    pub files_new: u64,
    pub files_changed: u64,
    pub files_unmodified: u64,
    pub dirs_new: u64,
    pub dirs_changed: u64,
    pub dirs_unmodified: u64,
    pub data_added: u64,
    pub data_added_packed: u64,
    pub total_files_processed: u64,
    pub total_bytes_processed: u64,
    pub retention_applied: bool,
    pub pruned_bytes: Option<u64>,
    pub error: Option<String>,
}

/// Restore result summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreResult {
    pub success: bool,
    pub snapshot_id: String,
    pub target: String,
    pub timestamp: String,
    pub duration_seconds: u64,
    pub files_restored: u64,
    pub bytes_restored: u64,
    pub error: Option<String>,
}

/// Verification result summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationResult {
    pub success: bool,
    pub timestamp: String,
    pub duration_seconds: u64,
    pub repository: String,
    pub read_data: bool,
    pub errors: Vec<String>,
    pub error: Option<String>,
}

/// Backup executor.
pub struct BackupExecutor {
    pub config: BackupConfig,
    pub credentials: CompositeCredentialProvider,
    pub repository: RepositoryManager,
    pub sources: SourceValidator,
    pub retention: RetentionManager,
}

impl BackupExecutor {
    pub fn new(config: BackupConfig) -> Self {
        let credentials = CompositeCredentialProvider::default();
        let repository = RepositoryManager::new(config.clone());
        let sources = SourceValidator::new(config.clone());
        let retention = RetentionManager::new(config.retention.clone(), repository.clone());

        Self {
            config,
            credentials,
            repository,
            sources,
            retention,
        }
    }

    pub fn with_credentials(
        config: BackupConfig,
        credentials: CompositeCredentialProvider,
    ) -> Self {
        let repository = RepositoryManager::with_credentials(config.clone(), credentials.clone());
        let sources = SourceValidator::new(config.clone());
        let retention = RetentionManager::new(config.retention.clone(), repository.clone());

        Self {
            config,
            credentials,
            repository,
            sources,
            retention,
        }
    }

    /// Execute a backup operation.
    pub async fn backup(
        &self,
        backup_type: &str,
        output: &OutputHandler,
    ) -> ErrorBackupResult<BackupResultSummary> {
        let start = Instant::now();
        let timestamp = Utc::now().to_rfc3339();

        output.message(&format!("Starting {} backup...", backup_type));

        // Verify repository accessibility
        if !self.repository.is_accessible().await {
            return Ok(BackupResultSummary {
                success: false,
                backup_type: backup_type.to_string(),
                timestamp,
                duration_seconds: 0,
                repository: self.config.backup.repository.clone(),
                snapshot_id: None,
                files_new: 0,
                files_changed: 0,
                files_unmodified: 0,
                dirs_new: 0,
                dirs_changed: 0,
                dirs_unmodified: 0,
                data_added: 0,
                data_added_packed: 0,
                total_files_processed: 0,
                total_bytes_processed: 0,
                retention_applied: false,
                pruned_bytes: None,
                error: Some("Repository not accessible".to_string()),
            });
        }

        // Verify repository identity
        if let Err(e) = self.repository.verify_identity(output).await {
            return Ok(BackupResultSummary {
                success: false,
                backup_type: backup_type.to_string(),
                timestamp,
                duration_seconds: start.elapsed().as_secs(),
                repository: self.config.backup.repository.clone(),
                snapshot_id: None,
                files_new: 0,
                files_changed: 0,
                files_unmodified: 0,
                dirs_new: 0,
                dirs_changed: 0,
                dirs_unmodified: 0,
                data_added: 0,
                data_added_packed: 0,
                total_files_processed: 0,
                total_bytes_processed: 0,
                retention_applied: false,
                pruned_bytes: None,
                error: Some(e.to_string()),
            });
        }

        // Validate sources
        let sources = match self.sources.discover_sources(output) {
            Ok(s) => s,
            Err(e) => {
                return Ok(BackupResultSummary {
                    success: false,
                    backup_type: backup_type.to_string(),
                    timestamp,
                    duration_seconds: start.elapsed().as_secs(),
                    repository: self.config.backup.repository.clone(),
                    snapshot_id: None,
                    files_new: 0,
                    files_changed: 0,
                    files_unmodified: 0,
                    dirs_new: 0,
                    dirs_changed: 0,
                    dirs_unmodified: 0,
                    data_added: 0,
                    data_added_packed: 0,
                    total_files_processed: 0,
                    total_bytes_processed: 0,
                    retention_applied: false,
                    pruned_bytes: None,
                    error: Some(e.to_string()),
                });
            }
        };

        // Write exclude file
        if let Err(e) = self.sources.write_exclude_file(output) {
            output.warning(&format!("Failed to write exclude file: {}", e));
        }

        // Request MAI checkpoint if MAI data is in sources
        let mai_checkpoint = self.request_mai_checkpoint(output).await;

        // Build restic backup command
        let password = self.credentials.get_password(&self.config)?;
        let mut cmd = self.repository.restic_cmd(&password);
        cmd.arg("backup");

        // Add tags
        for tag in self.config.tags_for_type(backup_type) {
            cmd.arg("--tag").arg(&tag);
        }

        // Add MAI checkpoint tag if available
        if let Some(ref checkpoint) = mai_checkpoint {
            cmd.arg("--tag")
                .arg(format!("mai-checkpoint-{}", checkpoint.checkpoint_id));
        }

        // Add compression
        cmd.arg("--compression")
            .arg(&self.config.backup.compression);

        // Add exclude file
        cmd.arg("--exclude-file")
            .arg(&self.config.backup.exclude_file);

        // Add paths
        for path in self.config.backup_paths() {
            cmd.arg(&path);
        }

        // Dry run?
        if self.config.backup.dry_run {
            cmd.arg("--dry-run");
        }

        output.message(&format!("Running restic backup for {}...", backup_type));

        // Execute backup
        let backup_start = Instant::now();
        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic backup: {}", e))
        })?;

        let backup_duration = backup_start.elapsed().as_secs();

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Ok(BackupResultSummary {
                success: false,
                backup_type: backup_type.to_string(),
                timestamp,
                duration_seconds: start.elapsed().as_secs(),
                repository: self.config.backup.repository.clone(),
                snapshot_id: None,
                files_new: 0,
                files_changed: 0,
                files_unmodified: 0,
                dirs_new: 0,
                dirs_changed: 0,
                dirs_unmodified: 0,
                data_added: 0,
                data_added_packed: 0,
                total_files_processed: 0,
                total_bytes_processed: 0,
                retention_applied: false,
                pruned_bytes: None,
                error: Some(format!("restic backup failed: {}", stderr)),
            });
        }

        // Parse backup output for statistics
        let stdout = String::from_utf8_lossy(&output_result.stdout);
        let stats = self.parse_backup_stats(&stdout);

        // Get snapshot ID from the latest backup
        let snapshot_id = self.get_latest_snapshot_id().await.ok();

        // Verify backup if configured
        if self.config.verification.read_data && !self.config.backup.dry_run {
            output.message("Verifying backup (read-data)...");
            if let Err(e) = self.repository.check(output, true).await {
                output.warning(&format!("Post-backup verification failed: {}", e));
            }
        }

        // Apply retention policy
        let mut retention_applied = false;
        let mut pruned_bytes = None;

        if !self.config.backup.dry_run {
            output.message("Applying retention policy...");
            let retention_policy: RetentionPolicy = (&self.config.retention).into();
            match self
                .repository
                .forget(output, &retention_policy, false)
                .await
            {
                Ok(_removed) => {
                    retention_applied = true;
                    // Get prune stats if available
                    if self.config.retention.prune {
                        if let Err(e) = self.repository.prune(output).await {
                            output.warning(&format!("Prune failed: {}", e));
                        }
                    }
                }
                Err(e) => {
                    output.warning(&format!("Retention failed: {}", e));
                }
            }
        }

        output.message(&format!(
            "{} backup completed in {}s",
            backup_type,
            start.elapsed().as_secs()
        ));

        Ok(BackupResultSummary {
            success: true,
            backup_type: backup_type.to_string(),
            timestamp,
            duration_seconds: start.elapsed().as_secs(),
            repository: self.config.backup.repository.clone(),
            snapshot_id,
            files_new: stats.files_new,
            files_changed: stats.files_changed,
            files_unmodified: stats.files_unmodified,
            dirs_new: stats.dirs_new,
            dirs_changed: stats.dirs_changed,
            dirs_unmodified: stats.dirs_unmodified,
            data_added: stats.data_added,
            data_added_packed: stats.data_added_packed,
            total_files_processed: stats.total_files_processed,
            total_bytes_processed: stats.total_bytes_processed,
            retention_applied,
            pruned_bytes,
            error: None,
        })
    }

    /// Execute a restore operation.
    pub async fn restore(
        &self,
        snapshot_id: &str,
        target: &str,
        include_paths: Option<Vec<String>>,
        output: &OutputHandler,
    ) -> ErrorBackupResult<RestoreResult> {
        let start = Instant::now();
        let timestamp = Utc::now().to_rfc3339();

        output.message(&format!(
            "Restoring snapshot {} to {}...",
            snapshot_id, target
        ));

        // Validate target directory
        let target_path = Path::new(target);
        if target_path.exists() {
            let entries = std::fs::read_dir(target_path).map_err(|e| {
                BackupError::RestoreTargetError(format!("Cannot read target directory: {}", e))
            })?;

            if entries.count() > 0 {
                return Ok(RestoreResult {
                    success: false,
                    snapshot_id: snapshot_id.to_string(),
                    target: target.to_string(),
                    timestamp,
                    duration_seconds: 0,
                    files_restored: 0,
                    bytes_restored: 0,
                    error: Some("Restore target directory not empty".to_string()),
                });
            }
        } else {
            std::fs::create_dir_all(target_path).map_err(|e| {
                BackupError::RestoreTargetError(format!("Failed to create target directory: {}", e))
            })?;
        }

        // Build restic restore command
        let password = self.credentials.get_password(&self.config)?;
        let mut cmd = self.repository.restic_cmd(&password);
        cmd.arg("restore").arg(snapshot_id);
        cmd.arg("--target").arg(target);

        // Add include paths if specified
        if let Some(paths) = include_paths {
            for path in paths {
                cmd.arg("--include").arg(&path);
            }
        }

        // Execute restore
        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic restore: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Ok(RestoreResult {
                success: false,
                snapshot_id: snapshot_id.to_string(),
                target: target.to_string(),
                timestamp,
                duration_seconds: start.elapsed().as_secs(),
                files_restored: 0,
                bytes_restored: 0,
                error: Some(format!("restic restore failed: {}", stderr)),
            });
        }

        // Parse restore statistics
        let stdout = String::from_utf8_lossy(&output_result.stdout);
        let (files_restored, bytes_restored) = self.parse_restore_stats(&stdout);

        output.message(&format!(
            "Restore completed in {}s",
            start.elapsed().as_secs()
        ));

        Ok(RestoreResult {
            success: true,
            snapshot_id: snapshot_id.to_string(),
            target: target.to_string(),
            timestamp,
            duration_seconds: start.elapsed().as_secs(),
            files_restored,
            bytes_restored,
            error: None,
        })
    }

    /// Verify repository integrity.
    pub async fn verify(
        &self,
        output: &OutputHandler,
        read_data: bool,
    ) -> ErrorBackupResult<VerificationResult> {
        let start = Instant::now();
        let timestamp = Utc::now().to_rfc3339();

        output.message("Verifying repository...");

        // Verify identity first
        if let Err(e) = self.repository.verify_identity(output).await {
            return Ok(VerificationResult {
                success: false,
                timestamp,
                duration_seconds: start.elapsed().as_secs(),
                repository: self.config.backup.repository.clone(),
                read_data,
                errors: vec![],
                error: Some(e.to_string()),
            });
        }

        // Run check
        let mut errors = Vec::new();
        if let Err(e) = self.repository.check(output, read_data).await {
            errors.push(e.to_string());
        }

        let error_msg = if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        };
        Ok(VerificationResult {
            success: errors.is_empty(),
            timestamp,
            duration_seconds: start.elapsed().as_secs(),
            repository: self.config.backup.repository.clone(),
            read_data,
            errors,
            error: error_msg,
        })
    }

    /// List available snapshots.
    pub async fn list_snapshots(
        &self,
        output: &OutputHandler,
    ) -> ErrorBackupResult<Vec<crate::repository::SnapshotInfo>> {
        self.repository.list_snapshots(output).await
    }

    /// Get latest snapshot ID.
    async fn get_latest_snapshot_id(&self) -> ErrorBackupResult<String> {
        let snapshots = self
            .repository
            .list_snapshots(&crate::output::OutputHandler::new(
                crate::output::OutputFormat::Json,
            ))
            .await?;
        snapshots
            .first()
            .map(|s| s.id.clone())
            .ok_or_else(|| BackupError::ResticExecution("No snapshots found".to_string()))
    }

    /// Request MAI checkpoint before backup.
    async fn request_mai_checkpoint(
        &self,
        output: &OutputHandler,
    ) -> Option<mark_snapshot_manager::mai_integration::MaiCheckpointResult> {
        use mark_snapshot_manager::mai_integration::request_mai_checkpoint;
        use mark_snapshot_manager::types::SnapshotId;

        let snapshot_id = SnapshotId(Uuid::new_v4());

        match request_mai_checkpoint(snapshot_id).await {
            Ok(Some(result)) => {
                output.message(&format!("MAI checkpoint created: {}", result.checkpoint_id));
                Some(result)
            }
            Ok(None) => {
                output.message("MAI checkpoint not available (provider not ready)");
                None
            }
            Err(e) => {
                output.warning(&format!("MAI checkpoint failed: {}", e));
                None
            }
        }
    }

    /// Parse restic backup statistics from stdout.
    fn parse_backup_stats(&self, stdout: &str) -> BackupStats {
        // Default stats
        let mut stats = BackupStats::default();

        // Try to parse JSON summary from restic output
        for line in stdout.lines() {
            if line.trim().starts_with('{') {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    stats.files_new = json.get("files_new").and_then(|v| v.as_u64()).unwrap_or(0);
                    stats.files_changed = json
                        .get("files_changed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    stats.files_unmodified = json
                        .get("files_unmodified")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    stats.dirs_new = json.get("dirs_new").and_then(|v| v.as_u64()).unwrap_or(0);
                    stats.dirs_changed = json
                        .get("dirs_changed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    stats.dirs_unmodified = json
                        .get("dirs_unmodified")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    stats.data_added = json.get("data_added").and_then(|v| v.as_u64()).unwrap_or(0);
                    stats.data_added_packed = json
                        .get("data_added_packed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    stats.total_files_processed = json
                        .get("total_files_processed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    stats.total_bytes_processed = json
                        .get("total_bytes_processed")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    break;
                }
            }
        }

        stats
    }

    /// Parse restic restore statistics from stdout.
    fn parse_restore_stats(&self, stdout: &str) -> (u64, u64) {
        let mut files = 0u64;
        let mut bytes = 0u64;

        for line in stdout.lines() {
            if line.trim().starts_with('{') {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                    files = json
                        .get("files_restored")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    bytes = json
                        .get("bytes_restored")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    break;
                }
            }
        }

        (files, bytes)
    }
}

/// Internal backup statistics.
#[derive(Debug, Default)]
struct BackupStats {
    files_new: u64,
    files_changed: u64,
    files_unmodified: u64,
    dirs_new: u64,
    dirs_changed: u64,
    dirs_unmodified: u64,
    data_added: u64,
    data_added_packed: u64,
    total_files_processed: u64,
    total_bytes_processed: u64,
}
