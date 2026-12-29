//! Mock Waydroid CLI for Testing

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use parking_lot::RwLock;
use tokio::time::sleep;
use tracing::debug;

use crate::MockConfig;
use crate::cli::{SessionManagerTrait, WaydroidCli};
use crate::error::WaydroidAdapterError;
use crate::model::*;
use mai_core::AppId;

/// Mock Waydroid CLI for testing
pub struct MockCli {
    config: RwLock<MockConfig>,
    command_log: RwLock<Vec<String>>,
    package_signers: RwLock<HashMap<String, String>>,
}

impl MockCli {
    pub fn new(config: MockConfig) -> Self {
        Self {
            config: RwLock::new(config),
            command_log: RwLock::new(Vec::new()),
            package_signers: RwLock::new(HashMap::new()),
        }
    }

    pub fn set_package_signer(&self, package: &str, signer_sha256: &str) {
        self.package_signers
            .write()
            .insert(package.to_string(), signer_sha256.to_string());
    }

    pub fn get_command_log(&self) -> Vec<String> {
        self.command_log.read().clone()
    }

    pub fn set_session_state(&self, state: SessionState) {
        self.config.write().session_state = state;
    }

    pub fn add_installed_app(&self, app: AppInfo) {
        self.config.write().installed_apps.push(app);
    }

    pub fn set_fail_command(&self, command: &str) {
        self.config.write().fail_commands.push(command.to_string());
    }

    async fn simulate_latency(&self) {
        let latency = self.config.read().command_latency_ms;
        if latency > 0 {
            sleep(Duration::from_millis(latency)).await;
        }
    }

    fn should_fail(&self, command: &str) -> bool {
        self.config
            .read()
            .fail_commands
            .iter()
            .any(|c| command.contains(c))
    }
}

#[async_trait]
impl WaydroidCli for MockCli {
    async fn is_available(&self) -> bool {
        self.config.read().waydroid_installed
    }

    async fn get_version(&self) -> Result<VersionInfo, WaydroidAdapterError> {
        self.simulate_latency().await;
        let config = self.config.read();
        if !config.waydroid_installed {
            return Err(WaydroidAdapterError::NotInstalled);
        }
        Ok(VersionInfo {
            version: config.version.clone(),
            android_version: "13".to_string(),
            lineageos_version: Some("20".to_string()),
            build_date: None,
            git_commit: None,
        })
    }

    async fn session_start(&self) -> Result<(), WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command("session start");

        if self.should_fail("session start") {
            return Err(WaydroidAdapterError::SessionStartFailed(
                "Mock failure".to_string(),
            ));
        }

        let current_state = {
            let config = self.config.read();
            config.session_state
        };

