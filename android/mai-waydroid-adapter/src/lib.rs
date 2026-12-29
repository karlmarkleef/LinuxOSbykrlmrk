//! MAI Waydroid Adapter - Waydroid CLI/DBus integration for Mark Linux
//!
//! This crate provides a clean abstraction over Waydroid's CLI and DBus interfaces,
//! enabling MAI to manage Android runtime lifecycle, application installation,
//! and system integration without directly invoking Waydroid commands.
//!
//! ## Design Principles
//!
//! - **Isolation**: All Waydroid CLI/DBus interaction is contained here
//! - **Version Compatibility**: Explicit version detection and capability negotiation
//! - **Error Normalization**: Waydroid-specific errors mapped to MAI error types
//! - **Testability**: Mock backend for offline unit testing
//! - **No LXC Management**: Waydroid owns the container; this crate only uses Waydroid APIs
//!
//! ## Supported Waydroid Versions
//!
//! Target: Waydroid 1.6.x (stable as of 2024), Android 13/LineageOS 20 base

pub mod broker;
pub mod cli;
pub mod display;
pub mod error;
pub mod health;
pub mod mock;
pub mod model;
pub mod multitasking;
pub mod native_bridge;
pub mod props;
pub mod runtime_orchestrator;
pub mod session;
pub mod version;

// Re-export key types for external consumers
pub use broker::BrokerClient;
pub use display::BrokerDisplayBackend;
pub use model::AppInfo;
pub use model::InstallResult;
pub use model::InstalledPackage;
pub use model::LaunchResult;
pub use model::LauncherActivity;
pub use model::SessionState;
pub use model::SessionStatus;
pub use model::VersionInfo;
pub use multitasking::BrokerMultitaskingBackend;
pub use native_bridge::{HostCpuInfo, HostCpuVendor, OverlayBridgeProbe};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tracing::info;

use crate::cli::WaydroidCli;
use crate::error::WaydroidAdapterError;
use crate::health::HealthMonitor;
use crate::model::*;
use crate::session::SessionManager;
use mai_core::AppId;

/// Result type for Waydroid adapter operations
pub type WaydroidResult<T> = Result<T, WaydroidAdapterError>;

/// Waydroid Adapter configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaydroidAdapterConfig {
    /// Path to waydroid CLI binary
    pub cli_path: PathBuf,
    /// Default timeout for CLI commands
    pub default_timeout: Duration,
    /// Whether to use mock backend (for testing)
    pub use_mock: bool,
    /// Mock backend configuration (only used when use_mock=true)
    pub mock_config: Option<MockConfig>,
    /// Health check interval
    pub health_check_interval: Duration,
    /// Startup timeout for waydroid session
    pub session_startup_timeout: Duration,
}

impl Default for WaydroidAdapterConfig {
    fn default() -> Self {
        Self {
            cli_path: PathBuf::from("waydroid"),
            default_timeout: Duration::from_secs(90),
            use_mock: false,
            mock_config: None,
            health_check_interval: Duration::from_secs(10),
            session_startup_timeout: Duration::from_secs(120),
        }
    }
}

/// Mock backend configuration for testing
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MockConfig {
    /// Simulate waydroid being installed
    pub waydroid_installed: bool,
    /// Simulate waydroid version
    pub version: String,
    /// Simulate session state
    pub session_state: SessionState,
    /// Simulate installed apps
    pub installed_apps: Vec<AppInfo>,
    /// Simulate command latency
    pub command_latency_ms: u64,
    /// Simulate failures
    pub fail_commands: Vec<String>,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Stopped,
            installed_apps: Vec::new(),
            command_latency_ms: 10,
            fail_commands: Vec::new(),
        }
    }
}

/// Main Waydroid Adapter entry point
pub struct WaydroidAdapter {
    config: WaydroidAdapterConfig,
    cli: Arc<dyn WaydroidCli>,
    session_mgr: Arc<SessionManager>,
    health_monitor: Arc<HealthMonitor>,
    version_info: Arc<RwLock<Option<VersionInfo>>>,
    initialized: Arc<RwLock<bool>>,
    waydroid_dir: Option<PathBuf>,
}

