//! Repository management for the Backup subsystem.

use crate::config::BackupConfig;
use crate::credentials::CompositeCredentialProvider;
use crate::error::{BackupError, BackupResult};
use crate::output::OutputHandler;
use async_process::Command;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Repository information from `restic cat config`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryConfig {
    pub version: u32,
    pub id: String,
    pub chunker_polynomial: String,
}

/// Repository statistics from `restic stats`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryStats {
    pub total_size: u64,
    pub total_file_count: u64,
    pub total_blob_count: u64,
}

/// Snapshot information from `restic snapshots --json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub time: String,
    pub parent: Option<String>,
    pub tree: String,
    pub paths: Vec<String>,
    pub hostname: String,
    pub username: String,
    pub uid: u32,
    pub gid: u32,
    pub id: String,
    pub short_id: String,
    pub tags: Vec<String>,
}

/// Repository manager.
#[derive(Clone)]
pub struct RepositoryManager {
    pub config: BackupConfig,
    pub credentials: CompositeCredentialProvider,
}

impl RepositoryManager {
    pub fn new(config: BackupConfig) -> Self {
        Self {
            config,
            credentials: CompositeCredentialProvider::default(),
        }
    }

    pub fn with_credentials(
        config: BackupConfig,
        credentials: CompositeCredentialProvider,
    ) -> Self {
        Self {
            config,
            credentials,
        }
    }

    /// Get the restic repository URL/path.
    pub fn repo_url(&self) -> &str {
        &self.config.backup.repository
    }

    /// Get the restic password.
    fn get_password(&self) -> BackupResult<String> {
        self.credentials.get_password(&self.config)
    }

    /// Build base restic command with common arguments.
    pub fn restic_cmd(&self, password: &str) -> Command {
        let mut cmd = Command::new(&self.config.tools.restic);
        cmd.arg("--repo").arg(self.repo_url());
        cmd.env("RESTIC_PASSWORD", password);
        cmd
    }