        match current_state {
            SessionState::Stopped => {
                self.config.write().session_state = SessionState::Starting;
                // Simulate async startup
                sleep(Duration::from_millis(50)).await;
                self.config.write().session_state = SessionState::Running;
                Ok(())
            }
            SessionState::Running => Err(WaydroidAdapterError::SessionStartFailed(
                "Session already running".to_string(),
            )),
            _ => Err(WaydroidAdapterError::SessionStartFailed(format!(
                "Cannot start from state {:?}",
                current_state
            ))),
        }
    }

    async fn session_stop(&self) -> Result<(), WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command("session stop");

        if self.should_fail("session stop") {
            return Err(WaydroidAdapterError::SessionStopFailed(
                "Mock failure".to_string(),
            ));
        }

        let current_state = {
            let config = self.config.read();
            config.session_state
        };

        match current_state {
            SessionState::Running => {
                self.config.write().session_state = SessionState::Stopping;
                sleep(Duration::from_millis(50)).await;
                self.config.write().session_state = SessionState::Stopped;
                Ok(())
            }
            SessionState::Stopped => Err(WaydroidAdapterError::SessionStopFailed(
                "Session already stopped".to_string(),
            )),
            _ => Err(WaydroidAdapterError::SessionStopFailed(format!(
                "Cannot stop from state {:?}",
                current_state
            ))),
        }
    }

    async fn session_status(&self) -> Result<SessionStatus, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command("session status");

        let config = self.config.read();
        let state = config.session_state;

        Ok(SessionStatus {
            state,
            container_state: Some(if state == SessionState::Running {
                "RUNNING".to_string()
            } else {
                "STOPPED".to_string()
            }),
            container_name: Some("waydroid".to_string()),
            container_pid: if state == SessionState::Running {
                Some(1234)
            } else {
                None
            },
            started_at: if state == SessionState::Running {
                Some(std::time::SystemTime::now())
            } else {
                None
            },
            binder_ready: Some(state == SessionState::Running),
            android_booted: Some(state == SessionState::Running),
            surfaceflinger_ready: Some(state == SessionState::Running),
            package_manager_ready: Some(state == SessionState::Running),
        })
    }

    async fn install_apk(&self, apk_path: &Path) -> Result<InstallResult, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!("app install {}", apk_path.display()));

        if self.should_fail("app install") {
            return Err(WaydroidAdapterError::InstallFailed(
                "Mock failure".to_string(),
            ));
        }

        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }

        // Extract package name from path (mock)
        let package_name = apk_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("com.example.app")
            .to_string();

        let apps = config.installed_apps.clone();
        drop(config);

        // Check if already installed
        let is_update = apps.iter().any(|a| a.package_name == package_name);

        let app = AppInfo {
            package_name: package_name.clone(),
            label: "Mock App".to_string(),
            version_name: "1.0.0".to_string(),
            version_code: 1,
            installed: true,
            icon_path: None,
            permissions: vec![],
            native_abi: vec!["x86_64".to_string()],
            min_sdk_version: Some(21),
            target_sdk_version: Some(33),
        };

        if !is_update {
            self.config.write().installed_apps.push(app.clone());
        }

        Ok(InstallResult {
            success: true,
            package_name,
            version_name: Some("1.0.0".to_string()),
            version_code: Some(1),
            is_update,
            output: "Success".to_string(),
        })
    }

    async fn remove_app(&self, package_name: &str) -> Result<(), WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!("app remove {}", package_name));

        if self.should_fail("app remove") {
            return Err(WaydroidAdapterError::RemoveFailed(
                "Mock failure".to_string(),
            ));
        }

        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }

        let exists = config
            .installed_apps
            .iter()
            .any(|a| a.package_name == package_name);
        drop(config);

        if !exists {
            return Err(WaydroidAdapterError::AppNotFound(package_name.to_string()));
        }

        self.config
            .write()
            .installed_apps
            .retain(|a| a.package_name != package_name);
        Ok(())
    }

    async fn launch_app(&self, app_id: &AppId) -> Result<LaunchResult, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!(
            "app launch {}/{}",
            app_id.package_name(),
            app_id.activity_name()
        ));

        if self.should_fail("app launch") {
            return Err(WaydroidAdapterError::LaunchFailed(
                "Mock failure".to_string(),
            ));
        }

        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }

        let app_exists = config
            .installed_apps
            .iter()
            .any(|a| a.package_name == app_id.package_name());
        drop(config);

        if !app_exists {
            return Err(WaydroidAdapterError::AppNotFound(
                app_id.package_name().to_string(),
            ));
        }

        Ok(LaunchResult {
            success: true,
            package_name: app_id.package_name().to_string(),
            activity_name: app_id.activity_name().to_string(),
            pid: Some(5678),
            window_id: Some(1),
            output: "Success".to_string(),
        })
    }

    async fn show_full_ui(&self) -> Result<(), WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command("show-full-ui");

        if self.should_fail("show-full-ui") {
            return Err(WaydroidAdapterError::LaunchFailed(
                "Mock failure".to_string(),
            ));
        }

        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }
        Ok(())
    }

    async fn list_apps(&self) -> Result<Vec<AppInfo>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command("app list");

        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }

        Ok(config.installed_apps.clone())
    }

    async fn get_app_info(
        &self,
        package_name: &str,
    ) -> Result<Option<AppInfo>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!("app info {}", package_name));

        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }

        let app = config
            .installed_apps
            .iter()
            .find(|a| a.package_name == package_name)
            .cloned();
        Ok(app)
    }

    async fn query_installed_package(
        &self,
        package_name: &str,
    ) -> Result<Option<InstalledPackage>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!(
            "pm list packages --show-versioncode {package_name}"
        ));
        if self.should_fail("pm list packages") {
            return Err(WaydroidAdapterError::ContractUnverified(
                "mock Package Manager query failure".to_string(),
            ));
        }
        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }
        Ok(config
            .installed_apps
            .iter()
            .find(|app| app.package_name == package_name)
            .map(|app| InstalledPackage {
                package_name: app.package_name.clone(),
                version_code: Some(i64::from(app.version_code)),
            }))
    }

    async fn list_installed_packages(&self) -> Result<Vec<InstalledPackage>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command("pm list packages --show-versioncode");
        if self.should_fail("pm list packages") {
            return Err(WaydroidAdapterError::ContractUnverified(
                "mock Package Manager list failure".to_string(),
            ));
        }
        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }
        Ok(config
            .installed_apps
            .iter()
            .map(|app| InstalledPackage {
                package_name: app.package_name.clone(),
                version_code: Some(i64::from(app.version_code)),
            })
            .collect())
    }

    async fn list_launcher_activities(
        &self,
    ) -> Result<Vec<LauncherActivity>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(
            "pm query-activities --components --user 0 -a android.intent.action.MAIN -c android.intent.category.LAUNCHER",
        );
        if self.should_fail("pm query-activities") {
            return Err(WaydroidAdapterError::ContractUnverified(
                "mock launcher activity query failure".to_string(),
            ));
        }
        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }
        // No launcher activity is invented by the mock. Tests that need
        // launchable metadata should construct it through APK inspection.
        Ok(Vec::new())
    }

    async fn get_prop(&self, key: &str) -> Result<Option<String>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!("prop get {}", key));

        // Return mock values for common properties
        let value = match key {
            "persist.waydroid.gpu_mode" => Some("virgl".to_string()),
            "persist.waydroid.audio_mode" => Some("pipewire".to_string()),
            "persist.waydroid.camera_mode" => Some("v4l2".to_string()),
            "persist.waydroid.multi_windows" | "persist.waydroid.multi_window" => {
                Some("true".to_string())
            }
            "persist.waydroid.width" => Some("1280".to_string()),
            "persist.waydroid.height" => Some("720".to_string()),
            "persist.waydroid.cursor_on_subsurface" => Some("true".to_string()),
            "persist.waydroid.clipboard_sync" => Some("true".to_string()),
            "persist.waydroid.notification_sync" => Some("true".to_string()),
            "persist.waydroid.file_sharing" => Some("true".to_string()),
            "persist.waydroid.native_bridge" => Some("true".to_string()),
            "ro.hardware.gralloc" => Some("gbm".to_string()),
            "ro.hardware.egl" => Some("mesa".to_string()),
            "gralloc.gbm.device" => Some("/dev/dri/renderD128".to_string()),
            "ro.build.version.sdk" => Some("33".to_string()),
            "ro.build.version.release" => Some("13".to_string()),
            "ro.product.cpu.abi" => Some("x86_64".to_string()),
            "ro.product.cpu.abilist" => Some("x86_64,x86".to_string()),
            _ => None,
        };

        Ok(value)
    }

    async fn query_package_signer(
        &self,
        package: &str,
    ) -> Result<Option<String>, WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!("broker pm_package_signer {package}"));
        let config = self.config.read();
        if config.session_state != SessionState::Running {
            return Err(WaydroidAdapterError::SessionNotRunning(
                "Session not running".to_string(),
            ));
        }
        drop(config);
        Ok(self.package_signers.read().get(package).cloned())
    }

    async fn launch_component(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> Result<Option<u32>, WaydroidAdapterError> {
        let app_id = AppId::new(
            package.to_string(),
            activity.unwrap_or_default().to_string(),
        );
        let launched = self.launch_app(&app_id).await?;
        Ok(launched.pid)
    }

    async fn set_prop(&self, key: &str, value: &str) -> Result<(), WaydroidAdapterError> {
        self.simulate_latency().await;
        self.log_command(&format!("prop set {} {}", key, value));

        if self.should_fail("prop set") {
            return Err(WaydroidAdapterError::PropSetFailed(
                "Mock failure".to_string(),
            ));
        }

        // In a real implementation, this would persist
        debug!("Mock: set prop {} = {}", key, value);
        Ok(())
    }

    fn session(&self) -> Arc<dyn SessionManagerTrait> {
        let config = self.config.read().clone();
        Arc::new(MockSessionAdapter::new(config))
    }
}