impl WaydroidAdapter {
    /// Create a new Waydroid Adapter with the given configuration
    pub async fn new(config: WaydroidAdapterConfig) -> WaydroidResult<Self> {
        let cli: Arc<dyn WaydroidCli> = if config.use_mock {
            let mock_config = config.mock_config.clone().unwrap_or_default();
            Arc::new(crate::mock::MockCli::new(mock_config))
        } else {
            Arc::new(crate::cli::RealCli::new(config.clone())?)
        };

        let session_mgr = Arc::new(SessionManager::new(cli.clone(), config.clone()));
        let health_monitor = Arc::new(HealthMonitor::new(cli.clone(), config.clone()));

        Ok(Self {
            config,
            cli,
            session_mgr,
            health_monitor,
            version_info: Arc::new(RwLock::new(None)),
            initialized: Arc::new(RwLock::new(false)),
            waydroid_dir: None,
        })
    }

    /// Override the on-disk Waydroid data directory (default `/var/lib/waydroid`)
    /// inspected by [`WaydroidAdapter::native_bridge_overlay_status`].
    pub fn with_waydroid_dir(mut self, waydroid_dir: PathBuf) -> Self {
        self.waydroid_dir = Some(waydroid_dir);
        self
    }

    fn effective_waydroid_dir(&self) -> Option<&Path> {
        if let Some(ref dir) = self.waydroid_dir {
            return Some(dir.as_path());
        }
        if !self.config.use_mock && self.config.cli_path == Path::new("/usr/bin/waydroid") {
            return Some(Path::new(crate::native_bridge::DEFAULT_WAYDROID_DATA_DIR));
        }
        None
    }

    /// Initialize the adapter: detect Waydroid installation and version
    pub async fn initialize(&self) -> WaydroidResult<()> {
        let mut initialized = self.initialized.write().await;
        if *initialized {
            return Ok(());
        }

        // Detect Waydroid version
        let version = self.cli.get_version().await?;
        info!("Detected Waydroid version: {}", version);

        // Validate version compatibility
        version.check_compatibility()?;

        // Store version info
        *self.version_info.write().await = Some(version);

        // Initialize session manager
        self.session_mgr.initialize().await?;

        *initialized = true;
        info!("Waydroid Adapter initialized successfully");
        Ok(())
    }

    /// Check if Waydroid is available and compatible
    pub async fn is_available(&self) -> bool {
        self.cli.is_available().await
    }

    /// Get the detected Waydroid version info
    pub async fn version_info(&self) -> Option<VersionInfo> {
        self.version_info.read().await.clone()
    }

    /// Get session manager for lifecycle operations
    pub fn session(&self) -> &Arc<SessionManager> {
        &self.session_mgr
    }

    /// Get health monitor for runtime diagnostics
    pub fn health(&self) -> &Arc<HealthMonitor> {
        &self.health_monitor
    }

