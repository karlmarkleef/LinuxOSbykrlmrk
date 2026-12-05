//! Configuration management for the Backup subsystem.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Main backup configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupConfig {
    /// Backup operation settings
    #[serde(default)]
    pub backup: BackupSettings,

    /// Retention policy settings
    #[serde(default)]
    pub retention: RetentionSettings,

    /// Scheduling settings
    #[serde(default)]
    pub schedule: ScheduleSettings,

    /// Verification settings
    #[serde(default)]
    pub verification: VerificationSettings,

    /// Alert settings
    #[serde(default)]
    pub alerts: AlertSettings,

    /// Credential settings
    #[serde(default)]
    pub credentials: CredentialSettings,

    /// Repository settings
    #[serde(default)]
    pub repository: RepositorySettings,

    /// Tool paths
    #[serde(default)]
    pub tools: ToolSettings,
}

impl Default for BackupConfig {
    fn default() -> Self {
        Self {
            backup: BackupSettings::default(),
            retention: RetentionSettings::default(),
            schedule: ScheduleSettings::default(),
            verification: VerificationSettings::default(),
            alerts: AlertSettings::default(),
            credentials: CredentialSettings::default(),
            repository: RepositorySettings::default(),
            tools: ToolSettings::default(),
        }
    }
}

/// Backup operation settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSettings {
    /// Repository path or URL (local path, s3:, sftp:, etc.)
    pub repository: String,

    /// Password command for restic (outputs password to stdout)
    pub password_command: String,

    /// Compression algorithm (zstd, lz4, etc.)
    #[serde(default = "default_compression")]
    pub compression: String,

    /// Exclude file path
    #[serde(default = "default_exclude_file")]
    pub exclude_file: String,

    /// Backup paths (space-separated, supports patterns)
    #[serde(default = "default_backup_paths")]
    pub paths: String,

    /// Tags to apply to backup
    #[serde(default)]
    pub tags: Vec<String>,

    /// Dry run mode
    #[serde(default)]
    pub dry_run: bool,
}

fn default_compression() -> String {
    "zstd".to_string()
}

fn default_exclude_file() -> String {
    "/etc/mark/backup/excludes.txt".to_string()
}

fn default_backup_paths() -> String {
    "/ /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai".to_string()
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            repository: "/mnt/backup".to_string(),
            password_command: "/usr/lib/mark/backup/get-password.sh".to_string(),
            compression: default_compression(),
            exclude_file: default_exclude_file(),
            paths: default_backup_paths(),
            tags: vec![],
            dry_run: false,
        }
    }
}

/// Retention policy settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionSettings {
    /// Keep last N daily snapshots
    #[serde(default = "default_keep_daily")]
    pub keep_daily: u32,

    /// Keep last N weekly snapshots
    #[serde(default = "default_keep_weekly")]
    pub keep_weekly: u32,

    /// Keep last N monthly snapshots
    #[serde(default = "default_keep_monthly")]
    pub keep_monthly: u32,

    /// Keep last N yearly snapshots
    #[serde(default = "default_keep_yearly")]
    pub keep_yearly: u32,

    /// Prune after forget
    #[serde(default = "default_prune")]
    pub prune: bool,

    /// Protected tags (never auto-deleted)
    #[serde(default = "default_protected_tags")]
    pub protected_tags: Vec<String>,
}

fn default_keep_daily() -> u32 {
    14
}
fn default_keep_weekly() -> u32 {
    8
}
fn default_keep_monthly() -> u32 {
    12
}
fn default_keep_yearly() -> u32 {
    0
}
fn default_prune() -> bool {
    true
}
fn default_protected_tags() -> Vec<String> {
    vec![
        "manual".to_string(),
        "recovery-checkpoint".to_string(),
        "last-known-good".to_string(),
        "pre-update".to_string(),
        "mai-checkpoint".to_string(),
    ]
}

impl Default for RetentionSettings {
    fn default() -> Self {
        Self {
            keep_daily: default_keep_daily(),
            keep_weekly: default_keep_weekly(),
            keep_monthly: default_keep_monthly(),
            keep_yearly: default_keep_yearly(),
            prune: default_prune(),
            protected_tags: default_protected_tags(),
        }
    }
}

/// Scheduling settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleSettings {
    /// Daily backup time (HH:MM)
    #[serde(default = "default_daily_time")]
    pub daily: String,

    /// Weekly backup time (Day HH:MM)
    #[serde(default = "default_weekly_time")]
    pub weekly: String,

    /// Monthly backup time (DD HH:MM)
    #[serde(default = "default_monthly_time")]
    pub monthly: String,

    /// Randomized delay for timers
    #[serde(default = "default_randomized_delay")]
    pub randomized_delay: String,
}

