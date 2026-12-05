//! Mark Linux Recovery Environment CLI.
//!
//! Provides a command-line interface for system recovery, rollback operations,
//! diagnostics, and backup management within the Recovery LV environment.

use clap::Parser;
use tracing_subscriber::{EnvFilter, fmt};

use mark_recovery::commands::{RecoveryCommand, RecoveryCommand::*};
use mark_recovery::config::RecoveryConfig;
use mark_recovery::error::RecoveryResult;
use mark_recovery::output::{OutputFormat, OutputHandler};

/// Mark Linux Recovery Environment CLI.
#[derive(Parser, Debug)]
#[command(
    name = "mark-recovery",
    version,
    about = "Mark Linux Recovery Environment"
)]
struct Cli {
    /// Output as JSON
    #[arg(long, global = true)]
    json: bool,

    /// Verbose logging
    #[arg(long, global = true)]
    verbose: bool,

    /// Dry run (simulate without executing)
    #[arg(long, global = true)]
    dry_run: bool,

    /// Config file path
    #[arg(long, global = true)]
    config: Option<String>,

    /// Subcommand
    #[command(subcommand)]
    command: RecoveryCommand,
}

#[tokio::main]
async fn main() -> RecoveryResult<()> {
    // Initialize tracing
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).init();

    let cli = Cli::parse();

    // Load configuration
    let config = if let Some(config_path) = cli.config {
        RecoveryConfig::load(std::path::Path::new(&config_path))?
    } else {
        RecoveryConfig::load_default()?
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

    // Execute command
    let result = match cli.command {
        Rollback(cmd) => run_rollback(cmd),
        Snapshot(cmd) => run_snapshot(cmd),
        Diagnose(cmd) => run_diagnose(cmd),
        Backup(cmd) => run_backup(cmd),
        System(cmd) => run_system(cmd),
    };

    if let Err(e) = result {
        handler.error(&e.to_string());
        std::process::exit(1);
    }

    Ok(())
}

fn run_rollback(cmd: mark_recovery::commands::RollbackCommand) -> RecoveryResult<()> {
    use mark_recovery::commands::rollback::*;

    match cmd {
        RollbackCommand::List(args) => args.run(),
        RollbackCommand::Show(args) => args.run(),
        RollbackCommand::Execute(args) => {
            // Create a simple runtime for the async function
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(args.run())
        }
        RollbackCommand::Status(args) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(args.run())
        }
        RollbackCommand::Cancel(args) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(args.run())
        }
        RollbackCommand::Recover(args) => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(args.run())
        }
    }
}

fn run_snapshot(cmd: mark_recovery::commands::snapshot::SnapshotCommand) -> RecoveryResult<()> {
    use mark_recovery::commands::snapshot::*;

    match cmd {
        SnapshotCommand::List(args) => args.run(),
        SnapshotCommand::Show(args) => args.run(),
        SnapshotCommand::LastKnownGood(args) => args.run(),
        SnapshotCommand::Candidates(args) => args.run(),
    }
}

fn run_diagnose(cmd: mark_recovery::commands::diagnose::DiagnoseCommand) -> RecoveryResult<()> {
    use mark_recovery::commands::diagnose::*;

    match cmd {
        DiagnoseCommand::Collect(args) => args.run(),
        DiagnoseCommand::Export(args) => args.run(),
        DiagnoseCommand::Verify(args) => args.run(),
        DiagnoseCommand::Pool(args) => args.run(),
        DiagnoseCommand::Vg(args) => args.run(),
        DiagnoseCommand::Journal(args) => args.run(),
    }
}

fn run_backup(cmd: mark_recovery::commands::backup::BackupCommand) -> RecoveryResult<()> {
    use mark_recovery::commands::backup::*;

    match cmd {
        BackupCommand::List(args) => args.run(),
        BackupCommand::Restore(args) => args.run(),
        BackupCommand::Verify(args) => args.run(),
    }
}

fn run_system(cmd: mark_recovery::commands::system::SystemCommand) -> RecoveryResult<()> {
    use mark_recovery::commands::system::*;

    match cmd {
        SystemCommand::Info(args) => args.run(),
        SystemCommand::Version(args) => args.run(),
        SystemCommand::Selftest(args) => args.run(),
    }
}