    /// Install an APK via Waydroid
    pub async fn install_apk(&self, apk_path: &Path) -> WaydroidResult<InstallResult> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.install_apk(apk_path).await
    }

    /// Remove an application via Waydroid
    pub async fn remove_app(&self, package_name: &str) -> WaydroidResult<()> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.remove_app(package_name).await
    }

    /// Launch an application via Waydroid
    pub async fn launch_app(&self, app_id: &AppId) -> WaydroidResult<LaunchResult> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.launch_app(app_id).await
    }

    /// Request Waydroid's full Android launcher UI.
    ///
    /// Waydroid does not confirm window creation; callers must treat
    /// [`WaydroidAdapterError::OperationUnconfirmed`] as request acceptance
    /// with unconfirmed UI completion rather than a confirmed desktop window.
    pub async fn show_full_ui(&self) -> WaydroidResult<()> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.show_full_ui().await
    }

    /// List installed applications
    pub async fn list_apps(&self) -> WaydroidResult<Vec<AppInfo>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.list_apps().await
    }

    /// Get application info by package name
    pub async fn get_app_info(&self, package_name: &str) -> WaydroidResult<Option<AppInfo>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.get_app_info(package_name).await
    }

    /// Query exact package installation state from Android Package Manager.
    pub async fn query_installed_package(
        &self,
        package_name: &str,
    ) -> WaydroidResult<Option<InstalledPackage>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.query_installed_package(package_name).await
    }

    /// List packages reported by Android Package Manager for user 0.
    pub async fn list_installed_packages(&self) -> WaydroidResult<Vec<InstalledPackage>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.list_installed_packages().await
    }

    /// Query Android Package Manager for installed MAIN/LAUNCHER components.
    pub async fn list_launcher_activities(&self) -> WaydroidResult<Vec<LauncherActivity>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.list_launcher_activities().await
    }

    /// Get Waydroid property
    pub async fn get_prop(&self, key: &str) -> WaydroidResult<Option<String>> {
        self.ensure_initialized().await?;
        if self.cli.uses_broker() && crate::broker::is_broker_get_prop_allowlisted(key) {
            self.session_mgr.ensure_session_running().await?;
        }
        self.cli.get_prop(key).await
    }

    /// Set Waydroid property
    pub async fn set_prop(&self, key: &str, value: &str) -> WaydroidResult<()> {
        self.ensure_initialized().await?;
        self.cli.set_prop(key, value).await
    }

    /// Query the signing certificate SHA-256 of an installed package (via broker when active).
    pub async fn query_package_signer(&self, package: &str) -> WaydroidResult<Option<String>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.query_package_signer(package).await
    }

    /// Launch a resolved Android package/activity component, returning a
    /// confirmed PID when available via broker `am_start` + `pidof`.
    pub async fn launch_component(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> WaydroidResult<Option<u32>> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        self.cli.launch_component(package, activity).await
    }

    /// Query optional container/binder telemetry via broker.
    pub async fn query_runtime_telemetry(&self) -> WaydroidResult<Option<serde_json::Value>> {
        self.ensure_initialized().await?;
        self.cli.query_runtime_telemetry().await
    }

    /// Inspect on-disk Waydroid Native Bridge overlay integrity when a
    /// Waydroid data directory is configured and present.
    ///
    /// Returns `None` in mock mode or when the configured Waydroid overlay
    /// directory and `waydroid.cfg` do not exist.
    pub fn native_bridge_overlay_status(&self) -> Option<crate::native_bridge::OverlayBridgeProbe> {
        let dir = self.effective_waydroid_dir()?;
        if !dir.join("overlay").join("system").is_dir() && !dir.join("waydroid.cfg").is_file() {
            return None;
        }
        Some(crate::native_bridge::probe_overlay_bridge(dir))
    }

    /// Inspect ARM32/ARM64 Native Bridge (`libndk` / `libhoudini` / `teto`)
    /// status independently per ABI, enriching with on-disk overlay integrity
    /// when a configured Waydroid overlay directory is present.
    pub async fn native_bridge_status(
        &self,
    ) -> WaydroidResult<crate::native_bridge::NativeBridgeStatus> {
        self.ensure_initialized().await?;
        self.session_mgr.ensure_session_running().await?;
        let mut status = crate::native_bridge::detect_native_bridge(self.cli.as_ref()).await?;
        if let Some(probe) = self.native_bridge_overlay_status() {
            for issue in &probe.issues {
                if !status.issues.contains(issue) {
                    status.issues.push(issue.clone());
                }
            }
            status.overlay_probe = Some(probe);
        }
        Ok(status)
    }

    /// Get full runtime status
    pub async fn runtime_status(&self) -> WaydroidResult<RuntimeStatus> {
        self.ensure_initialized().await?;
        let session_status = self.session_mgr.status().await?;
        let health = self
            .health_monitor
            .evaluate_session_status(&session_status)
            .await;
        let version = self.version_info.read().await.clone();

        Ok(RuntimeStatus {
            version,
            session: session_status,
            health,
            timestamp: std::time::SystemTime::now(),
        })
    }

    /// Shutdown the adapter and optionally stop the Waydroid session
    pub async fn shutdown(&self, stop_session: bool) -> WaydroidResult<()> {
        if stop_session {
            self.session_mgr.stop().await?;
        }
        self.health_monitor.stop().await;
        Ok(())
    }

    async fn ensure_initialized(&self) -> WaydroidResult<()> {
        if !*self.initialized.read().await {
            return Err(WaydroidAdapterError::NotInitialized);
        }
        Ok(())
    }
}

/// Runtime status snapshot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeStatus {
    pub version: Option<VersionInfo>,
    pub session: SessionStatus,
    pub health: HealthStatus,
    pub timestamp: std::time::SystemTime,
}

