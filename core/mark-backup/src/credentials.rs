//! Credential handling for the Backup subsystem.

use crate::config::BackupConfig;
use crate::error::{BackupError, BackupResult};
use std::path::Path;

/// Credential provider type enum.
#[derive(Debug, Clone)]
pub enum CredentialProvider {
    /// Environment variable provider (RESTIC_PASSWORD, RESTIC_PASSWORD_COMMAND)
    Environment,
    /// Command-based provider (executes a command to get password)
    Command(String),
    /// Keyfile provider (reads from file)
    Keyfile(std::path::PathBuf),
}

impl CredentialProvider {
    /// Get the restic repository password.
    pub fn get_password(&self, config: &BackupConfig) -> BackupResult<String> {
        match self {
            CredentialProvider::Environment => Self::get_password_env(config),
            CredentialProvider::Command(cmd) => Self::get_password_command(cmd, config),
            CredentialProvider::Keyfile(dir) => Self::get_password_keyfile(dir, config),
        }
    }

    /// Store the restic repository password.
    pub fn store_password(&self, config: &BackupConfig, password: &str) -> BackupResult<()> {
        match self {
            CredentialProvider::Environment => Err(BackupError::CredentialStorage(
                "Environment provider does not support storing".to_string(),
            )),
            CredentialProvider::Command(_) => Err(BackupError::CredentialStorage(
                "Command provider does not support storing".to_string(),
            )),
            CredentialProvider::Keyfile(dir) => Self::store_password_keyfile(dir, config, password),
        }
    }

    /// Delete the stored password.
    pub fn delete_password(&self, config: &BackupConfig) -> BackupResult<()> {
        match self {
            CredentialProvider::Environment => Err(BackupError::CredentialStorage(
                "Environment provider does not support deletion".to_string(),
            )),
            CredentialProvider::Command(_) => Err(BackupError::CredentialStorage(
                "Command provider does not support deletion".to_string(),
            )),
            CredentialProvider::Keyfile(dir) => Self::delete_password_keyfile(dir, config),
        }
    }

    /// Get password from environment variables.
    fn get_password_env(_config: &BackupConfig) -> BackupResult<String> {
        // Try RESTIC_PASSWORD first
        if let Ok(password) = std::env::var("RESTIC_PASSWORD") {
            if !password.is_empty() {
                return Ok(password);
            }
        }

        // Try RESTIC_PASSWORD_COMMAND
        if let Ok(cmd) = std::env::var("RESTIC_PASSWORD_COMMAND") {
            use std::process::Command;
            let output = Command::new("sh")
                .arg("-c")
                .arg(&cmd)
                .output()
                .map_err(|e| BackupError::CredentialStorage(e.to_string()))?;

            if output.status.success() {
                let password = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !password.is_empty() {
                    return Ok(password);
                }
            }
        }

        Err(BackupError::InvalidCredentials(
            "No password in environment (RESTIC_PASSWORD or RESTIC_PASSWORD_COMMAND)".to_string(),
        ))
    }

    /// Get password by executing a command.
    fn get_password_command(cmd: &str, _config: &BackupConfig) -> BackupResult<String> {
        use std::process::Command;

        let output = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .output()
            .map_err(|e| {
                BackupError::CredentialStorage(format!("Failed to run password command: {}", e))
            })?;

        if !output.status.success() {
            return Err(BackupError::InvalidCredentials(format!(
                "Password command failed with exit code: {:?}",
                output.status.code()
            )));
        }

        let password = String::from_utf8_lossy(&output.stdout).trim().to_string();

        if password.is_empty() {
            return Err(BackupError::InvalidCredentials(
                "Password command returned empty password".to_string(),
            ));
        }

        Ok(password)
    }

    /// Get password from keyfile.
    fn get_password_keyfile(dir: &std::path::Path, config: &BackupConfig) -> BackupResult<String> {
        let path = Self::keyfile_path(dir, config);

        if !path.exists() {
            return Err(BackupError::InvalidCredentials(format!(
                "Keyfile not found: {}",
                path.display()
            )));
        }

        let password = std::fs::read_to_string(&path).map_err(|e| {
            BackupError::CredentialStorage(format!("Failed to read keyfile: {}", e))
        })?;

        Ok(password.trim().to_string())
    }

    /// Store password to keyfile.
    fn store_password_keyfile(
        dir: &std::path::Path,
        config: &BackupConfig,
        password: &str,
    ) -> BackupResult<()> {
        let path = Self::keyfile_path(dir, config);

        // Ensure directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                BackupError::CredentialStorage(format!("Failed to create keyfile directory: {}", e))
            })?;
        }

        std::fs::write(&path, password).map_err(|e| {
            BackupError::CredentialStorage(format!("Failed to write keyfile: {}", e))
        })?;

        // Set restrictive permissions (Unix only)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&path)?.permissions();
            perms.set_mode(0o600);
            std::fs::set_permissions(&path, perms)?;
        }

        Ok(())
    }

    /// Delete password keyfile.
    fn delete_password_keyfile(dir: &std::path::Path, config: &BackupConfig) -> BackupResult<()> {
        let path = Self::keyfile_path(dir, config);

        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| {
                BackupError::CredentialStorage(format!("Failed to delete keyfile: {}", e))
            })?;
        }

        Ok(())
    }

    /// Get the keyfile path for a given config.
    fn keyfile_path(dir: &std::path::Path, config: &BackupConfig) -> std::path::PathBuf {
        // Use repository ID or hash of path as filename
        let name = if !config.repository.expected_id.is_empty() {
            config.repository.expected_id.clone()
        } else {
            // Simple hash of repository path
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut hasher = DefaultHasher::new();
            config.backup.repository.hash(&mut hasher);
            format!("{:x}", hasher.finish())
        };

        dir.join(format!("{}.key", name))
    }
}

/// Composite credential provider (tries multiple providers in order).
#[derive(Clone, Default)]
pub struct CompositeCredentialProvider {
    providers: Vec<CredentialProvider>,
}

impl CompositeCredentialProvider {
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    pub fn add_provider(mut self, provider: CredentialProvider) -> Self {
        self.providers.push(provider);
        self
    }
}

impl CompositeCredentialProvider {
    /// Get password by trying all providers in order.
    pub fn get_password(&self, config: &BackupConfig) -> BackupResult<String> {
        for provider in &self.providers {
            match provider.get_password(config) {
                Ok(password) => return Ok(password),
                Err(e) => {
                    tracing::debug!("Credential provider failed: {}", e);
                    continue;
                }
            }
        }

        Err(BackupError::InvalidCredentials(
            "All credential providers failed".to_string(),
        ))
    }

    /// Store password using the first provider that supports it.
    pub fn store_password(&self, config: &BackupConfig, password: &str) -> BackupResult<()> {
        for provider in &self.providers {
            if provider.store_password(config, password).is_ok() {
                return Ok(());
            }
        }

        Err(BackupError::CredentialStorage(
            "No provider could store password".to_string(),
        ))
    }

    /// Delete password from all providers.
    pub fn delete_password(&self, config: &BackupConfig) -> BackupResult<()> {
        for provider in &self.providers {
            let _ = provider.delete_password(config);
        }
        Ok(())
    }
}
