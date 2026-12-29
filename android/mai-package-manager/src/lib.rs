//! MAI Package Manager - APK installation, removal, and updates for Mark Linux
//!
//! This crate provides package management for Android applications on Mark Linux,
// integrating with the existing apk-installer crate and extending it with
// Flatpak and AUR support.

pub mod apk_installer;
pub mod aur_backend;
pub mod flatpak_backend;
pub mod service;
pub mod transaction;
pub mod types;
pub mod waydroid_backend;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use anyhow::Result;
use thiserror::Error;
use tokio::sync::RwLock;
use uuid::Uuid;

// Re-export shared types
pub use types::*;

// Re-export the transaction coordinator so callers do not need deep paths.
pub use transaction::{
    ApkInspection, PackageBackend, PackageTransactionManager, Reconciliation, RecoveryReport,
    TransactionAuthorization, TransactionOperation, TransactionPolicy, UninstallOutcome,
    VerificationReport,
};

pub use service::{
    LaunchRequestOutcome, MaiPackageService, MaiPackageServiceConfig, ServiceDiagnostics,
};
pub use waydroid_backend::{WaydroidPackageBackend, WaydroidValidationBackend};

/// Result type for package manager operations
pub type PackageManagerResult<T> = Result<T, PackageManagerError>;

/// Package manager specific errors
#[derive(Error, Debug)]
pub enum PackageManagerError {
    #[error("Package not found: {0}")]
    PackageNotFound(String),

    #[error("Package already installed: {0}")]
    PackageAlreadyInstalled(String),

    #[error("Dependency resolution failed: {0}")]
    DependencyResolutionFailed(String),

    #[error("Insufficient disk space: need {needed} bytes, have {available} bytes")]
    InsufficientDiskSpace { needed: u64, available: u64 },

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Network error: {0}")]
    NetworkError(#[from] reqwest::Error),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Checksum mismatch for {package}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        package: String,
        expected: String,
        actual: String,
    },

    #[error("Invalid package: {0}")]
    InvalidPackage(String),

    #[error("Installation failed: {0}")]
    InstallationFailed(String),

    #[error("Removal failed: {0}")]
    RemovalFailed(String),

    #[error("Verification failed: {0}")]
    VerificationFailed(String),

    #[error("Lock error: {0}")]
    LockError(String),

    #[error("Transaction failed: {0}")]
    TransactionFailed(String),

    #[error("Database error: {0}")]
    DatabaseError(String),

    #[error("Checksum verification failed for {file}: expected {expected}, got {actual}")]
    ChecksumVerificationFailed {
        file: String,
        expected: String,
        actual: String,
    },

    #[error("Repository not found: {0}")]
    RepositoryNotFound(String),

    #[error("Package conflict: {0} conflicts with {1}")]
    PackageConflict(String, String),

    #[error("Unsupported architecture: {0}")]
    UnsupportedArchitecture(String),

    #[error("Downgrade not allowed: {0}")]
    DowngradeNotAllowed(String),

    #[error("Installation cancelled by user")]
    Cancelled,

    #[error("Timeout: {0}")]
    Timeout(String),
}

/// Package manager main struct
///
/// The high-level install/remove pipeline is not implemented yet. State that
/// only that pipeline would use is retained but intentionally unread, so the
/// dead-code lint is silenced instead of deleting future integration points.
pub struct PackageManager {
    #[allow(dead_code)]
    config: PackageManagerConfig,
    installed_packages: Arc<RwLock<HashMap<String, PackageInfo>>>,
    available_packages: Arc<RwLock<HashMap<String, PackageInfo>>>,
    #[allow(dead_code)]
    operations: Arc<RwLock<HashMap<Uuid, PendingOperation>>>,
    #[allow(dead_code)]
    repositories: Arc<RwLock<Vec<Repository>>>,
    #[allow(dead_code)]
    download_semaphore: Arc<tokio::sync::Semaphore>,
    #[allow(dead_code)]
    install_semaphore: Arc<tokio::sync::Semaphore>,
    #[allow(dead_code)]
    next_operation_id: AtomicU64,
}

impl PackageManager {
    pub fn new(config: PackageManagerConfig) -> Self {
        Self {
            config,
            installed_packages: Arc::new(RwLock::new(HashMap::new())),
            available_packages: Arc::new(RwLock::new(HashMap::new())),
            operations: Arc::new(RwLock::new(HashMap::new())),
            repositories: Arc::new(RwLock::new(Vec::new())),
            download_semaphore: Arc::new(tokio::sync::Semaphore::new(4)),
            install_semaphore: Arc::new(tokio::sync::Semaphore::new(2)),
            next_operation_id: AtomicU64::new(1),
        }
    }

