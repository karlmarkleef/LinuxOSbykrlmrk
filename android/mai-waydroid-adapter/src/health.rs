//! Waydroid Health Monitoring

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use tokio::sync::RwLock;
use tracing::warn;

use crate::WaydroidAdapterConfig;
use crate::cli::WaydroidCli;
use crate::error::WaydroidAdapterError;
use crate::model::*;

/// Health monitor for Waydroid runtime
pub struct HealthMonitor {
    cli: Arc<dyn WaydroidCli>,
    status: Arc<RwLock<HealthStatus>>,
    running: Arc<RwLock<bool>>,
    check_interval: Duration,
}

impl HealthMonitor {
    pub fn new(cli: Arc<dyn WaydroidCli>, config: WaydroidAdapterConfig) -> Self {
        let check_interval = config.health_check_interval;
        Self {
            cli,
            status: Arc::new(RwLock::new(HealthStatus::default())),
            running: Arc::new(RwLock::new(false)),
            check_interval,
        }
    }

    /// Start background health monitoring
    pub async fn start(&self) {
        let mut running = self.running.write().await;
        if *running {
            return;
        }
        *running = true;
        drop(running);

        let cli = self.cli.clone();
        let status = self.status.clone();
        let running = self.running.clone();
        let check_interval = self.check_interval;

        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(check_interval);
            loop {
                ticker.tick().await;

                if !*running.read().await {
                    break;
                }

                if let Err(e) = Self::run_health_check(&cli, &status).await {
                    warn!("Health check failed: {}", e);
                }
            }
        });
    }

    /// Stop background health monitoring
    pub async fn stop(&self) {
        *self.running.write().await = false;
    }

    /// Get current health status
    pub async fn status(&self) -> HealthStatus {
        self.status.read().await.clone()
    }

    /// Run a single health check
    pub async fn check(&self) -> Result<HealthStatus, WaydroidAdapterError> {
        Self::run_health_check(&self.cli, &self.status).await?;
        Ok(self.status.read().await.clone())
    }

    /// Evaluate and record health from an already-polled [`SessionStatus`],
    /// avoiding duplicate `waydroid status` / broker `probe_runtime` round trips.
    pub async fn evaluate_session_status(&self, session_status: &SessionStatus) -> HealthStatus {
        let health = Self::build_health_status(session_status);
        *self.status.write().await = health.clone();
        health
    }

    async fn run_health_check(
        cli: &Arc<dyn WaydroidCli>,
        status: &Arc<RwLock<HealthStatus>>,
    ) -> Result<(), WaydroidAdapterError> {
        let session_status = cli.session_status().await?;
        let health = Self::build_health_status(&session_status);
        *status.write().await = health;
        Ok(())
    }

    fn build_health_status(session_status: &SessionStatus) -> HealthStatus {
        let mut health = HealthStatus {
            healthy: false,
            binder: ComponentHealth::Unknown,
            android_services: ComponentHealth::Unknown,
            graphics: ComponentHealth::Unknown,
            audio: ComponentHealth::Unknown,
            network: ComponentHealth::Unknown,
            storage: ComponentHealth::Unknown,
            last_check: SystemTime::now(),
            issues: Vec::new(),
        };

        if session_status.state != SessionState::Running {
            health.issues.push("Session not running".to_string());
            health.binder = match session_status.binder_ready {
                Some(true) => ComponentHealth::Healthy,
                Some(false) | None => ComponentHealth::Unhealthy,
            };
            health.android_services = ComponentHealth::Unhealthy;
            health.graphics = ComponentHealth::Unhealthy;
            health.audio = ComponentHealth::NotApplicable;
            health.network = ComponentHealth::NotApplicable;
            health.storage = ComponentHealth::NotApplicable;
            return health;
        }

        if let Some(container_state) = session_status.container_state.as_deref()
            && !container_state.eq_ignore_ascii_case("RUNNING")
        {
            health
                .issues
                .push(format!("Waydroid container state is {container_state}"));
            health.binder = match session_status.binder_ready {
                Some(true) => ComponentHealth::Healthy,
                Some(false) => ComponentHealth::Unhealthy,
                None => ComponentHealth::Unknown,
            };
            health.android_services = ComponentHealth::Unhealthy;
            health.graphics = ComponentHealth::Unhealthy;
            health.audio = ComponentHealth::NotApplicable;
            health.network = ComponentHealth::NotApplicable;
            health.storage = ComponentHealth::NotApplicable;
            return health;
        }

        // Check binder
        match session_status.binder_ready {
            Some(true) => health.binder = ComponentHealth::Healthy,
            Some(false) => {
                health.binder = ComponentHealth::Unhealthy;
                health.issues.push("Binder not ready".to_string());
            }
            None => health.binder = ComponentHealth::Unknown,
        }

        // Check Android services (boot completion + Package Manager)
        match (
            session_status.android_booted,
            session_status.package_manager_ready,
        ) {
            (Some(true), Some(true)) => health.android_services = ComponentHealth::Healthy,
            (Some(true), Some(false)) | (None, Some(false)) => {
                health.android_services = ComponentHealth::Degraded;
                health.issues.push("Package manager not ready".to_string());
            }
            (Some(false), _) => {
                health.android_services = ComponentHealth::Unhealthy;
                health.issues.push("Android not booted".to_string());
            }
            _ => health.android_services = ComponentHealth::Unknown,
        }

        // Check graphics (SurfaceFlinger)
        match session_status.surfaceflinger_ready {
            Some(true) => health.graphics = ComponentHealth::Healthy,
            Some(false) => {
                health.graphics = ComponentHealth::Degraded;
                health.issues.push("SurfaceFlinger not ready".to_string());
            }
            None => health.graphics = ComponentHealth::Unknown,
        }

        // Waydroid 1.6.x does not expose persist.waydroid.{audio,network,storage}_mode
        // properties; do not manufacture false Degraded/Unhealthy failures for them.
        health.audio = ComponentHealth::NotApplicable;
        health.network = ComponentHealth::NotApplicable;
        health.storage = ComponentHealth::NotApplicable;

        // Overall health
        health.healthy = matches!(health.binder, ComponentHealth::Healthy)
            && matches!(health.android_services, ComponentHealth::Healthy)
            && matches!(
                health.graphics,
                ComponentHealth::Healthy | ComponentHealth::Degraded
            );

        health
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockCli;

    #[tokio::test]
    async fn health_monitor_reports_healthy_when_session_running() {
        let mock = MockCli::new(crate::MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Running,
            ..Default::default()
        });

        let config = crate::WaydroidAdapterConfig::default();
        let monitor = HealthMonitor::new(Arc::new(mock), config);

        let health = monitor.check().await.unwrap();
        assert!(health.healthy);
        assert_eq!(health.binder, ComponentHealth::Healthy);
        assert_eq!(health.android_services, ComponentHealth::Healthy);
        assert_eq!(health.graphics, ComponentHealth::Healthy);
        assert_eq!(health.audio, ComponentHealth::NotApplicable);
        assert_eq!(health.network, ComponentHealth::NotApplicable);
        assert_eq!(health.storage, ComponentHealth::NotApplicable);
        assert!(health.issues.is_empty());
    }

    #[tokio::test]
    async fn health_monitor_reports_unhealthy_when_session_stopped() {
        let mock = MockCli::new(crate::MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Stopped,
            ..Default::default()
        });

        let config = crate::WaydroidAdapterConfig::default();
        let monitor = HealthMonitor::new(Arc::new(mock), config);

        let health = monitor.check().await.unwrap();
        assert!(!health.healthy);
        assert_eq!(health.binder, ComponentHealth::Unhealthy);
        assert_eq!(health.android_services, ComponentHealth::Unhealthy);
    }

    #[tokio::test]
    async fn evaluate_session_status_avoids_duplicate_cli_probe() {
        let mock = MockCli::new(crate::MockConfig {
            waydroid_installed: true,
            version: "1.6.3".to_string(),
            session_state: SessionState::Stopped,
            fail_commands: vec!["status".to_string()],
            ..Default::default()
        });
        let monitor = HealthMonitor::new(Arc::new(mock), crate::WaydroidAdapterConfig::default());
        let pre_polled = SessionStatus {
            state: SessionState::Running,
            container_state: Some("RUNNING".to_string()),
            container_name: Some("waydroid".to_string()),
            container_pid: Some(4242),
            started_at: None,
            binder_ready: Some(true),
            android_booted: Some(true),
            surfaceflinger_ready: Some(true),
            package_manager_ready: Some(true),
        };
        let health = monitor.evaluate_session_status(&pre_polled).await;
        assert!(health.healthy);
        assert_eq!(health.binder, ComponentHealth::Healthy);
        assert_eq!(health.android_services, ComponentHealth::Healthy);
        assert_eq!(health.graphics, ComponentHealth::Healthy);
        assert!(monitor.status().await.healthy);
    }
}
