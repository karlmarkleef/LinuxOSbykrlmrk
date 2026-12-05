//! System information commands for the Recovery CLI.

use clap::{Args, Subcommand};
use uuid::Uuid;

use crate::error::RecoveryResult;
use crate::output::{OutputFormat, OutputHandler};

/// System subcommands.
#[derive(Subcommand, Debug)]
pub enum SystemCommand {
    /// Show recovery environment info
    Info(InfoArgs),

    /// Show version
    Version(VersionArgs),

    /// Self-test
    Selftest(SelftestArgs),
}

/// Arguments for showing info.
#[derive(Args, Debug)]
pub struct InfoArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

/// Arguments for version.
#[derive(Args, Debug)]
pub struct VersionArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

/// Arguments for self-test.
#[derive(Args, Debug)]
pub struct SelftestArgs {
    /// Output as JSON
    #[arg(long)]
    pub json: bool,
}

impl InfoArgs {
    pub fn run(&self) -> RecoveryResult<()> {
        let handler = if self.json {
            crate::output::OutputHandler::new(crate::output::OutputFormat::Json)
        } else {
            crate::output::OutputHandler::new(crate::output::OutputFormat::Human)
        };

        handler.message("Mark Linux Recovery Environment");
        handler.message("Version: 0.1.0");
        handler.message("VG: mark-vg");
        handler.message("Thin Pool: mark-pool");
        handler.message("Origin LV: lv-root");
        handler.message("Recovery LV: lv-recovery");
        handler.message("Kernel: same as main system");
        handler.message("Init: systemd (minimal)");

        Ok(())
    }
}

impl VersionArgs {
    pub fn run(&self) -> RecoveryResult<()> {
        let handler = if self.json {
            crate::output::OutputHandler::new(crate::output::OutputFormat::Json)
        } else {
            crate::output::OutputHandler::new(crate::output::OutputFormat::Human)
        };

        handler.message("mark-recovery 0.1.0");
        handler.message("Build: dev");

        Ok(())
    }
}

impl SelftestArgs {
    pub fn run(&self) -> RecoveryResult<()> {
        let handler = if self.json {
            crate::output::OutputHandler::new(crate::output::OutputFormat::Json)
        } else {
            crate::output::OutputHandler::new(crate::output::OutputFormat::Human)
        };

        handler.message("Running self-test...");

        // Check required tools
        let tools = [
            ("lvm", "/sbin/lvm"),
            ("lvconvert", "/sbin/lvconvert"),
            ("lvchange", "/sbin/lvchange"),
            ("lvs", "/sbin/lvs"),
            ("vgs", "/sbin/vgs"),
            ("pvs", "/sbin/pvs"),
            ("fsck.ext4", "/sbin/fsck.ext4"),
            ("resize2fs", "/sbin/resize2fs"),
            ("dumpe2fs", "/sbin/dumpe2fs"),
            ("tune2fs", "/sbin/tune2fs"),
            ("restic", "/usr/bin/restic"),
            ("jq", "/usr/bin/jq"),
            ("bash", "/usr/bin/bash"),
        ];

        let mut all_ok = true;
        for (name, path) in tools {
            if std::path::Path::new(path).exists() {
                handler.message(&format!("✓ {} found at {}", name, path));
            } else {
                handler.message(&format!("✗ {} NOT FOUND at {}", name, path));
                all_ok = false;
            }
        }

        if all_ok {
            handler.message("All tools available");
        } else {
            handler.message("Some tools missing");
        }

        Ok(())
    }
}
