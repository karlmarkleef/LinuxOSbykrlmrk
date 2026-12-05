//! Configuration management for the Recovery environment.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Main recovery configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryConfig {
    /// Recovery environment settings
    #[serde(default)]
    pub recovery: RecoverySettings,

    /// Tool paths
    #[serde(default)]
    pub tools: ToolSettings,

    /// Rollback settings
    #[serde(default)]
    pub rollback: RollbackSettings,

    /// Diagnostics settings
    #[serde(default)]
    pub diagnostics: DiagnosticsSettings,

    /// Backup settings
    #[serde(default)]
    pub backup: BackupSettings,
}

impl Default for RecoveryConfig {
    fn default() -> Self {
        Self {
            recovery: RecoverySettings::default(),
            tools: ToolSettings::default(),
            rollback: RollbackSettings::default(),
            diagnostics: DiagnosticsSettings::default(),
            backup: BackupSettings::default(),
        }
    }
}

/// Recovery environment settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoverySettings {
    /// VG name
    pub vg_name: String,

    /// Thin pool name
    pub thin_pool: String,

    /// Origin LV name
    pub origin_lv: String,

    /// Recovery LV name
    pub recovery_lv: String,
}

impl Default for RecoverySettings {
    fn default() -> Self {
        Self {
            vg_name: "mark-vg".to_string(),
            thin_pool: "mark-pool".to_string(),
            origin_lv: "lv-root".to_string(),
            recovery_lv: "lv-recovery".to_string(),
        }
    }
}

/// Tool paths configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSettings {
    /// LVM command path
    pub lvm: String,

    /// fsck.ext4 path
    pub fsck: String,

    /// restic binary path
    pub restic: String,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            lvm: "/sbin/lvm".to_string(),
            fsck: "/sbin/fsck.ext4".to_string(),
            restic: "/usr/bin/restic".to_string(),
        }
    }
}

/// Rollback operation settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackSettings {
    /// Operation timeout in seconds
    pub timeout_seconds: u64,

    /// Poll interval in seconds
    pub poll_interval_seconds: u64,

    /// Maximum retries
    pub max_retries: u32,
}

impl Default for RollbackSettings {
    fn default() -> Self {
        Self {
            timeout_seconds: 300,
            poll_interval_seconds: 5,
            max_retries: 3,
        }
    }
}

/// Diagnostics settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticsSettings {
    /// Output directory for diagnostics
    pub output_dir: PathBuf,

    /// Include logs in export
    pub include_logs: bool,

    /// Include journal in export
    pub include_journal: bool,
}

impl Default for DiagnosticsSettings {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("/var/lib/mark/recovery/exports"),
            include_logs: true,
            include_journal: true,
        }
    }
}

/// Backup settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSettings {
    /// Default backup repository
    pub default_repo: String,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            default_repo: "/mnt/backup".to_string(),
        }
    }
}

impl RecoveryConfig {
    /// Load configuration from file.
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: RecoveryConfig = toml::from_str(&content)?;
        Ok(config)
    }

    /// Load configuration from default locations.
    pub fn load_default() -> anyhow::Result<Self> {
        let paths = [
            "/etc/mark/recovery.toml",
            "/usr/etc/mark/recovery.toml",
            "./recovery.toml",
        ];

        for path in paths {
            if std::path::Path::new(path).exists() {
                return Self::load(std::path::Path::new(path));
            }
        }

        // Return defaults if no config file found
        Ok(Self::default())
    }

    /// Save configuration to file.
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}
