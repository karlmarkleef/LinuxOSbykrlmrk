//! Waydroid Adapter Data Models

use serde::{Deserialize, Serialize};
use std::time::SystemTime;

/// Session state as reported by Waydroid
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    /// Session is stopped
    #[default]
    Stopped,
    /// Session is starting
    Starting,
    /// Session is running (Android booted)
    Running,
    /// Session is stopping
    Stopping,
    /// Session encountered an error
    Failed,
    /// Unknown state
    Unknown,
}

impl SessionState {
    pub fn is_running(&self) -> bool {
        matches!(self, SessionState::Running)
    }

    pub fn is_transitional(&self) -> bool {
        matches!(self, SessionState::Starting | SessionState::Stopping)
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, SessionState::Stopped | SessionState::Failed)
    }
}

/// Session status with details
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStatus {
    pub state: SessionState,
    /// Container state reported by `waydroid status` (`RUNNING`, `STOPPED`,
    /// `FROZEN`), or `None` when omitted.
    #[serde(default)]
    pub container_state: Option<String>,
    pub container_name: Option<String>,
    pub container_pid: Option<u32>,
    pub started_at: Option<SystemTime>,
    /// `None` means Waydroid's CLI did not report this component's readiness.
    pub binder_ready: Option<bool>,
    pub android_booted: Option<bool>,
    pub surfaceflinger_ready: Option<bool>,
    pub package_manager_ready: Option<bool>,
}

/// Application information from Waydroid
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppInfo {
    pub package_name: String,
    pub label: String,
    pub version_name: String,
    pub version_code: i32,
    pub installed: bool,
    #[serde(default)]
    pub icon_path: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub native_abi: Vec<String>,
    #[serde(default)]
    pub min_sdk_version: Option<i32>,
    #[serde(default)]
    pub target_sdk_version: Option<i32>,
}

/// Installed package state reported by Android Package Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPackage {
    pub package_name: String,
    pub version_code: Option<i64>,
}

/// A launcher activity resolved by Android Package Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherActivity {
    pub package_name: String,
    pub activity_name: String,
}

/// APK Installation result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallResult {
    pub success: bool,
    pub package_name: String,
    pub version_name: Option<String>,
    pub version_code: Option<i32>,
    pub is_update: bool,
    pub output: String,
}

/// Application launch result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchResult {
    pub success: bool,
    pub package_name: String,
    pub activity_name: String,
    pub pid: Option<u32>,
    pub window_id: Option<u64>,
    pub output: String,
}

/// Waydroid version information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionInfo {
    pub version: String,
    pub android_version: String,
    pub lineageos_version: Option<String>,
    pub build_date: Option<String>,
    pub git_commit: Option<String>,
}

impl VersionInfo {
    /// Minimum supported Waydroid version
    const MIN_VERSION: &'static str = "1.4.0";

    /// Check if version is compatible
    pub fn check_compatibility(&self) -> crate::error::WaydroidResult<()> {
        if !self.is_compatible() {
            return Err(crate::error::WaydroidAdapterError::UnsupportedVersion {
                detected: self.version.clone(),
                minimum: Self::MIN_VERSION.to_string(),
            });
        }
        Ok(())
    }

    /// Check if version meets minimum requirement
    pub fn is_compatible(&self) -> bool {
        self.compare_version(Self::MIN_VERSION) >= 0
    }

    /// Compare version strings (semver-like)
    fn compare_version(&self, other: &str) -> i32 {
        let self_parts: Vec<u32> = self
            .version
            .split('.')
            .filter_map(|s| s.parse().ok())
            .collect();
        let other_parts: Vec<u32> = other.split('.').filter_map(|s| s.parse().ok()).collect();

        let max_len = self_parts.len().max(other_parts.len());
        for i in 0..max_len {
            let self_v = self_parts.get(i).copied().unwrap_or(0);
            let other_v = other_parts.get(i).copied().unwrap_or(0);
            match self_v.cmp(&other_v) {
                std::cmp::Ordering::Greater => return 1,
                std::cmp::Ordering::Less => return -1,
                std::cmp::Ordering::Equal => continue,
            }
        }
        0
    }
}

impl std::fmt::Display for VersionInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.version)
    }
}

/// Health status of Waydroid runtime
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthStatus {
    pub healthy: bool,
    pub binder: ComponentHealth,
    pub android_services: ComponentHealth,
    pub graphics: ComponentHealth,
    pub audio: ComponentHealth,
    pub network: ComponentHealth,
    pub storage: ComponentHealth,
    pub last_check: SystemTime,
    pub issues: Vec<String>,
}

impl Default for HealthStatus {
    fn default() -> Self {
        Self {
            healthy: false,
            binder: ComponentHealth::Unknown,
            android_services: ComponentHealth::Unknown,
            graphics: ComponentHealth::Unknown,
            audio: ComponentHealth::Unknown,
            network: ComponentHealth::Unknown,
            storage: ComponentHealth::Unknown,
            last_check: SystemTime::now(),
            issues: Vec::new(),
        }
    }
}

/// Individual component health
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentHealth {
    Healthy,
    Degraded,
    Unhealthy,
    Unknown,
    NotApplicable,
}

/// Runtime capability flags
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RuntimeCapabilities {
    pub gpu_acceleration: bool,
    pub hardware_video_decode: bool,
    pub hardware_video_encode: bool,
    pub camera: bool,
    pub microphone: bool,
    pub gps: bool,
    pub sensors: bool,
    pub bluetooth: bool,
    pub usb_passthrough: bool,
    pub multi_window: bool,
    pub clipboard_sync: bool,
    pub notification_sync: bool,
    pub file_sharing: bool,
    pub native_bridge: bool,
}

/// Waydroid container configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerConfig {
    pub name: String,
    pub image: String,
    pub architecture: String,
    pub memory_mb: u64,
    pub cpu_cores: u32,
    pub storage_gb: u64,
    pub gpu_mode: String,
    pub network_mode: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compatibility_check() {
        let v1 = VersionInfo {
            version: "1.6.3".to_string(),
            android_version: "13".to_string(),
            lineageos_version: Some("20".to_string()),
            build_date: None,
            git_commit: None,
        };
        assert!(v1.is_compatible());
        assert!(v1.check_compatibility().is_ok());

        let v2 = VersionInfo {
            version: "1.3.0".to_string(),
            android_version: "12".to_string(),
            lineageos_version: None,
            build_date: None,
            git_commit: None,
        };
        assert!(!v2.is_compatible());
        assert!(v2.check_compatibility().is_err());
    }

    #[test]
    fn session_state_methods() {
        assert!(SessionState::Running.is_running());
        assert!(!SessionState::Stopped.is_running());
        assert!(SessionState::Starting.is_transitional());
        assert!(SessionState::Stopping.is_transitional());
        assert!(SessionState::Stopped.is_terminal());
        assert!(SessionState::Failed.is_terminal());
    }
}