    /// Initialize the package manager
    pub async fn initialize(&mut self) -> Result<(), PackageManagerError> {
        // Load installed packages database
        self.load_installed_packages().await?;

        // Load repository metadata
        self.refresh_repositories().await?;

        // Start background tasks
        self.start_background_tasks().await?;

        Ok(())
    }

    /// Install packages.
    ///
    /// This high-level pipeline is not implemented. It previously reported
    /// success without downloading or installing anything. Use
    /// [`PackageTransactionManager`] with an
    /// [`ApkInstaller`](crate::apk_installer::ApkInstaller) backend instead.
    pub async fn install(
        &self,
        _request: InstallRequest,
    ) -> Result<Vec<InstallProgress>, PackageManagerError> {
        Err(PackageManagerError::InstallationFailed(
            "the high-level PackageManager install pipeline is not implemented; use PackageTransactionManager with ApkInstaller".to_string(),
        ))
    }

    /// Remove packages
    ///
    /// Not implemented. Returns an explicit error instead of an empty success
    /// list. Use [`PackageTransactionManager::uninstall`].
    pub async fn remove(
        &self,
        _request: RemoveRequest,
    ) -> Result<Vec<InstallProgress>, PackageManagerError> {
        Err(PackageManagerError::RemovalFailed(
            "the high-level PackageManager removal pipeline is not implemented; use PackageTransactionManager::uninstall".to_string(),
        ))
    }

    /// Search packages
    pub async fn search(&self, query: SearchQuery) -> Result<SearchResult, PackageManagerError> {
        // Implementation would search repositories
        Ok(SearchResult {
            packages: Vec::new(),
            total_results: 0,
            page: 0,
            per_page: query.limit,
            total_pages: 0,
        })
    }

    /// Show package details
    ///
    /// Only packages already known to this instance can be returned. Unknown
    /// packages produce an explicit error instead of a fabricated default.
    pub async fn show(&self, package_id: &str) -> Result<PackageInfo, PackageManagerError> {
        self.get_package_info(package_id).await
    }

    /// List installed packages
    pub async fn list_installed(&self) -> Result<Vec<PackageInfo>, PackageManagerError> {
        let installed = self.installed_packages.read().await;
        Ok(installed.values().cloned().collect())
    }

    /// Update package database
    pub async fn update_database(&self) -> Result<(), PackageManagerError> {
        self.refresh_repositories().await?;
        Ok(())
    }

    /// Upgrade all packages
    pub async fn upgrade(&self) -> Result<Vec<InstallProgress>, PackageManagerError> {
        let installed = self.list_installed().await?;
        let package_ids: Vec<String> = installed.iter().map(|p| p.id.clone()).collect();

        let request = InstallRequest {
            package_ids,
            ..Default::default()
        };

        self.install(request).await
    }

    /// Clean cache
    pub async fn clean_cache(&self) -> Result<u64, PackageManagerError> {
        // Clean package cache
        Ok(0)
    }

    /// Verify package integrity
    ///
    /// No integrity/verification backend is wired into this high-level
    /// orchestrator, so this fails closed. Use
    /// [`PackageTransactionManager::verify`] to compare package-manager state
    /// with the Registry, and the APK inspector for file integrity.
    pub async fn verify(&self, _package_id: &str) -> Result<bool, PackageManagerError> {
        Err(PackageManagerError::VerificationFailed(
            "no package verification backend is configured for the high-level PackageManager; use PackageTransactionManager::verify or inspect the APK directly".to_string(),
        ))
    }

    /// Get package info
    pub async fn get_package_info(
        &self,
        package_id: &str,
    ) -> Result<PackageInfo, PackageManagerError> {
        // Check installed first
        if let Some(pkg) = self.installed_packages.read().await.get(package_id) {
            return Ok(pkg.clone());
        }

        // Check available
        if let Some(pkg) = self.available_packages.read().await.get(package_id) {
            return Ok(pkg.clone());
        }

        Err(PackageManagerError::PackageNotFound(package_id.to_string()))
    }

    async fn refresh_repositories(&self) -> Result<(), PackageManagerError> {
        // Refresh repository metadata
        Ok(())
    }

    async fn start_background_tasks(&self) -> Result<(), PackageManagerError> {
        // Start background tasks (update checker, cache cleanup, etc.)
        Ok(())
    }

    async fn load_installed_packages(&self) -> Result<(), PackageManagerError> {
        // Load installed packages from database
        Ok(())
    }
}

impl Default for PackageManager {
    fn default() -> Self {
        Self::new(PackageManagerConfig::default())
    }
}