    /// Initialize a new repository.
    pub async fn init(&self, output: &OutputHandler) -> BackupResult<RepositoryConfig> {
        output.message(&format!("Initializing repository at {}", self.repo_url()));

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("init");

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic init: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic init failed: {}",
                stderr
            )));
        }

        output.message("Repository initialized successfully");
        self.get_config().await
    }

    /// Get repository configuration.
    pub async fn get_config(&self) -> BackupResult<RepositoryConfig> {
        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("cat").arg("config");

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic cat config: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::InvalidRepository(format!(
                "restic cat config failed: {}",
                stderr
            )));
        }

        let stdout = String::from_utf8_lossy(&output_result.stdout);
        let config: RepositoryConfig = serde_json::from_str(&stdout).map_err(|e| {
            BackupError::InvalidRepository(format!("Failed to parse repository config: {}", e))
        })?;

        Ok(config)
    }

    /// Verify repository identity.
    pub async fn verify_identity(&self, output: &OutputHandler) -> BackupResult<()> {
        if !self.config.repository.verify_identity {
            output.message("Repository identity verification disabled");
            return Ok(());
        }

        if self.config.repository.expected_id.is_empty() {
            output.warning("No expected repository ID configured, skipping identity verification");
            return Ok(());
        }

        let config = self.get_config().await?;

        if config.id != self.config.repository.expected_id {
            output.error(&format!(
                "Repository identity mismatch! Expected: {}, Found: {}",
                self.config.repository.expected_id, config.id
            ));
            return Err(BackupError::RepositoryIdentityMismatch {
                expected: self.config.repository.expected_id.clone(),
                found: config.id,
            });
        }

        output.message(&format!("Repository identity verified: {}", config.id));
        Ok(())
    }

    /// Check repository integrity.
    pub async fn check(&self, output: &OutputHandler, read_data: bool) -> BackupResult<()> {
        output.message(&format!(
            "Checking repository integrity (read_data={})...",
            read_data
        ));

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("check");

        if read_data {
            cmd.arg("--read-data");
        }

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic check: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic check failed: {}",
                stderr
            )));
        }

        output.message("Repository check passed");
        Ok(())
    }

    /// Get repository statistics.
    pub async fn stats(
        &self,
        output: &OutputHandler,
        mode: Option<&str>,
    ) -> BackupResult<RepositoryStats> {
        output.message("Getting repository statistics...");

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("stats").arg("--json");

        if let Some(mode) = mode {
            cmd.arg("--mode").arg(mode);
        }

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic stats: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic stats failed: {}",
                stderr
            )));
        }

        let stdout = String::from_utf8_lossy(&output_result.stdout);
        let stats: RepositoryStats = serde_json::from_str(&stdout)
            .map_err(|e| BackupError::ResticExecution(format!("Failed to parse stats: {}", e)))?;

        Ok(stats)
    }

    /// List snapshots.
    pub async fn list_snapshots(&self, output: &OutputHandler) -> BackupResult<Vec<SnapshotInfo>> {
        output.message("Listing snapshots...");

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("snapshots").arg("--json");

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic snapshots: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic snapshots failed: {}",
                stderr
            )));
        }

        let stdout = String::from_utf8_lossy(&output_result.stdout);
        let snapshots: Vec<SnapshotInfo> = serde_json::from_str(&stdout).map_err(|e| {
            BackupError::ResticExecution(format!("Failed to parse snapshots: {}", e))
        })?;

        Ok(snapshots)
    }

    /// Forget snapshots according to retention policy (dry-run by default).
    pub async fn forget(
        &self,
        output: &OutputHandler,
        retention: &RetentionPolicy,
        dry_run: bool,
    ) -> BackupResult<Vec<String>> {
        output.message(&format!(
            "Applying retention policy (dry_run={})...",
            dry_run
        ));

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("forget");

        // Add retention flags
        if retention.keep_daily > 0 {
            cmd.arg("--keep-daily")
                .arg(retention.keep_daily.to_string());
        }
        if retention.keep_weekly > 0 {
            cmd.arg("--keep-weekly")
                .arg(retention.keep_weekly.to_string());
        }
        if retention.keep_monthly > 0 {
            cmd.arg("--keep-monthly")
                .arg(retention.keep_monthly.to_string());
        }
        if retention.keep_yearly > 0 {
            cmd.arg("--keep-yearly")
                .arg(retention.keep_yearly.to_string());
        }

        // Add protected tags
        for tag in &retention.protected_tags {
            cmd.arg("--keep-tag").arg(tag);
        }

        if retention.prune {
            cmd.arg("--prune");
        }

        if dry_run {
            cmd.arg("--dry-run");
        }

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic forget: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::RetentionError(format!(
                "restic forget failed: {}",
                stderr
            )));
        }

        let stdout = String::from_utf8_lossy(&output_result.stdout);
        let removed_snapshots: Vec<String> = stdout
            .lines()
            .filter(|l| l.contains("remove") || l.contains("delet"))
            .map(|l| l.trim().to_string())
            .collect();

        output.message(&format!(
            "Retention applied, {} snapshots would be removed",
            removed_snapshots.len()
        ));
        Ok(removed_snapshots)
    }

    /// Prune repository (remove unreferenced data).
    pub async fn prune(&self, output: &OutputHandler) -> BackupResult<()> {
        output.message("Pruning repository...");

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("prune");

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic prune: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic prune failed: {}",
                stderr
            )));
        }

        output.message("Repository pruned successfully");
        Ok(())
    }

    /// Rebuild repository index.
    pub async fn rebuild_index(&self, output: &OutputHandler) -> BackupResult<()> {
        output.message("Rebuilding repository index...");

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("rebuild-index");

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic rebuild-index: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic rebuild-index failed: {}",
                stderr
            )));
        }

        output.message("Repository index rebuilt");
        Ok(())
    }

    /// Unlock repository (remove stale locks).
    pub async fn unlock(&self, output: &OutputHandler) -> BackupResult<()> {
        output.message("Unlocking repository...");

        let password = self.get_password()?;
        let mut cmd = self.restic_cmd(&password);
        cmd.arg("unlock");

        let output_result = cmd.output().await.map_err(|e| {
            BackupError::ResticExecution(format!("Failed to execute restic unlock: {}", e))
        })?;

        if !output_result.status.success() {
            let stderr = String::from_utf8_lossy(&output_result.stderr);
            return Err(BackupError::ResticExecution(format!(
                "restic unlock failed: {}",
                stderr
            )));
        }

        output.message("Repository unlocked");
        Ok(())
    }

    /// Check if repository exists and is accessible.
    pub async fn is_accessible(&self) -> bool {
        match self.get_password() {
            Ok(password) => {
                let mut cmd = self.restic_cmd(&password);
                cmd.arg("cat").arg("config");
                match cmd.output().await {
                    Ok(output_result) => output_result.status.success(),
                    Err(_) => false,
                }
            }
            Err(_) => false,
        }
    }
}

/// Retention policy for forget operations.
#[derive(Debug, Clone)]
pub struct RetentionPolicy {
    pub keep_daily: u32,
    pub keep_weekly: u32,
    pub keep_monthly: u32,
    pub keep_yearly: u32,
    pub prune: bool,
    pub protected_tags: Vec<String>,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            keep_daily: 14,
            keep_weekly: 8,
            keep_monthly: 12,
            keep_yearly: 0,
            prune: true,
            protected_tags: vec![
                "manual".to_string(),
                "recovery-checkpoint".to_string(),
                "last-known-good".to_string(),
                "pre-update".to_string(),
                "mai-checkpoint".to_string(),
            ],
        }
    }
}

impl From<&crate::config::RetentionSettings> for RetentionPolicy {
    fn from(settings: &crate::config::RetentionSettings) -> Self {
        Self {
            keep_daily: settings.keep_daily,
            keep_weekly: settings.keep_weekly,
            keep_monthly: settings.keep_monthly,
            keep_yearly: settings.keep_yearly,
            prune: settings.prune,
            protected_tags: settings.protected_tags.clone(),
        }
    }
}