/// Waydroid Adapter trait for dependency injection
#[async_trait]
pub trait WaydroidAdapterTrait: Send + Sync {
    async fn initialize(&self) -> WaydroidResult<()>;
    async fn is_available(&self) -> bool;
    async fn version_info(&self) -> Option<VersionInfo>;
    async fn install_apk(&self, apk_path: &Path) -> WaydroidResult<InstallResult>;
    async fn remove_app(&self, package_name: &str) -> WaydroidResult<()>;
    async fn launch_app(&self, app_id: &AppId) -> WaydroidResult<LaunchResult>;
    async fn show_full_ui(&self) -> WaydroidResult<()>;
    async fn list_apps(&self) -> WaydroidResult<Vec<AppInfo>>;
    async fn get_app_info(&self, package_name: &str) -> WaydroidResult<Option<AppInfo>>;
    async fn query_installed_package(
        &self,
        package_name: &str,
    ) -> WaydroidResult<Option<InstalledPackage>>;
    async fn list_installed_packages(&self) -> WaydroidResult<Vec<InstalledPackage>>;
    async fn list_launcher_activities(&self) -> WaydroidResult<Vec<LauncherActivity>>;
    async fn get_prop(&self, key: &str) -> WaydroidResult<Option<String>>;
    async fn set_prop(&self, key: &str, value: &str) -> WaydroidResult<()>;
    async fn query_package_signer(&self, _package: &str) -> WaydroidResult<Option<String>> {
        Ok(None)
    }
    async fn launch_component(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> WaydroidResult<Option<u32>> {
        let app_id = AppId::new(
            package.to_string(),
            activity.unwrap_or_default().to_string(),
        );
        let launched = self.launch_app(&app_id).await?;
        Ok(launched.pid)
    }
    async fn query_runtime_telemetry(&self) -> WaydroidResult<Option<serde_json::Value>> {
        Ok(None)
    }
    async fn runtime_status(&self) -> WaydroidResult<RuntimeStatus>;
    async fn start_session(&self) -> WaydroidResult<()>;
    async fn stop_session(&self) -> WaydroidResult<()>;
    async fn shutdown(&self, stop_session: bool) -> WaydroidResult<()>;
}

#[async_trait]
impl WaydroidAdapterTrait for WaydroidAdapter {
    async fn initialize(&self) -> WaydroidResult<()> {
        self.initialize().await
    }

    async fn is_available(&self) -> bool {
        self.is_available().await
    }

    async fn version_info(&self) -> Option<VersionInfo> {
        self.version_info().await
    }

    async fn install_apk(&self, apk_path: &Path) -> WaydroidResult<InstallResult> {
        self.install_apk(apk_path).await
    }

    async fn remove_app(&self, package_name: &str) -> WaydroidResult<()> {
        self.remove_app(package_name).await
    }

    async fn launch_app(&self, app_id: &AppId) -> WaydroidResult<LaunchResult> {
        self.launch_app(app_id).await
    }

    async fn show_full_ui(&self) -> WaydroidResult<()> {
        self.show_full_ui().await
    }

    async fn list_apps(&self) -> WaydroidResult<Vec<AppInfo>> {
        self.list_apps().await
    }

    async fn get_app_info(&self, package_name: &str) -> WaydroidResult<Option<AppInfo>> {
        self.get_app_info(package_name).await
    }

    async fn query_installed_package(
        &self,
        package_name: &str,
    ) -> WaydroidResult<Option<InstalledPackage>> {
        self.query_installed_package(package_name).await
    }

    async fn list_installed_packages(&self) -> WaydroidResult<Vec<InstalledPackage>> {
        self.list_installed_packages().await
    }

    async fn list_launcher_activities(&self) -> WaydroidResult<Vec<LauncherActivity>> {
        self.list_launcher_activities().await
    }

    async fn get_prop(&self, key: &str) -> WaydroidResult<Option<String>> {
        self.get_prop(key).await
    }

    async fn set_prop(&self, key: &str, value: &str) -> WaydroidResult<()> {
        self.set_prop(key, value).await
    }

    async fn query_package_signer(&self, package: &str) -> WaydroidResult<Option<String>> {
        self.query_package_signer(package).await
    }

    async fn launch_component(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> WaydroidResult<Option<u32>> {
        self.launch_component(package, activity).await
    }

    async fn query_runtime_telemetry(&self) -> WaydroidResult<Option<serde_json::Value>> {
        self.query_runtime_telemetry().await
    }

    async fn runtime_status(&self) -> WaydroidResult<RuntimeStatus> {
        self.runtime_status().await
    }

    async fn start_session(&self) -> WaydroidResult<()> {
        self.session().ensure_session_running().await
    }

    async fn stop_session(&self) -> WaydroidResult<()> {
        self.session().stop().await
    }

    async fn shutdown(&self, stop_session: bool) -> WaydroidResult<()> {
        self.shutdown(stop_session).await
    }
}

pub use self::runtime_orchestrator::{
    DesiredState, ObservedState, OrchestratorConfig, OrchestratorError, OrchestratorEvent,
    OrchestratorState, RuntimeOrchestrator,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn adapter_creates_with_mock_backend() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig::default()),
            ..Default::default()
        };

