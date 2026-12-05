//! CLI commands for the Backup subsystem.

use clap::{Args, Parser, Subcommand};
use uuid::Uuid;

use crate::error::BackupResult;
use crate::output::{OutputFormat, OutputHandler};
use crate::retention::RetentionManager;

/// Top-level CLI.
#[derive(Parser, Debug)]
#[command(name = "mark-backup", version, about = "Mark Linux Restic Backup")]
pub struct Cli {
    /// Output as JSON
    #[arg(long, global = true)]
    pub json: bool,

    /// Verbose logging
    #[arg(long, global = true)]
    pub verbose: bool,

    /// Dry run (simulate without executing)
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Config file path
    #[arg(long, global = true)]
    pub config: Option<String>,

    /// Subcommand
    #[command(subcommand)]
    pub command: BackupCommand,
}

/// Backup subcommands.
#[derive(Subcommand, Debug)]
pub enum BackupCommand {
    /// Repository management
    #[command(subcommand)]
    Repository(RepositoryCommand),

    /// Backup operations
    #[command(subcommand)]
    Backup(BackupSubCommand),

    /// Snapshot management
    #[command(subcommand)]
    Snapshot(SnapshotCommand),

    /// Retention policy
    #[command(subcommand)]
    Retention(RetentionCommand),

    /// Restore operations
    #[command(subcommand)]
    Restore(RestoreCommand),

    /// Verification
    #[command(subcommand)]
    Verify(VerifyCommand),

    /// Status and info
    #[command(subcommand)]
    Status(StatusCommand),
}

/// Repository subcommands.
#[derive(Subcommand, Debug)]
pub enum RepositoryCommand {
    /// Initialize repository
    Init(InitArgs),

    /// Check repository integrity
    Check(CheckArgs),

    /// Show repository stats
    Stats(StatsArgs),

    /// Verify repository identity
    Verify(VerifyArgs),

    /// Rebuild repository index
    RebuildIndex(RebuildIndexArgs),

    /// Unlock repository
    Unlock(UnlockArgs),
}

/// Backup subcommands.
#[derive(Subcommand, Debug)]
pub enum BackupSubCommand {
    /// Run backup
    Run(RunArgs),

    /// Run daily backup
    Daily(RunArgs),

    /// Run weekly backup
    Weekly(RunArgs),

    /// Run monthly backup
    Monthly(RunArgs),
}

/// Snapshot subcommands.
#[derive(Subcommand, Debug)]
pub enum SnapshotCommand {
    /// List snapshots
    List(ListArgs),

    /// Show snapshot details
    Show(ShowArgs),

    /// Delete snapshot
    Delete(DeleteArgs),
}

/// Retention subcommands.
#[derive(Subcommand, Debug)]
pub enum RetentionCommand {
    /// Preview retention plan
    Preview(PreviewArgs),

    /// Apply retention policy
    Apply(ApplyArgs),

    /// Show retention policy
    Show(ShowArgs),
}

/// Restore subcommands.
#[derive(Subcommand, Debug)]
pub enum RestoreCommand {
    /// Restore from snapshot
    Run(RestoreRunArgs),

    /// Dry-run restore
    DryRun(RestoreRunArgs),
}

/// Verify subcommands.
#[derive(Subcommand, Debug)]
pub enum VerifyCommand {
    /// Verify repository
    Repository(VerifyArgs),

    /// Verify restore
    Restore(VerifyRestoreArgs),
}

/// Status subcommands.
#[derive(Subcommand, Debug)]
pub enum StatusCommand {
    /// Show backup status
    Show(ShowArgs),

    /// Show last backup info
    Last(LastArgs),
}

// ========================================================================
// Argument structs
// ========================================================================

