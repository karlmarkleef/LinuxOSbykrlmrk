//! Backup source discovery and validation.

use crate::config::BackupConfig;
use crate::error::{BackupError, BackupResult};
use crate::output::OutputHandler;
use mark_snapshot_manager::mai_integration::{
    is_mai_data_mounted, mai_data_lv_path, verify_mai_separation,
};
use mark_system_backend::run_command;
use std::path::Path;

/// Backup source entry.
#[derive(Debug, Clone)]
pub struct BackupSource {
    pub path: String,
    pub description: String,
    pub required: bool,
    pub exists: bool,
    pub accessible: bool,
    pub is_mounted: bool,
    pub size_bytes: Option<u64>,
}

/// Backup source validator.
pub struct SourceValidator {
    config: BackupConfig,
}

impl SourceValidator {
    pub fn new(config: BackupConfig) -> Self {
        Self { config }
    }

    /// Discover and validate all backup sources.
    pub fn discover_sources(&self, output: &OutputHandler) -> BackupResult<Vec<BackupSource>> {
        output.message("Discovering backup sources...");

        let mut sources = Vec::new();

        // Parse configured paths
        let paths = self.config.backup_paths();

        for path in paths {
            let source = self.validate_source(&path)?;
            output.message(&format!(
                "  {} - {} (exists: {}, accessible: {})",
                source.path, source.description, source.exists, source.accessible
            ));
            sources.push(source);
        }

        // Add MAI data source if available
        if let Ok(true) = verify_mai_separation() {
            let mai_path = mai_data_lv_path();
            let mounted = is_mai_data_mounted();
            let source = BackupSource {
                path: mai_path.clone(),
                description: "MAI data (separate LV)".to_string(),
                required: false, // Optional - may not be mounted
                exists: Path::new(&mai_path).exists(),
                accessible: mounted,
                is_mounted: mounted,
                size_bytes: None,
            };
            output.message(&format!(
                "  {} - {} (exists: {}, mounted: {})",
                source.path, source.description, source.exists, source.is_mounted
            ));
            sources.push(source);
        } else {
            output.warning(
                "MAI data separation not configured, MAI data will not be backed up separately",
            );
        }

        // Check for required sources
        let missing_required: Vec<_> = sources
            .iter()
            .filter(|s| s.required && (!s.exists || !s.accessible))
            .collect();

        if !missing_required.is_empty() {
            let paths: Vec<String> = missing_required.iter().map(|s| s.path.clone()).collect();
            return Err(BackupError::SourceUnavailable(format!(
                "Required backup sources unavailable: {}",
                paths.join(", ")
            )));
        }

        Ok(sources)
    }

    /// Validate a single backup source.
    fn validate_source(&self, path: &str) -> BackupResult<BackupSource> {
        let path_buf = Path::new(path);
        let exists = path_buf.exists();

        let (accessible, is_mounted, size_bytes) = if exists {
            // Check if it's a mount point
            let mounted = self.is_mount_point(path);

            // Check accessibility by trying to read directory
            let accessible = std::fs::read_dir(path).is_ok();

            // Get size if it's a directory
            let size = if path_buf.is_dir() {
                self.get_directory_size(path).ok()
            } else {
                std::fs::metadata(path).ok().map(|m| m.len())
            };

            (accessible, mounted, size)
        } else {
            (false, false, None)
        };

        // Determine if required based on path
        let required = self.is_required_path(path);

        let description = self.describe_path(path);

        Ok(BackupSource {
            path: path.to_string(),
            description,
            required,
            exists,
            accessible,
            is_mounted,
            size_bytes,
        })
    }

    /// Check if a path is a mount point.
    fn is_mount_point(&self, path: &str) -> bool {
        run_command("findmnt", &["--noheadings", "--target", path])
            .map(|(code, _, _)| code == 0)
            .unwrap_or(false)
    }

    /// Get directory size (approximate).
    fn get_directory_size(&self, path: &str) -> BackupResult<u64> {
        let output = run_command("du", &["-sb", path])?;
        if output.0 != 0 {
            return Err(BackupError::SourceError(format!("du failed: {}", output.2)));
        }

        let size_str = output.1.split_whitespace().next().unwrap_or("0");
        size_str
            .parse::<u64>()
            .map_err(|e| BackupError::SourceError(format!("Failed to parse size: {}", e)))
    }

    /// Check if a path is required.
    fn is_required_path(&self, path: &str) -> bool {
        // Root, boot, etc are required
        matches!(path, "/" | "/boot" | "/etc")
    }

    /// Get human-readable description for a path.
    fn describe_path(&self, path: &str) -> String {
        match path {
            "/" => "Root filesystem".to_string(),
            "/boot" => "Boot partition".to_string(),
            "/etc" => "System configuration".to_string(),
            "/home" => "User data".to_string(),
            "/var/log" => "System logs".to_string(),
            "/var/lib/mark/snapshots" => "Snapshot metadata".to_string(),
            "/var/lib/mark/mai" => "MAI data".to_string(),
            p if p.starts_with("/var/lib/mark/") => format!("Mark data: {}", p),
            _ => "Custom path".to_string(),
        }
    }

    /// Generate exclude file content.
    pub fn generate_exclude_file(&self) -> String {
        let mut excludes = vec![
            "/proc",
            "/sys",
            "/dev",
            "/run",
            "/tmp",
            "/var/tmp",
            "/var/cache",
            "/var/lib/docker",
            "/mnt",
            "/media",
            "/lost+found",
            "*.tmp",
            "*.cache",
            "*.log",
            "/var/cache/*",
            "/var/lib/docker/*",
        ];

        // Add backup repository to excludes to avoid recursive backup
        excludes.push(&self.config.backup.repository);

        excludes.join("\n") + "\n"
    }

    /// Write exclude file.
    pub fn write_exclude_file(&self, output: &OutputHandler) -> BackupResult<()> {
        let content = self.generate_exclude_file();
        let path = Path::new(&self.config.backup.exclude_file);

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                BackupError::SourceError(format!("Failed to create exclude file directory: {}", e))
            })?;
        }

        std::fs::write(path, content).map_err(|e| {
            BackupError::SourceError(format!("Failed to write exclude file: {}", e))
        })?;

        output.message(&format!("Exclude file written to {}", path.display()));
        Ok(())
    }
}
