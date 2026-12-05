//! Mark Linux Restic Backup CLI.

use clap::Parser;
use tracing_subscriber::{EnvFilter, fmt};

use mark_backup::cli::{BackupCommand, BackupCommand::*, Cli};
use mark_backup::config::BackupConfig;
use mark_backup::credentials::CompositeCredentialProvider;
use mark_backup::error::BackupResult;
use mark_backup::executor::BackupExecutor;
use mark_backup::output::{OutputFormat, OutputHandler};
use mark_backup::retention::RetentionManager;

#[tokio::main]
async fn main() -> BackupResult<()> {
    // Initialize tracing
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();

    let cli = Cli::parse();

    // Load configuration
    let config = if let Some(config_path) = cli.config {
        BackupConfig::load(std::path::Path::new(&config_path))?
    } else {
        BackupConfig::load_default()?
    };

    // Create output handler
    let output_format = if cli.json {
        OutputFormat::Json
    } else {
        OutputFormat::Human
    };
    let handler = OutputHandler::new(output_format);

    if cli.verbose {
        handler.message("Verbose mode enabled");
    }

    if cli.dry_run {
        handler.message("Dry run mode enabled - no changes will be made");
    }

    // Create credential provider
    let credentials = CompositeCredentialProvider::default();

    // Create executor
    let executor = BackupExecutor::with_credentials(config.clone(), credentials);

    // Create retention manager
    let retention_manager =
        RetentionManager::new(config.retention.clone(), executor.repository.clone());

    // Execute command
    let result = match cli.command {
        Repository(cmd) => run_repository(cmd, &executor, &handler).await,
        Backup(cmd) => run_backup(cmd, &executor, &handler).await,
        Snapshot(cmd) => run_snapshot(cmd, &executor, &handler).await,
        Retention(cmd) => run_retention(cmd, &retention_manager, &handler).await,
        Restore(cmd) => run_restore(cmd, &executor, &handler).await,
        Verify(cmd) => run_verify(cmd, &executor, &handler).await,
        Status(cmd) => run_status(cmd, &executor, &handler).await,
    };

    if let Err(e) = result {
        handler.error(&e.to_string());
        std::process::exit(1);
    }

    Ok(())
}

async fn run_repository(
    cmd: mark_backup::cli::RepositoryCommand,
    executor: &BackupExecutor,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::RepositoryCommand::*;

    match cmd {
        Init(args) => args.run(executor, handler).await,
        Check(args) => args.run(executor, handler).await,
        Stats(args) => args.run(executor, handler).await,
        Verify(args) => args.run(executor, handler).await,
        RebuildIndex(args) => args.run(executor, handler).await,
        Unlock(args) => args.run(executor, handler).await,
    }
}

async fn run_backup(
    cmd: mark_backup::cli::BackupSubCommand,
    executor: &BackupExecutor,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::BackupSubCommand::*;

    match cmd {
        Run(args) => args.run(executor, handler, "manual").await,
        Daily(args) => args.run(executor, handler, "daily").await,
        Weekly(args) => args.run(executor, handler, "weekly").await,
        Monthly(args) => args.run(executor, handler, "monthly").await,
    }
}

async fn run_snapshot(
    cmd: mark_backup::cli::SnapshotCommand,
    executor: &BackupExecutor,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::SnapshotCommand::*;

    match cmd {
        List(args) => args.run(executor, handler).await,
        Show(args) => args.run(executor, handler).await,
        Delete(args) => args.run(executor, handler).await,
    }
}

async fn run_retention(
    cmd: mark_backup::cli::RetentionCommand,
    retention: &RetentionManager,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::RetentionCommand::*;

    match cmd {
        Preview(args) => args.run(retention, handler).await,
        Apply(args) => args.run(retention, handler).await,
        Show(_args) => {
            handler.message("Retention policy:");
            handler.message(&format!("  Daily: {}", retention.planner.config.keep_daily));
            handler.message(&format!(
                "  Weekly: {}",
                retention.planner.config.keep_weekly
            ));
            handler.message(&format!(
                "  Monthly: {}",
                retention.planner.config.keep_monthly
            ));
            handler.message(&format!(
                "  Yearly: {}",
                retention.planner.config.keep_yearly
            ));
            handler.message(&format!("  Prune: {}", retention.planner.config.prune));
            Ok(())
        }
    }
}

async fn run_restore(
    cmd: mark_backup::cli::RestoreCommand,
    executor: &BackupExecutor,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::RestoreCommand::*;

    match cmd {
        Run(args) => args.run(executor, handler).await,
        DryRun(args) => args.run(executor, handler).await,
    }
}

async fn run_verify(
    cmd: mark_backup::cli::VerifyCommand,
    executor: &BackupExecutor,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::VerifyCommand::*;

    match cmd {
        Repository(args) => {
            let result = executor.verify(handler, args.read_data).await?;
            if args.json {
                handler.print(&result);
            } else if result.success {
                handler.message("Repository verification passed");
            } else {
                handler.error(&format!(
                    "Repository verification failed: {}",
                    result.error.unwrap_or_default()
                ));
            }
            Ok(())
        }
        Restore(args) => args.run(executor, handler).await,
    }
}

async fn run_status(
    cmd: mark_backup::cli::StatusCommand,
    executor: &BackupExecutor,
    handler: &OutputHandler,
) -> BackupResult<()> {
    use mark_backup::cli::StatusCommand::*;

    match cmd {
        Show(args) => {
            // Show snapshot list
            let _ = mark_backup::cli::ListArgs { json: args.json }
                .run(executor, handler)
                .await;
            Ok(())
        }
        Last(args) => args.run(executor, handler).await,
    }
}
