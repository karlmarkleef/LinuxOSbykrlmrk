//! Waydroid Session Management

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio::sync::RwLock;
use tokio::time::{Instant, sleep, timeout};
use tracing::{info, warn};

/// Maximum age of a verified-ready session probe reused by `ensure_session_running()`.
/// Explicit `status()` / `runtime_status()` calls always perform a fresh live probe.
const READY_CACHE_TTL: Duration = Duration::from_secs(15);

use crate::WaydroidAdapterConfig;
use crate::cli::WaydroidCli;
use crate::error::WaydroidAdapterError;
use crate::model::*;

/// Session manager for Waydroid lifecycle
pub struct SessionManager {
    cli: Arc<dyn WaydroidCli>,
    config: WaydroidAdapterConfig,
    state: Arc<RwLock<SessionState>>,
    status_cache: Arc<RwLock<Option<SessionStatus>>>,
    last_ready_at: Arc<RwLock<Option<Instant>>>,
    startup_lock: Arc<tokio::sync::Mutex<()>>,
}

impl SessionManager {
    pub fn new(cli: Arc<dyn WaydroidCli>, config: WaydroidAdapterConfig) -> Self {
        Self {
            cli,
            config,
            state: Arc::new(RwLock::new(SessionState::Stopped)),
            status_cache: Arc::new(RwLock::new(None)),
            last_ready_at: Arc::new(RwLock::new(None)),
            startup_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    async fn record_status(&self, status: &SessionStatus) {
        *self.state.write().await = status.state;
        *self.status_cache.write().await = Some(status.clone());
        let mut ready_at = self.last_ready_at.write().await;
        if is_session_ready(status) {
            *ready_at = Some(Instant::now());
        } else {
            *ready_at = None;
        }
    }

    /// Initialize session manager
    pub async fn initialize(&self) -> Result<(), WaydroidAdapterError> {
        let status = self.cli.session_status().await?;
        self.record_status(&status).await;
        Ok(())
    }

    /// Get current session state
    pub async fn state(&self) -> SessionState {
        *self.state.read().await
    }

    /// Get detailed session status
    pub async fn status(&self) -> Result<SessionStatus, WaydroidAdapterError> {
        let status = self.cli.session_status().await?;
        self.record_status(&status).await;
        Ok(status)
    }

    /// Ensure session is running, start if necessary
    pub async fn ensure_session_running(&self) -> Result<(), WaydroidAdapterError> {
        if let Some(verified_at) = *self.last_ready_at.read().await
            && verified_at.elapsed() < READY_CACHE_TTL
        {
            return Ok(());
        }

        let current = self.status().await?;
        if is_session_ready(&current) {
            return Ok(());
        }

        // Serialize startup attempts
        let _guard = self.startup_lock.lock().await;

        // Re-check after acquiring lock
        if let Some(verified_at) = *self.last_ready_at.read().await
            && verified_at.elapsed() < READY_CACHE_TTL
        {
            return Ok(());
        }
        let current = self.status().await?;
        if is_session_ready(&current) {
            return Ok(());
        }
        if current.state == SessionState::Running {
            return self
                .wait_for_session_ready(self.config.session_startup_timeout, false)
                .await;
        }

        self.start_session().await
    }

    /// Start Waydroid session
    pub async fn start_session(&self) -> Result<(), WaydroidAdapterError> {
        info!("Starting Waydroid session");

        *self.state.write().await = SessionState::Starting;
        *self.last_ready_at.write().await = None;

        // Start session
        if let Err(error) = self.cli.session_start().await {
            *self.state.write().await = SessionState::Failed;
            return Err(error);
        }

        self.wait_for_session_ready(self.config.session_startup_timeout, true)
            .await
    }

    async fn wait_for_session_ready(
        &self,
        startup_timeout: Duration,
        stop_on_timeout: bool,
    ) -> Result<(), WaydroidAdapterError> {
        let poll_interval = Duration::from_secs(1);

        let result = timeout(startup_timeout, async {
            let mut first_poll = true;
            loop {
                if !first_poll {
                    sleep(poll_interval).await;
                }
                first_poll = false;

                match self.cli.session_status().await {
                    Ok(status) => {
                        self.record_status(&status).await;

                        if is_session_ready(&status) {
                            info!(
                                android_booted = ?status.android_booted,
                                package_manager_ready = ?status.package_manager_ready,
                                "Waydroid session entered the ready running state"
                            );
                            return Ok(());
                        }

                        if status.state == SessionState::Running {
                            info!(
                                binder_ready = ?status.binder_ready,
                                container_pid = ?status.container_pid,
                                android_booted = ?status.android_booted,
                                surfaceflinger_ready = ?status.surfaceflinger_ready,
                                package_manager_ready = ?status.package_manager_ready,
                                "Waydroid session running; waiting for Android boot and Package Manager readiness"
                            );
                        }

                        if status.state == SessionState::Failed {
                            return Err(WaydroidAdapterError::SessionStartFailed(
                                "Session entered failed state".to_string(),
                            ));
                        }
                    }
                    Err(e) => {
                        warn!("Failed to get session status during startup: {}", e);
                    }
                }
            }
        })
        .await;

        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => {
                *self.state.write().await = SessionState::Failed;
                Err(e)
            }
            Err(_) => {
                if stop_on_timeout {
                    *self.state.write().await = SessionState::Failed;
                    let cleanup = self.cli.session_stop().await;
                    Err(WaydroidAdapterError::SessionStartFailed(format!(
                        "session did not reach ready running state within {:?}; stop request result: {:?}",
                        startup_timeout, cleanup
                    )))
                } else {
                    Err(WaydroidAdapterError::SessionStartFailed(format!(
                        "pre-existing running session did not reach ready state within {:?}; session preserved",
                        startup_timeout
                    )))
                }
            }
        }
    }

    /// Stop Waydroid session
    pub async fn stop(&self) -> Result<(), WaydroidAdapterError> {
        let current_state = match self.status().await {
            Ok(status) => status.state,
            Err(_) => self.state().await,
        };
        if current_state == SessionState::Stopped {
            return Ok(());
        }

        info!("Stopping Waydroid session");

        *self.state.write().await = SessionState::Stopping;
        *self.last_ready_at.write().await = None;

        if let Err(stop_error) = self.cli.session_stop().await {
            return match self.status().await {
                Ok(status) if status.state == SessionState::Stopped => {
                    info!("Waydroid reports the session stopped despite a failed stop command");
                    Ok(())
                }
                Ok(status) => Err(WaydroidAdapterError::SessionStopFailed(format!(
                    "stop request failed: {stop_error}; Waydroid reports session state {:?}",
                    status.state
                ))),
                Err(status_error) => Err(WaydroidAdapterError::SessionStopFailed(format!(
                    "stop request failed: {stop_error}; current session state is unknown: {status_error}"
                ))),
            };
        }

        // Wait for stop confirmation
        let stop_timeout = Duration::from_secs(30);
        let poll_interval = Duration::from_secs(1);

        let result = timeout(stop_timeout, async {
            loop {
                sleep(poll_interval).await;

                match self.cli.session_status().await {
                    Ok(status) => {
                        self.record_status(&status).await;

                        if status.state == SessionState::Stopped {
                            info!("Waydroid session stopped successfully");
                            return Ok(());
                        }
                    }
                    Err(e) => {
                        warn!("Failed to get session status during shutdown: {}", e);
                    }
                }
            }
        })
        .await;

        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                warn!("Session stop confirmation timed out");
                Err(WaydroidAdapterError::SessionStopFailed(
                    "timed out waiting for Waydroid to report the session stopped".to_string(),
                ))
            }
        }
    }

    /// Restart session (stop then start)
    pub async fn restart(&self) -> Result<(), WaydroidAdapterError> {
        self.stop().await?;
        sleep(Duration::from_secs(2)).await;
        self.start_session().await
    }
}

