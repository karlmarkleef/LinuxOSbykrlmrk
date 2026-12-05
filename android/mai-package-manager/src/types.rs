//! Shared types for MAI Package Manager
//!
//! This module contains all shared type definitions used across the package manager
//! and its backends (APK, Flatpak, AUR).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Package installation status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallStatus {
    Pending,
    Downloading,
    Verifying,
    Installing,
    Installed,
    Failed,
    Removed,
}

/// Package information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub version_code: i32,
    pub description: String,
    pub summary: String,
    pub icon_url: Option<String>,
    pub developer: String,
    pub developer_url: Option<String>,
    pub license: String,
    pub size_bytes: u64,
    pub installed_size: u64,
    pub installed_date: Option<SystemTime>,
    pub update_available: bool,
    pub latest_version: Option<String>,
    pub architecture: Architecture,
    pub min_sdk_version: i32,
    pub target_sdk_version: i32,
    pub permissions: Vec<String>,
    pub features: Vec<String>,
    pub screenshots: Vec<String>,
    pub rating: Option<f32>,
    pub review_count: u32,
    pub installed: bool,
    pub source: PackageSource,
    pub update_date: Option<SystemTime>,
    pub signature: Option<String>,
    pub signatures: Vec<String>,
    pub installed_path: Option<PathBuf>,
    pub apk_path: Option<PathBuf>,
}

impl Default for PackageInfo {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            version: String::new(),
            version_code: 0,
            description: String::new(),
            summary: String::new(),
            icon_url: None,
            developer: String::new(),
            developer_url: None,
            license: String::new(),
            size_bytes: 0,
            installed_size: 0,
            installed_date: None,
            update_available: false,
            latest_version: None,
            architecture: Architecture::X86_64,
            min_sdk_version: 21,
            target_sdk_version: 33,
            permissions: Vec::new(),
            features: Vec::new(),
            screenshots: Vec::new(),
            rating: None,
            review_count: 0,
            installed: false,
            source: PackageSource::Unknown,
            update_date: None,
            signature: None,
            signatures: Vec::new(),
            installed_path: None,
            apk_path: None,
        }
    }
}

/// Package architecture
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Architecture {
    X86_64,
    Arm64,
    ArmV7,
    X86,
    Universal,
}

impl Default for Architecture {
    fn default() -> Self {
        Architecture::X86_64
    }
}

/// Package source
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PackageSource {
    OfficialRepository,
    ThirdPartyRepository,
    Flatpak,
    AUR,
    Local,
    Unknown,
}

impl Default for PackageSource {
    fn default() -> Self {
        PackageSource::Unknown
    }
}

/// Package installation progress
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallProgress {
    pub package_id: String,
    pub status: InstallStatus,
    pub progress_percent: f32,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub current_file: String,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub error: Option<String>,
}

/// Package manager configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManagerConfig {
    pub repositories: Vec<Repository>,
    pub cache_dir: PathBuf,
    pub install_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub max_concurrent_downloads: usize,
    pub max_concurrent_installs: usize,
    pub verify_signatures: bool,
    pub allow_untrusted: bool,
    pub auto_update: bool,
    pub update_interval_hours: u64,
    pub cache_ttl_hours: u64,
    pub max_cache_size_mb: u64,
    pub parallel_downloads: usize,
    pub allow_downgrade: bool,
    pub auto_remove_orphans: bool,
}

impl Default for PackageManagerConfig {
    fn default() -> Self {
        Self {
            repositories: Vec::new(),
            cache_dir: PathBuf::from("/var/cache/mai-packages"),
            install_dir: PathBuf::from("/var/lib/mai-packages"),
            temp_dir: PathBuf::from("/tmp/mai-packages"),
            max_concurrent_downloads: 4,
            max_concurrent_installs: 2,
            verify_signatures: true,
            allow_untrusted: false,
            auto_update: false,
            update_interval_hours: 24,
            cache_ttl_hours: 168, // 1 week
            max_cache_size_mb: 2048,
            parallel_downloads: 4,
            allow_downgrade: false,
            auto_remove_orphans: true,
        }
    }
}