/// Mock session adapter that shares config with MockCli
pub struct MockSessionAdapter {
    config: parking_lot::RwLock<MockConfig>,
}

impl MockSessionAdapter {
    fn new(config: MockConfig) -> Self {
        Self {
            config: parking_lot::RwLock::new(config),
        }
    }
}

#[async_trait]
impl SessionManagerTrait for MockSessionAdapter {
    async fn start_session(&self) -> Result<(), WaydroidAdapterError> {
        let current_state = {
            let config = self.config.read();
            config.session_state
        };

        match current_state {
            SessionState::Stopped => {
                self.config.write().session_state = SessionState::Starting;
                tokio::time::sleep(Duration::from_millis(50)).await;
                self.config.write().session_state = SessionState::Running;
                Ok(())
            }
            SessionState::Running => Err(WaydroidAdapterError::SessionStartFailed(
                "Session already running".to_string(),
            )),
            _ => Err(WaydroidAdapterError::SessionStartFailed(format!(
                "Cannot start from state {:?}",
                current_state
            ))),
        }
    }

    async fn stop(&self) -> Result<(), WaydroidAdapterError> {
        let current_state = {
            let config = self.config.read();
            config.session_state
        };

        match current_state {
            SessionState::Running => {
                self.config.write().session_state = SessionState::Stopping;
                tokio::time::sleep(Duration::from_millis(50)).await;
                self.config.write().session_state = SessionState::Stopped;
                Ok(())
            }
            SessionState::Stopped => Err(WaydroidAdapterError::SessionStopFailed(
                "Session already stopped".to_string(),
            )),
            _ => Err(WaydroidAdapterError::SessionStopFailed(format!(
                "Cannot stop from state {:?}",
                current_state
            ))),
        }
    }
}