/// Return `true` when the session is running and neither Android boot nor
/// Package Manager readiness is explicitly reporting `false`.
///
/// Minimal mock CLIs without a broker leave `android_booted` and
/// `package_manager_ready` as `None`; treating `None` as non-blocking preserves
/// compatibility with non-broker fixtures while ensuring real broker-backed
/// startups wait until `Some(true)` for both.
fn is_session_ready(status: &SessionStatus) -> bool {
    status.state == SessionState::Running
        && status.android_booted != Some(false)
        && status.package_manager_ready != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockCli;
    use crate::model::SessionState;

    #[tokio::test]
    async fn session_manager_tracks_state() {
        let mock = MockCli::new(crate::MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Running,
            ..Default::default()
        });

        let config = crate::WaydroidAdapterConfig::default();
        let mgr = SessionManager::new(Arc::new(mock), config);
        mgr.initialize().await.unwrap();

        assert_eq!(mgr.state().await, SessionState::Running);
    }

    #[tokio::test]
    async fn session_manager_starts_stopped_session() {
        let mock = MockCli::new(crate::MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Stopped,
            ..Default::default()
        });

        let config = crate::WaydroidAdapterConfig::default();
        let mgr = SessionManager::new(Arc::new(mock), config);
        mgr.initialize().await.unwrap();

        assert_eq!(mgr.state().await, SessionState::Stopped);

        // ensure_session_running should start it
        mgr.ensure_session_running().await.unwrap();
        assert_eq!(mgr.state().await, SessionState::Running);
    }

    #[tokio::test]
    async fn failed_stop_reports_observed_running_state() {
        let mock = MockCli::new(crate::MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Running,
            fail_commands: vec!["session stop".to_string()],
            ..Default::default()
        });
        let mgr = SessionManager::new(Arc::new(mock), crate::WaydroidAdapterConfig::default());
        mgr.initialize().await.unwrap();

        let error = mgr.stop().await.expect_err("mock stop command fails");
        assert!(error.to_string().contains("reports session state Running"));
        assert_eq!(mgr.state().await, SessionState::Running);
    }

    #[tokio::test]
    async fn pre_existing_running_session_is_not_stopped_on_readiness_wait_timeout() {
        use async_trait::async_trait;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct BootingCli {
            inner: MockCli,
            stop_calls: Arc<AtomicUsize>,
        }

        #[async_trait]
        impl WaydroidCli for BootingCli {
            async fn is_available(&self) -> bool {
                true
            }
            async fn get_version(&self) -> Result<crate::VersionInfo, WaydroidAdapterError> {
                self.inner.get_version().await
            }
            fn session(&self) -> Arc<dyn crate::cli::SessionManagerTrait> {
                self.inner.session()
            }
            async fn session_status(&self) -> Result<SessionStatus, WaydroidAdapterError> {
                Ok(SessionStatus {
                    state: SessionState::Running,
                    container_state: Some("RUNNING".to_string()),
                    container_name: Some("waydroid".to_string()),
                    container_pid: Some(1234),
                    started_at: None,
                    binder_ready: Some(true),
                    android_booted: Some(false),
                    surfaceflinger_ready: Some(false),
                    package_manager_ready: Some(false),
                })
            }
            async fn session_start(&self) -> Result<(), WaydroidAdapterError> {
                Ok(())
            }
            async fn session_stop(&self) -> Result<(), WaydroidAdapterError> {
                self.stop_calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            async fn install_apk(
                &self,
                _apk_path: &std::path::Path,
            ) -> Result<crate::InstallResult, WaydroidAdapterError> {
                unreachable!()
            }
            async fn remove_app(&self, _package_name: &str) -> Result<(), WaydroidAdapterError> {
                unreachable!()
            }
            async fn launch_app(
                &self,
                _app_id: &mai_core::AppId,
            ) -> Result<crate::LaunchResult, WaydroidAdapterError> {
                unreachable!()
            }
            async fn show_full_ui(&self) -> Result<(), WaydroidAdapterError> {
                unreachable!()
            }
            async fn list_apps(&self) -> Result<Vec<crate::AppInfo>, WaydroidAdapterError> {
                Ok(vec![])
            }
            async fn get_app_info(
                &self,
                _package_name: &str,
            ) -> Result<Option<crate::AppInfo>, WaydroidAdapterError> {
                Ok(None)
            }
            async fn query_installed_package(
                &self,
                _package_name: &str,
            ) -> Result<Option<crate::InstalledPackage>, WaydroidAdapterError> {
                Ok(None)
            }
            async fn list_installed_packages(
                &self,
            ) -> Result<Vec<crate::InstalledPackage>, WaydroidAdapterError> {
                Ok(vec![])
            }
            async fn list_launcher_activities(
                &self,
            ) -> Result<Vec<crate::LauncherActivity>, WaydroidAdapterError> {
                Ok(vec![])
            }
            async fn get_prop(&self, _key: &str) -> Result<Option<String>, WaydroidAdapterError> {
                Ok(None)
            }
            async fn set_prop(&self, _key: &str, _value: &str) -> Result<(), WaydroidAdapterError> {
                Ok(())
            }
        }

        let stop_calls = Arc::new(AtomicUsize::new(0));
        let cli = Arc::new(BootingCli {
            inner: MockCli::new(crate::MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                ..Default::default()
            }),
            stop_calls: stop_calls.clone(),
        });
        let config = crate::WaydroidAdapterConfig {
            session_startup_timeout: Duration::from_millis(150),
            ..Default::default()
        };
        let mgr = SessionManager::new(cli, config);
        mgr.initialize().await.unwrap();

        let err = mgr
            .ensure_session_running()
            .await
            .expect_err("still-booting session should time out waiting");
        assert!(err.to_string().contains("session preserved"));
        assert_eq!(
            stop_calls.load(Ordering::SeqCst),
            0,
            "timeout waiting on a pre-existing running session must NEVER call session_stop"
        );
    }

    #[tokio::test]
    async fn ensure_session_running_reuses_fresh_ready_probe_within_ttl() {
        use async_trait::async_trait;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CountingReadyCli {
            inner: MockCli,
            status_calls: Arc<AtomicUsize>,
        }

        #[async_trait]
        impl WaydroidCli for CountingReadyCli {
            async fn is_available(&self) -> bool {
                true
            }
            async fn get_version(&self) -> Result<crate::VersionInfo, WaydroidAdapterError> {
                self.inner.get_version().await
            }
            fn session(&self) -> Arc<dyn crate::cli::SessionManagerTrait> {
                self.inner.session()
            }
            async fn session_status(&self) -> Result<SessionStatus, WaydroidAdapterError> {
                self.status_calls.fetch_add(1, Ordering::SeqCst);
                self.inner.session_status().await
            }
            async fn session_start(&self) -> Result<(), WaydroidAdapterError> {
                self.inner.session_start().await
            }
            async fn session_stop(&self) -> Result<(), WaydroidAdapterError> {
                self.inner.session_stop().await
            }
            async fn install_apk(
                &self,
                apk_path: &std::path::Path,
            ) -> Result<crate::InstallResult, WaydroidAdapterError> {
                self.inner.install_apk(apk_path).await
            }
            async fn remove_app(&self, package_name: &str) -> Result<(), WaydroidAdapterError> {
                self.inner.remove_app(package_name).await
            }
            async fn launch_app(
                &self,
                app_id: &mai_core::AppId,
            ) -> Result<crate::LaunchResult, WaydroidAdapterError> {
                self.inner.launch_app(app_id).await
            }
            async fn show_full_ui(&self) -> Result<(), WaydroidAdapterError> {
                self.inner.show_full_ui().await
            }
            async fn list_apps(&self) -> Result<Vec<crate::AppInfo>, WaydroidAdapterError> {
                self.inner.list_apps().await
            }
            async fn get_app_info(
                &self,
                package_name: &str,
            ) -> Result<Option<crate::AppInfo>, WaydroidAdapterError> {
                self.inner.get_app_info(package_name).await
            }
            async fn query_installed_package(
                &self,
                package_name: &str,
            ) -> Result<Option<crate::InstalledPackage>, WaydroidAdapterError> {
                self.inner.query_installed_package(package_name).await
            }
            async fn list_installed_packages(
                &self,
            ) -> Result<Vec<crate::InstalledPackage>, WaydroidAdapterError> {
                self.inner.list_installed_packages().await
            }
            async fn list_launcher_activities(
                &self,
            ) -> Result<Vec<crate::LauncherActivity>, WaydroidAdapterError> {
                self.inner.list_launcher_activities().await
            }
            async fn get_prop(&self, key: &str) -> Result<Option<String>, WaydroidAdapterError> {
                self.inner.get_prop(key).await
            }
            async fn set_prop(&self, key: &str, value: &str) -> Result<(), WaydroidAdapterError> {
                self.inner.set_prop(key, value).await
            }
        }

        let status_calls = Arc::new(AtomicUsize::new(0));
        let cli = Arc::new(CountingReadyCli {
            inner: MockCli::new(crate::MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Running,
                ..Default::default()
            }),
            status_calls: status_calls.clone(),
        });
        let mgr = SessionManager::new(cli, crate::WaydroidAdapterConfig::default());
        mgr.initialize().await.unwrap();
        assert_eq!(status_calls.load(Ordering::SeqCst), 1);

        // Multiple back-to-back ensure_session_running() calls reuse the fresh ready proof.
        mgr.ensure_session_running().await.unwrap();
        mgr.ensure_session_running().await.unwrap();
        mgr.ensure_session_running().await.unwrap();
        assert_eq!(status_calls.load(Ordering::SeqCst), 1);

        // Explicit status() still polls live.
        mgr.status().await.unwrap();
        assert_eq!(status_calls.load(Ordering::SeqCst), 2);
    }
}