#[derive(Args, Debug)]
pub struct InitArgs {
    /// Repository path/URL
    #[arg(long)]
    pub repo: Option<String>,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct CheckArgs {
    /// Read all data (thorough check)
    #[arg(long)]
    pub read_data: bool,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct StatsArgs {
    /// Stats mode (raw-data, restore-size, etc.)
    #[arg(long)]
    pub mode: Option<String>,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct VerifyArgs {
    /// Read all data (thorough check)
    #[arg(long)]
    pub read_data: bool,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RebuildIndexArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct UnlockArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RunArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct ShowArgs {
    /// Snapshot ID
    pub snapshot_id: Option<Uuid>,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct DeleteArgs {
    /// Snapshot ID
    pub snapshot_id: Uuid,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct PreviewArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct ApplyArgs {
    /// Dry run
    #[arg(long)]
    pub dry_run: bool,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct RestoreRunArgs {
    /// Snapshot ID
    pub snapshot_id: Uuid,

    /// Target directory
    #[arg(long)]
    pub target: String,

    /// Include paths (can be specified multiple times)
    #[arg(long)]
    pub include: Vec<String>,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct VerifyRestoreArgs {
    /// Snapshot ID
    pub snapshot_id: Uuid,

    /// Target directory
    #[arg(long)]
    pub target: String,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct LastArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

// ========================================================================
// Command implementations
// ========================================================================

impl InitArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Initializing repository...");

        match executor.repository.init(output).await {
            Ok(config) => {
                output.message(&format!("Repository initialized with ID: {}", config.id));
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Repository initialization failed: {}", e));
                Err(e)
            }
        }
    }
}

impl CheckArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message(&format!(
            "Checking repository (read_data={})...",
            self.read_data
        ));

        match executor.repository.check(output, self.read_data).await {
            Ok(()) => {
                output.message("Repository check passed");
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Repository check failed: {}", e));
                Err(e)
            }
        }
    }
}

impl StatsArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Getting repository statistics...");

        match executor
            .repository
            .stats(output, self.mode.as_deref())
            .await
        {
            Ok(stats) => {
                output.print(&stats);
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Failed to get stats: {}", e));
                Err(e)
            }
        }
    }
}

impl VerifyArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Verifying repository identity...");

        match executor.repository.verify_identity(output).await {
            Ok(()) => {
                output.message("Repository identity verified");
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Repository identity verification failed: {}", e));
                Err(e)
            }
        }
    }
}

impl RebuildIndexArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Rebuilding repository index...");

        match executor.repository.rebuild_index(output).await {
            Ok(()) => {
                output.message("Repository index rebuilt");
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Failed to rebuild index: {}", e));
                Err(e)
            }
        }
    }
}

impl UnlockArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Unlocking repository...");

        match executor.repository.unlock(output).await {
            Ok(()) => {
                output.message("Repository unlocked");
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Failed to unlock repository: {}", e));
                Err(e)
            }
        }
    }
}

impl RunArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
        backup_type: &str,
    ) -> BackupResult<()> {
        let result = executor.backup(backup_type, output).await?;

        if self.json {
            output.print(&result);
        } else if result.success {
            output.message(&format!("{} backup completed successfully", backup_type));
            output.message(&format!("  Duration: {}s", result.duration_seconds));
            output.message(&format!("  Files new: {}", result.files_new));
            output.message(&format!("  Files changed: {}", result.files_changed));
            output.message(&format!("  Data added: {} bytes", result.data_added));
            if let Some(id) = result.snapshot_id {
                output.message(&format!("  Snapshot ID: {}", id));
            }
        } else {
            let err_msg = result.error.as_deref().unwrap_or("Unknown error");
            output.error(&format!("{} backup failed: {}", backup_type, err_msg));
        }

        if !result.success {
            let err_msg = result.error.as_deref().unwrap_or("Backup failed");
            return Err(crate::error::BackupError::ResticExecution(
                err_msg.to_string(),
            ));
        }

        Ok(())
    }
}

impl ListArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Listing snapshots...");

        match executor.list_snapshots(output).await {
            Ok(snapshots) => {
                if self.json {
                    output.print(&snapshots);
                } else {
                    for snap in snapshots {
                        println!(
                            "{} {} {} [{}]",
                            snap.short_id,
                            snap.time,
                            snap.hostname,
                            snap.tags.join(", ")
                        );
                    }
                }
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Failed to list snapshots: {}", e));
                Err(e)
            }
        }
    }
}