        let adapter = WaydroidAdapter::new(config).await.unwrap();
        assert!(!*adapter.initialized.read().await);
    }

    #[tokio::test]
    async fn mock_adapter_initializes_successfully() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                ..Default::default()
            }),
            ..Default::default()
        };

        let adapter = WaydroidAdapter::new(config).await.unwrap();
        adapter.initialize().await.unwrap();
        assert!(*adapter.initialized.read().await);
        assert!(adapter.is_available().await);
    }

    #[tokio::test]
    async fn mock_adapter_fails_on_missing_waydroid() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig {
                waydroid_installed: false,
                ..Default::default()
            }),
            ..Default::default()
        };

        let adapter = WaydroidAdapter::new(config).await.unwrap();
        let result = adapter.initialize().await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn mock_adapter_lists_apps() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                installed_apps: vec![AppInfo {
                    package_name: "com.example.app".to_string(),
                    label: "Example App".to_string(),
                    version_name: "1.0".to_string(),
                    version_code: 1,
                    installed: true,
                    icon_path: None,
                    min_sdk_version: None,
                    native_abi: vec![],
                    target_sdk_version: None,
                    permissions: vec![],
                }],
                ..Default::default()
            }),
            ..Default::default()
        };

        let adapter = WaydroidAdapter::new(config).await.unwrap();
        adapter.initialize().await.unwrap();

        let apps = adapter.list_apps().await.unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].package_name, "com.example.app");
    }

    #[tokio::test]
    async fn mock_adapter_installs_apk() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                ..Default::default()
            }),
            ..Default::default()
        };

        let adapter = WaydroidAdapter::new(config).await.unwrap();
        adapter.initialize().await.unwrap();

        let result = adapter
            .install_apk(&PathBuf::from("/test/app.apk"))
            .await
            .unwrap();
        assert!(result.success);
        assert_eq!(result.package_name, "app");
    }

    #[tokio::test]
    async fn mock_adapter_launches_app() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                installed_apps: vec![AppInfo {
                    package_name: "com.example.app".to_string(),
                    label: "Example App".to_string(),
                    version_name: "1.0".to_string(),
                    version_code: 1,
                    installed: true,
                    icon_path: None,
                    min_sdk_version: None,
                    native_abi: vec![],
                    target_sdk_version: None,
                    permissions: vec![],
                }],
                ..Default::default()
            }),
            ..Default::default()
        };

        let adapter = WaydroidAdapter::new(config).await.unwrap();
        adapter.initialize().await.unwrap();

        let app_id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        let result = adapter.launch_app(&app_id).await.unwrap();
        assert!(result.success);
    }

    #[tokio::test]
    async fn adapter_wires_overlay_bridge_probe_without_breaking_mock_defaults() {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                ..Default::default()
            }),
            ..Default::default()
        };

        // Default mock adapter must not probe host /var/lib/waydroid.
        let default_mock = WaydroidAdapter::new(config.clone()).await.unwrap();
        default_mock.initialize().await.unwrap();
        assert!(default_mock.native_bridge_overlay_status().is_none());
        let default_status = default_mock.native_bridge_status().await.unwrap();
        assert!(default_status.overlay_probe.is_none());

        // Explicitly configured Waydroid dir wires probe_overlay_bridge into adapter diagnostics.
        let dir = tempfile::tempdir().unwrap();
        let sys = dir.path().join("overlay").join("system");
        std::fs::create_dir_all(sys.join("lib64")).unwrap();
        std::fs::write(
            dir.path().join("waydroid.cfg"),
            "[waydroid]\nmount_overlays = False\n",
        )
        .unwrap();
        let mut elf64_x86_64 = [0u8; 20];
        elf64_x86_64[0..4].copy_from_slice(b"\x7fELF");
        elf64_x86_64[4] = 2;
        elf64_x86_64[5] = 1;
        elf64_x86_64[18..20].copy_from_slice(&62u16.to_le_bytes());
        std::fs::write(sys.join("lib64/libberberis_arm64.so"), elf64_x86_64).unwrap();

        let wired = WaydroidAdapter::new(config)
            .await
            .unwrap()
            .with_waydroid_dir(dir.path().to_path_buf());
        wired.initialize().await.unwrap();

        let probe = wired
            .native_bridge_overlay_status()
            .expect("configured overlay directory should be probed");
        assert!(probe.overlay_present);
        assert_eq!(probe.mount_overlays_enabled, Some(false));
        assert_eq!(
            probe.detected_kinds,
            vec![crate::native_bridge::NativeBridgeKind::Teto]
        );
        assert!(probe.arm64_library_valid);

        let enriched = wired.native_bridge_status().await.unwrap();
        assert_eq!(enriched.overlay_probe, Some(probe));
        assert!(
            enriched
                .issues
                .iter()
                .any(|i| i.contains("mount_overlays=False")),
            "expected overlay issue merged into status: {:?}",
            enriched.issues
        );
    }
}