/// Package repository
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repository {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub priority: i32,
    pub gpg_key: Option<String>,
    pub architecture: Vec<Architecture>,
    pub components: Vec<String>,
}

impl Default for Repository {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            enabled: true,
            priority: 0,
            gpg_key: None,
            architecture: vec![Architecture::X86_64, Architecture::Arm64],
            components: vec!["main".to_string()],
        }
    }
}

/// Package installation request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallRequest {
    pub package_ids: Vec<String>,
    pub source: Option<PackageSource>,
    pub version: Option<String>,
    pub force_reinstall: bool,
    pub ignore_dependencies: bool,
    pub dry_run: bool,
    pub no_recommends: bool,
    pub allow_downgrade: bool,
    pub target_dir: Option<PathBuf>,
}

impl Default for InstallRequest {
    fn default() -> Self {
        Self {
            package_ids: Vec::new(),
            source: None,
            version: None,
            force_reinstall: false,
            ignore_dependencies: false,
            dry_run: false,
            no_recommends: false,
            allow_downgrade: false,
            target_dir: None,
        }
    }
}

/// Package removal request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveRequest {
    pub package_ids: Vec<String>,
    pub remove_dependencies: bool,
    pub purge_config: bool,
    pub dry_run: bool,
}

impl Default for RemoveRequest {
    fn default() -> Self {
        Self {
            package_ids: Vec::new(),
            remove_dependencies: false,
            purge_config: false,
            dry_run: false,
        }
    }
}

/// Package search query
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub query: String,
    pub category: Option<String>,
    pub architecture: Option<Architecture>,
    pub source: Option<PackageSource>,
    pub installed_only: bool,
    pub updates_only: bool,
    pub limit: usize,
    pub offset: usize,
    pub sort_by: SearchSort,
    pub sort_order: SortOrder,
}

impl Default for SearchQuery {
    fn default() -> Self {
        Self {
            query: String::new(),
            category: None,
            architecture: None,
            source: None,
            installed_only: false,
            updates_only: false,
            limit: 50,
            offset: 0,
            sort_by: SearchSort::Relevance,
            sort_order: SortOrder::Descending,
        }
    }
}

/// Search sort options
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchSort {
    Relevance,
    Name,
    Version,
    Rating,
    Downloads,
    Size,
    Date,
}

impl Default for SearchSort {
    fn default() -> Self {
        SearchSort::Relevance
    }
}

/// Sort order
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    Ascending,
    Descending,
}

impl Default for SortOrder {
    fn default() -> Self {
        SortOrder::Descending
    }
}

/// Package search result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub packages: Vec<PackageInfo>,
    pub total_results: usize,
    pub page: usize,
    pub per_page: usize,
    pub total_pages: usize,
}

/// Package manager state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManagerState {
    pub locked: bool,
    pub lock_owner: Option<String>,
    pub last_update: Option<SystemTime>,
    pub pending_operations: Vec<PendingOperation>,
    pub cache_size_bytes: u64,
    pub database_version: u32,
}

/// Pending operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingOperation {
    pub id: Uuid,
    pub operation_type: OperationType,
    pub package_id: String,
    pub status: OperationStatus,
    pub progress: f32,
    pub started_at: SystemTime,
    pub updated_at: SystemTime,
    pub error: Option<String>,
}

/// Operation type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationType {
    Install,
    Remove,
    Update,
    Purge,
    Upgrade,
    Downgrade,
    Configure,
    Verify,
    Clean,
    Autoremove,
}

impl Default for OperationType {
    fn default() -> Self {
        OperationType::Install
    }
}

/// Operation status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl Default for OperationStatus {
    fn default() -> Self {
        OperationStatus::Pending
    }
}
