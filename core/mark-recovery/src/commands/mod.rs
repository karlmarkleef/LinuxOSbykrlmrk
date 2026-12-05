//! CLI commands for the Recovery environment.

pub mod backup;
pub mod diagnose;
pub mod rollback;
pub mod snapshot;
pub mod system;

use clap::Subcommand;

/// Top-level commands for mark-recovery.
#[derive(Subcommand, Debug)]
pub enum RecoveryCommand {
    /// Rollback operations
    #[command(subcommand)]
    Rollback(crate::commands::rollback::RollbackCommand),

    /// Snapshot inventory
    #[command(subcommand)]
    Snapshot(crate::commands::snapshot::SnapshotCommand),

    /// Diagnostics
    #[command(subcommand)]
    Diagnose(crate::commands::diagnose::DiagnoseCommand),

    /// Backup operations
    #[command(subcommand)]
    Backup(crate::commands::backup::BackupCommand),

    /// System information
    #[command(subcommand)]
    System(crate::commands::system::SystemCommand),
}

/// Re-export command types for external use
pub use crate::commands::backup::BackupCommand;
pub use crate::commands::diagnose::DiagnoseCommand;
pub use crate::commands::rollback::RollbackCommand;
pub use crate::commands::snapshot::SnapshotCommand;
pub use crate::commands::system::SystemCommand;