fn default_daily_time() -> String {
    "02:00".to_string()
}
fn default_weekly_time() -> String {
    "Sun 03:00".to_string()
}
fn default_monthly_time() -> String {
    "01 04:00".to_string()
}
fn default_randomized_delay() -> String {
    "30m".to_string()
}

impl Default for ScheduleSettings {
    fn default() -> Self {
        Self {
            daily: default_daily_time(),
            weekly: default_weekly_time(),
            monthly: default_monthly_time(),
            randomized_delay: default_randomized_delay(),
        }
    }
}

/// Verification settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationSettings {
    /// Run read-data check after backup
    #[serde(default = "default_true")]
    pub read_data: bool,

    /// Deep verification interval (days)
    #[serde(default = "default_verification_interval")]
    pub interval_days: u32,

    /// Run repair on deep verification
    #[serde(default)]
    pub repair: bool,
}

fn default_true() -> bool {
    true
}
fn default_verification_interval() -> u32 {
    7
}

impl Default for VerificationSettings {
    fn default() -> Self {
        Self {
            read_data: default_true(),
            interval_days: default_verification_interval(),
            repair: false,
        }
    }
}

/// Alert settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertSettings {
    /// Alert on failure
    #[serde(default = "default_alert_on_failure")]
    pub on_failure: Vec<String>,

    /// Alert on success
    #[serde(default = "default_alert_on_success")]
    pub on_success: Vec<String>,

    /// Email recipient
    #[serde(default)]
    pub email_recipient: String,
}

fn default_alert_on_failure() -> Vec<String> {
    vec!["journal".to_string(), "email".to_string()]
}
fn default_alert_on_success() -> Vec<String> {
    vec!["journal".to_string()]
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            on_failure: default_alert_on_failure(),
            on_success: default_alert_on_success(),
            email_recipient: "admin@mark-linux.local".to_string(),
        }
    }
}

/// Credential settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialSettings {
    /// Password command (outputs password to stdout)
    #[serde(default = "default_password_command")]
    pub password_command: String,

    /// Keyring service name
    #[serde(default = "default_keyring_service")]
    pub keyring_service: String,

    /// Use keyring for password storage
    #[serde(default = "default_true")]
    pub use_keyring: bool,
}

fn default_password_command() -> String {
    "/usr/lib/mark/backup/get-password.sh".to_string()
}
fn default_keyring_service() -> String {
    "mark-backup".to_string()
}

impl Default for CredentialSettings {
    fn default() -> Self {
        Self {
            password_command: default_password_command(),
            keyring_service: default_keyring_service(),
            use_keyring: default_true(),
        }
    }
}

/// Repository settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositorySettings {
    /// Expected repository ID (for identity verification)
    #[serde(default)]
    pub expected_id: String,

    /// Verify identity before operations
    #[serde(default = "default_true")]
    pub verify_identity: bool,

    /// Repository type (local, s3, sftp, etc.)
    #[serde(default = "default_repo_type")]
    pub repo_type: String,
}

fn default_repo_type() -> String {
    "local".to_string()
}

impl Default for RepositorySettings {
    fn default() -> Self {
        Self {
            expected_id: String::new(),
            verify_identity: default_true(),
            repo_type: default_repo_type(),
        }
    }
}

/// Tool paths configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSettings {
    /// Restic binary path
    #[serde(default = "default_restic")]
    pub restic: String,

    /// Rclone binary path (for repository sync)
    #[serde(default = "default_rclone")]
    pub rclone: String,

    /// crudini binary path (for config parsing)
    #[serde(default = "default_crudini")]
    pub crudini: String,
}

fn default_restic() -> String {
    "/usr/bin/restic".to_string()
}
fn default_rclone() -> String {
    "/usr/bin/rclone".to_string()
}
fn default_crudini() -> String {
    "/usr/bin/crudini".to_string()
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            restic: default_restic(),
            rclone: default_rclone(),
            crudini: default_crudini(),
        }
    }
}

impl BackupConfig {
    /// Load configuration from file.
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: BackupConfig = toml::from_str(&content)?;
        Ok(config)
    }

    /// Load configuration from default locations.
    pub fn load_default() -> anyhow::Result<Self> {
        let paths = [
            "/etc/mark/backup.toml",
            "/usr/etc/mark/backup.toml",
            "./backup.toml",
        ];

        for path in paths {
            if std::path::Path::new(path).exists() {
                return Self::load(std::path::Path::new(path));
            }
        }

        Ok(Self::default())
    }

    /// Save configuration to file.
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Get backup paths as a vector.
    pub fn backup_paths(&self) -> Vec<String> {
        self.backup
            .paths
            .split_whitespace()
            .map(|s| s.to_string())
            .collect()
    }

    /// Get tags for backup type.
    pub fn tags_for_type(&self, backup_type: &str) -> Vec<String> {
        let mut tags = self.backup.tags.clone();
        tags.push(format!("mark-backup-{}", backup_type));
        tags
    }
}