impl ShowArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        let snapshots = executor.list_snapshots(output).await?;

        if let Some(id) = self.snapshot_id {
            if let Some(snap) = snapshots
                .iter()
                .find(|s| s.id == id.to_string() || s.short_id == id.to_string())
            {
                output.print(snap);
                Ok(())
            } else {
                output.error(&format!("Snapshot not found: {}", id));
                Err(crate::error::BackupError::InvalidArguments(format!(
                    "Snapshot not found: {}",
                    id
                )))
            }
        } else if let Some(snap) = snapshots.first() {
            output.print(snap);
            Ok(())
        } else {
            output.error("No snapshots found");
            Err(crate::error::BackupError::InvalidArguments(
                "No snapshots found".to_string(),
            ))
        }
    }
}

impl DeleteArgs {
    pub async fn run(
        &self,
        _executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message(&format!("Deleting snapshot {}...", self.snapshot_id));
        output.message("Not yet implemented - requires restic forget with specific snapshot ID");
        Ok(())
    }
}

impl PreviewArgs {
    pub async fn run(
        &self,
        retention: &RetentionManager,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message("Previewing retention plan...");

        match retention.preview(output).await {
            Ok(plan) => {
                output.print(&plan);
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Failed to preview retention: {}", e));
                Err(e)
            }
        }
    }
}

impl ApplyArgs {
    pub async fn run(
        &self,
        retention: &RetentionManager,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message(&format!("Applying retention (dry_run={})...", self.dry_run));

        match retention.apply(output, self.dry_run).await {
            Ok(result) => {
                if self.json {
                    output.print(&result);
                } else if result.success {
                    output.message(&format!(
                        "Retention applied: {} snapshots removed",
                        result.snapshots_removed
                    ));
                } else {
                    output.error("Retention failed");
                }
                Ok(())
            }
            Err(e) => {
                output.error(&format!("Failed to apply retention: {}", e));
                Err(e)
            }
        }
    }
}

impl RestoreRunArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        let include = if self.include.is_empty() {
            None
        } else {
            Some(self.include.clone())
        };

        let result = executor
            .restore(&self.snapshot_id.to_string(), &self.target, include, output)
            .await?;

        if self.json {
            output.print(&result);
        } else if result.success {
            output.message(&format!("Restore completed successfully"));
            output.message(&format!("  Files restored: {}", result.files_restored));
            output.message(&format!("  Bytes restored: {}", result.bytes_restored));
        } else {
            let err_msg = result.error.as_deref().unwrap_or("Unknown error");
            output.error(&format!("Restore failed: {}", err_msg));
        }

        if !result.success {
            let err_msg = result.error.as_deref().unwrap_or("Restore failed");
            return Err(crate::error::BackupError::ResticExecution(
                err_msg.to_string(),
            ));
        }

        Ok(())
    }
}

impl VerifyRestoreArgs {
    pub async fn run(
        &self,
        _executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        output.message(&format!(
            "Verifying restore of snapshot {} at {}...",
            self.snapshot_id, self.target
        ));
        output.message("Not yet implemented - requires file-level verification");
        Ok(())
    }
}

impl LastArgs {
    pub async fn run(
        &self,
        executor: &crate::executor::BackupExecutor,
        output: &OutputHandler,
    ) -> BackupResult<()> {
        let snapshots = executor.list_snapshots(output).await?;

        if let Some(snap) = snapshots.first() {
            if self.json {
                output.print(snap);
            } else {
                output.message(&format!("Latest backup:"));
                output.message(&format!("  ID: {}", snap.id));
                output.message(&format!("  Time: {}", snap.time));
                output.message(&format!("  Host: {}", snap.hostname));
                output.message(&format!("  Paths: {}", snap.paths.join(", ")));
                output.message(&format!("  Tags: {}", snap.tags.join(", ")));
            }
        } else {
            output.message("No backups found");
        }

        Ok(())
    }
}