impl MockCli {
    fn log_command(&self, cmd: &str) {
        self.command_log.write().push(cmd.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SessionState;

    #[tokio::test]
    async fn mock_cli_tracks_commands() {
        let mock = MockCli::new(MockConfig::default());

        let _ = mock.session_start().await;
        let _ = mock.session_status().await;
        let _ = mock.session_stop().await;

        let log = mock.get_command_log();
        assert_eq!(log.len(), 3);
        assert!(log[0].contains("session start"));
        assert!(log[1].contains("session status"));
        assert!(log[2].contains("session stop"));
    }

    #[tokio::test]
    async fn mock_cli_simulates_failures() {
        let config = MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Running,
            fail_commands: vec!["app install".to_string()],
            ..Default::default()
        };
        let mock = MockCli::new(config);

        let result = mock.install_apk(Path::new("/test/app.apk")).await;
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            WaydroidAdapterError::InstallFailed(_)
        ));
    }

    #[tokio::test]
    async fn mock_cli_session_lifecycle() {
        let mock = MockCli::new(MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Stopped,
            ..Default::default()
        });

        assert_eq!(
            mock.session_status().await.unwrap().state,
            SessionState::Stopped
        );

        mock.session_start().await.unwrap();
        assert_eq!(
            mock.session_status().await.unwrap().state,
            SessionState::Running
        );

        mock.session_stop().await.unwrap();
        assert_eq!(
            mock.session_status().await.unwrap().state,
            SessionState::Stopped
        );
    }

    #[tokio::test]
    async fn mock_cli_app_management() {
        let mock = MockCli::new(MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Running,
            ..Default::default()
        });

        // Install
        let result = mock.install_apk(Path::new("/test/app.apk")).await.unwrap();
        assert!(result.success);

        // List
        let apps = mock.list_apps().await.unwrap();
        assert_eq!(apps.len(), 1);

        // Get info
        let info = mock.get_app_info(&apps[0].package_name).await.unwrap();
        assert!(info.is_some());

        // Launch
        let app_id = AppId::new(apps[0].package_name.clone(), "MainActivity".to_string());
        let launch = mock.launch_app(&app_id).await.unwrap();
        assert!(launch.success);

        // Remove
        mock.remove_app(&apps[0].package_name).await.unwrap();
        let apps = mock.list_apps().await.unwrap();
        assert_eq!(apps.len(), 0);
    }
}
