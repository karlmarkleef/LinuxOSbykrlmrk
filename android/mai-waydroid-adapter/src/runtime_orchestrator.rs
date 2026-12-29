//! MAI Runtime Orchestrator - State machine for Waydroid session lifecycle
//!
//! This module implements the Runtime Orchestrator state machine that manages
//! the Waydroid session lifecycle, distinct from individual application lifecycles.
//!
//! ## State Separation
//!
//! - **Desired State**: What the user/requester wants (e.g., "session running")
//! - **Observed State**: What Waydroid actually reports (polled via CLI)
//! - **Runtime State**: MAI internal state (registry, bridges, etc.)
//! - **Android Session State**: Inside container (booted, PM ready, etc.)
//! - **Application State**: Per-app (Stopped/Running/Paused/Crashed)

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, info, warn};

use crate::{HealthStatus, RuntimeStatus, SessionState, WaydroidAdapterTrait};
use mai_core::MaiError;

/// Runtime Orchestrator specific errors
#[derive(Error, Debug)]
pub enum OrchestratorError {
    #[error("Waydroid adapter not available: {0}")]
    AdapterUnavailable(String),

    #[error("Invalid state transition: {from:?} -> {to:?}")]
    InvalidTransition {
        from: OrchestratorState,
        to: OrchestratorState,
    },

    #[error("Operation timed out: {operation} after {timeout_secs}s")]
    Timeout {
        operation: String,
        timeout_secs: u64,
    },

    #[error("Waydroid session error: {0}")]
    SessionError(String),

    #[error("Health check failed: {0}")]
    HealthCheckFailed(String),

    #[error("Concurrent operation conflict: {0}")]
    ConcurrencyError(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("MAI core error: {0}")]
    MaiCoreError(#[from] MaiError),
}

/// High-level orchestrator states (Desired/Observed)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OrchestratorState {
    /// Not initialized, no Waydroid session
    #[default]
    Uninitialized,
    /// Initializing Waydroid adapter and checking prerequisites
    Initializing,
    /// Ready to start session (Waydroid available, session stopped)
    Ready,
    /// Starting Waydroid session (session start requested)
    StartingSession,
    /// Waydroid session running, Android booted
    SessionRunning,
    /// Stopping Waydroid session
    StoppingSession,
    /// Error state, requires intervention
    Failed,
    /// Shutting down
    Shutdown,
}

impl OrchestratorState {
    /// Check if transition is valid
    pub fn can_transition_to(&self, new_state: OrchestratorState) -> bool {
        use OrchestratorState::*;
        match (self, new_state) {
            (Uninitialized, Initializing) => true,
            (Initializing, Ready) => true,
            (Initializing, Failed) => true,
            (Ready, StartingSession) => true,
            (Ready, Shutdown) => true,
            (StartingSession, SessionRunning) => true,
            (StartingSession, Failed) => true,
            (StartingSession, Ready) => true, // startup failed, back to ready
            (SessionRunning, StoppingSession) => true,
            (SessionRunning, Failed) => true,
            (StoppingSession, Ready) => true,
            (StoppingSession, Failed) => true,
            (Failed, Initializing) => true, // retry
            (Failed, Shutdown) => true,
            (_, Shutdown) => true,
            _ if *self == new_state => true,
            _ => false,
        }
    }

    /// Check if this is a terminal state
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            OrchestratorState::Failed | OrchestratorState::Shutdown
        )
    }

    /// Check if session is expected to be running
    pub fn expects_session_running(&self) -> bool {
        matches!(self, OrchestratorState::SessionRunning)
    }
}

/// Desired state from user/requester
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DesiredState {
    #[default]
    SessionStopped,
    SessionRunning,
    Shutdown,
}

/// Observed state from Waydroid
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservedState {
    pub session_state: SessionState,
    pub session_status: Option<crate::SessionStatus>,
    pub health: HealthStatus,
    pub last_poll: SystemTime,
    pub poll_errors: u32,
}

impl Default for ObservedState {
    fn default() -> Self {
        Self {
            session_state: SessionState::Stopped,
            session_status: None,
            health: HealthStatus::default(),
            last_poll: SystemTime::now(),
            poll_errors: 0,
        }
    }
}

/// Runtime Orchestrator configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrchestratorConfig {
    /// Poll interval for observed state
    pub poll_interval: Duration,
    /// Maximum poll errors before marking unhealthy
    pub max_poll_errors: u32,
    /// Session startup timeout
    pub session_startup_timeout: Duration,
    /// Session shutdown timeout
    pub session_shutdown_timeout: Duration,
    /// Enable automatic recovery
    pub auto_recovery: bool,
    /// Maximum recovery attempts
    pub max_recovery_attempts: u32,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(10),
            max_poll_errors: 5,
            session_startup_timeout: Duration::from_secs(120),
            session_shutdown_timeout: Duration::from_secs(30),
            auto_recovery: true,
            max_recovery_attempts: 3,
        }
    }
}

/// Orchestrator event for external consumers
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OrchestratorEvent {
    StateChanged {
        from: OrchestratorState,
        to: OrchestratorState,
    },
    DesiredStateChanged(DesiredState),
    ObservedStateChanged(ObservedState),
    HealthChanged(HealthStatus),
    SessionStarted,
    SessionStopped,
    SessionFailed(String),
    RecoveryAttempt(u32),
    Shutdown,
}

/// Runtime Orchestrator - manages Waydroid session lifecycle
pub struct RuntimeOrchestrator {
    config: OrchestratorConfig,
    adapter: Arc<dyn WaydroidAdapterTrait>,
    state: Arc<RwLock<OrchestratorState>>,
    desired_state: Arc<RwLock<DesiredState>>,
    observed_state: Arc<RwLock<ObservedState>>,
    event_tx: mpsc::UnboundedSender<OrchestratorEvent>,
    event_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<OrchestratorEvent>>>,
    recovery_attempts: Arc<RwLock<u32>>,
    running: Arc<RwLock<bool>>,
    reconcile_lock: Arc<tokio::sync::Mutex<()>>,
}

impl RuntimeOrchestrator {
    /// Create a new Runtime Orchestrator
    pub fn new(adapter: Arc<dyn WaydroidAdapterTrait>, config: OrchestratorConfig) -> Self {
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        Self {
            config,
            adapter,
            state: Arc::new(RwLock::new(OrchestratorState::Uninitialized)),
            desired_state: Arc::new(RwLock::new(DesiredState::default())),
            observed_state: Arc::new(RwLock::new(ObservedState::default())),
            event_tx,
            event_rx: Arc::new(tokio::sync::Mutex::new(event_rx)),
            recovery_attempts: Arc::new(RwLock::new(0)),
            running: Arc::new(RwLock::new(false)),
            reconcile_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Get current orchestrator state
    pub async fn state(&self) -> OrchestratorState {
        *self.state.read().await
    }

    /// Get desired state
    pub async fn desired_state(&self) -> DesiredState {
        *self.desired_state.read().await
    }

    /// Get observed state
    pub async fn observed_state(&self) -> ObservedState {
        self.observed_state.read().await.clone()
    }

    /// Get event receiver
    pub async fn events(&self) -> Option<OrchestratorEvent> {
        self.event_rx.lock().await.recv().await
    }

    /// Initialize the orchestrator
    pub async fn initialize(&self) -> Result<(), OrchestratorError> {
        info!("Initializing Runtime Orchestrator");

        *self.state.write().await = OrchestratorState::Initializing;
        self.emit_event(OrchestratorEvent::StateChanged {
            from: OrchestratorState::Uninitialized,
            to: OrchestratorState::Initializing,
        })
        .await;

        // Initialize Waydroid adapter
        self.adapter
            .initialize()
            .await
            .map_err(|e| OrchestratorError::AdapterUnavailable(e.to_string()))?;

        // Initial state poll
        self.poll_observed_state().await?;

        *self.state.write().await = OrchestratorState::Ready;
        self.emit_event(OrchestratorEvent::StateChanged {
            from: OrchestratorState::Initializing,
            to: OrchestratorState::Ready,
        })
        .await;

        info!("Runtime Orchestrator initialized successfully");
        Ok(())
    }

    /// Request a desired state change
    pub async fn set_desired_state(&self, desired: DesiredState) -> Result<(), OrchestratorError> {
        let current_desired = *self.desired_state.read().await;
        if current_desired == desired {
            return Ok(());
        }

        info!(
            "Desired state change: {:?} -> {:?}",
            current_desired, desired
        );
        *self.desired_state.write().await = desired;
        self.emit_event(OrchestratorEvent::DesiredStateChanged(desired))
            .await;

        // Trigger reconciliation
        self.reconcile().await
    }

    /// Start the orchestrator (begins polling and reconciliation)
    pub async fn start(&self) -> Result<(), OrchestratorError> {
        let mut running = self.running.write().await;
        if *running {
            return Ok(());
        }
        *running = true;
        drop(running);

        // Start background tasks
        self.start_polling_task().await;
        self.start_reconciliation_task().await;

        info!("Runtime Orchestrator started");
        Ok(())
    }

    /// Stop the orchestrator
    pub async fn stop(&self) -> Result<(), OrchestratorError> {
        let mut running = self.running.write().await;
        if !*running {
            return Ok(());
        }
        *running = false;
        drop(running);

        // Request shutdown
        self.set_desired_state(DesiredState::Shutdown).await?;

        // Wait for shutdown
        let shutdown_timeout = Duration::from_secs(10);
        let start = SystemTime::now();

        while start.elapsed().unwrap_or(Duration::MAX) < shutdown_timeout {
            if self.state().await == OrchestratorState::Shutdown {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        info!("Runtime Orchestrator stopped");
        Ok(())
    }

    /// Get full runtime status
    pub async fn runtime_status(&self) -> Result<RuntimeStatus, OrchestratorError> {
        self.adapter
            .runtime_status()
            .await
            .map_err(|e| OrchestratorError::AdapterUnavailable(e.to_string()))
    }

    /// Force a state poll
    pub async fn poll_now(&self) -> Result<(), OrchestratorError> {
        self.poll_observed_state().await
    }

    /// Force reconciliation
    pub async fn reconcile_now(&self) -> Result<(), OrchestratorError> {
        self.reconcile().await
    }

    // Private methods

    async fn emit_event(&self, event: OrchestratorEvent) {
        let _ = self.event_tx.send(event);
    }

    async fn poll_observed_state(&self) -> Result<(), OrchestratorError> {
        let runtime_status = self
            .adapter
            .runtime_status()
            .await
            .map_err(|e| OrchestratorError::AdapterUnavailable(e.to_string()))?;

        let mut observed = self.observed_state.write().await;
        observed.session_state = runtime_status.session.state;
        observed.session_status = Some(runtime_status.session);
        let health = runtime_status.health.clone();
        observed.health = health.clone();
        observed.last_poll = SystemTime::now();

        if !health.healthy {
            observed.poll_errors = observed.poll_errors.saturating_add(1);
        } else {
            observed.poll_errors = 0;
        }

        let observed_clone = observed.clone();
        drop(observed);

        self.emit_event(OrchestratorEvent::ObservedStateChanged(observed_clone))
            .await;
        self.emit_event(OrchestratorEvent::HealthChanged(health))
            .await;

        Ok(())
    }

    async fn start_polling_task(&self) {
        let adapter = self.adapter.clone();
        let observed_state = self.observed_state.clone();
        let running = self.running.clone();
        let poll_interval = self.config.poll_interval;
        let event_tx = self.event_tx.clone();
        let max_errors = self.config.max_poll_errors;

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(poll_interval);
            while *running.read().await {
                interval.tick().await;

                let runtime_status = match adapter.runtime_status().await {
                    Ok(s) => s,
                    Err(e) => {
                        warn!("Poll failed: {}", e);
                        let mut obs = observed_state.write().await;
                        obs.poll_errors = obs.poll_errors.saturating_add(1);
                        if obs.poll_errors >= max_errors {
                            // Too many errors, could trigger recovery
                        }
                        continue;
                    }
                };

                let mut obs = observed_state.write().await;
                obs.session_state = runtime_status.session.state;
                obs.session_status = Some(runtime_status.session);
                let health = runtime_status.health.clone();
                obs.health = health.clone();
                obs.last_poll = SystemTime::now();

                if !health.healthy {
                    obs.poll_errors = obs.poll_errors.saturating_add(1);
                } else {
                    obs.poll_errors = 0;
                }

                let obs_clone = obs.clone();
                drop(obs);

                let _ = event_tx.send(OrchestratorEvent::ObservedStateChanged(obs_clone.clone()));
                let _ = event_tx.send(OrchestratorEvent::HealthChanged(obs_clone.health));
            }
        });
    }

    async fn start_reconciliation_task(&self) {
        let this = self.clone_for_reconciliation();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            while *this.running.read().await {
                interval.tick().await;
                if let Err(e) = this.reconcile().await {
                    warn!("Reconciliation failed: {}", e);
                }
            }
        });
    }

    fn clone_for_reconciliation(&self) -> ReconciliationHandle {
        ReconciliationHandle {
            adapter: self.adapter.clone(),
            state: self.state.clone(),
            desired_state: self.desired_state.clone(),
            observed_state: self.observed_state.clone(),
            event_tx: self.event_tx.clone(),
            recovery_attempts: self.recovery_attempts.clone(),
            running: self.running.clone(),
            reconcile_lock: self.reconcile_lock.clone(),
            config: self.config.clone(),
        }
    }

    async fn reconcile(&self) -> Result<(), OrchestratorError> {
        self.clone_for_reconciliation().reconcile().await
    }
}

/// Handle for reconciliation task (avoids holding self across await)
struct ReconciliationHandle {
    adapter: Arc<dyn WaydroidAdapterTrait>,
    state: Arc<RwLock<OrchestratorState>>,
    desired_state: Arc<RwLock<DesiredState>>,
    observed_state: Arc<RwLock<ObservedState>>,
    event_tx: mpsc::UnboundedSender<OrchestratorEvent>,
    recovery_attempts: Arc<RwLock<u32>>,
    running: Arc<RwLock<bool>>,
    reconcile_lock: Arc<tokio::sync::Mutex<()>>,
    config: OrchestratorConfig,
}

impl ReconciliationHandle {
    async fn state(&self) -> OrchestratorState {
        *self.state.read().await
    }

    async fn reconcile(&self) -> Result<(), OrchestratorError> {
        let _reconcile_guard = self.reconcile_lock.lock().await;
        let desired = *self.desired_state.read().await;
        let current = self.state().await;
        let observed = self.observed_state.read().await.clone();

        debug!(
            "Reconcile: current={:?}, desired={:?}, observed={:?}",
            current, desired, observed.session_state
        );

        match (current, desired) {
            (OrchestratorState::Uninitialized, _) => {}
            (OrchestratorState::Initializing, _) => {}

            (OrchestratorState::Ready, DesiredState::SessionRunning) => {
                self.transition_state(OrchestratorState::StartingSession)
                    .await?;
                if let Err(e) = self.adapter.start_session().await {
                    self.transition_state(OrchestratorState::Failed).await?;
                    self.emit_event(OrchestratorEvent::SessionFailed(e.to_string()))
                        .await;
                    return Err(OrchestratorError::SessionError(e.to_string()));
                }
                *self.recovery_attempts.write().await = 0;
                self.transition_state(OrchestratorState::SessionRunning)
                    .await?;
                self.emit_event(OrchestratorEvent::SessionStarted).await;
            }

            (OrchestratorState::Ready, DesiredState::Shutdown) => {
                self.transition_state(OrchestratorState::Shutdown).await?;
            }

            (OrchestratorState::StartingSession, DesiredState::SessionRunning) => {}

            (OrchestratorState::StartingSession, DesiredState::SessionStopped) => {
                self.transition_state(OrchestratorState::Ready).await?;
            }

            (OrchestratorState::StartingSession, DesiredState::Shutdown) => {
                let _ = self.adapter.stop_session().await;
                self.transition_state(OrchestratorState::Shutdown).await?;
            }

            (OrchestratorState::SessionRunning, DesiredState::SessionStopped) => {
                self.transition_state(OrchestratorState::StoppingSession)
                    .await?;
                if let Err(e) = self.adapter.stop_session().await {
                    self.transition_state(OrchestratorState::Failed).await?;
                    return Err(OrchestratorError::SessionError(e.to_string()));
                }
                self.transition_state(OrchestratorState::Ready).await?;
                self.emit_event(OrchestratorEvent::SessionStopped).await;
            }

            (OrchestratorState::SessionRunning, DesiredState::Shutdown) => {
                self.transition_state(OrchestratorState::StoppingSession)
                    .await?;
                let _ = self.adapter.stop_session().await;
                self.transition_state(OrchestratorState::Shutdown).await?;
            }

            (OrchestratorState::StoppingSession, _) => {}

            (OrchestratorState::Failed, DesiredState::SessionRunning) => {
                if self.config.auto_recovery {
                    let attempts = *self.recovery_attempts.read().await;
                    if attempts < self.config.max_recovery_attempts {
                        let next_attempt = attempts + 1;
                        *self.recovery_attempts.write().await = next_attempt;
                        self.emit_event(OrchestratorEvent::RecoveryAttempt(next_attempt))
                            .await;
                        self.transition_state(OrchestratorState::Initializing)
                            .await?;
                        match self.adapter.initialize().await {
                            Ok(()) => {
                                self.transition_state(OrchestratorState::Ready).await?;
                            }
                            Err(error) => {
                                self.transition_state(OrchestratorState::Failed).await?;
                                return Err(OrchestratorError::AdapterUnavailable(
                                    error.to_string(),
                                ));
                            }
                        }
                    } else {
                        warn!("Max recovery attempts reached, staying in Failed state");
                    }
                }
            }

            (OrchestratorState::Failed, DesiredState::Shutdown) => {
                self.transition_state(OrchestratorState::Shutdown).await?;
            }

            (OrchestratorState::Shutdown, _) => {}

            _ => {}
        }

        // Detect an unexpected session drop while SessionRunning is desired and
        // execute bounded recovery without spinning infinitely.
        if current == OrchestratorState::SessionRunning
            && desired == DesiredState::SessionRunning
            && matches!(
                observed.session_state,
                SessionState::Stopped | SessionState::Failed
            )
        {
            warn!(
                "Session observed as {:?} while desired Running",
                observed.session_state
            );
            if self.config.auto_recovery {
                let attempts = *self.recovery_attempts.read().await;
                if attempts < self.config.max_recovery_attempts {
                    let next_attempt = attempts + 1;
                    *self.recovery_attempts.write().await = next_attempt;
                    self.emit_event(OrchestratorEvent::RecoveryAttempt(next_attempt))
                        .await;
                    let backoff_ms = 250u64.saturating_mul(1u64 << (next_attempt - 1).min(4));
                    tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                    self.transition_state(OrchestratorState::Failed).await?;
                    self.transition_state(OrchestratorState::Initializing)
                        .await?;
                    if let Err(error) = self.adapter.initialize().await {
                        self.transition_state(OrchestratorState::Failed).await?;
                        return Err(OrchestratorError::AdapterUnavailable(error.to_string()));
                    }
                    self.transition_state(OrchestratorState::Ready).await?;
                    self.transition_state(OrchestratorState::StartingSession)
                        .await?;
                    if let Err(error) = self.adapter.start_session().await {
                        self.transition_state(OrchestratorState::Failed).await?;
                        self.emit_event(OrchestratorEvent::SessionFailed(error.to_string()))
                            .await;
                        return Err(OrchestratorError::SessionError(error.to_string()));
                    }
                    self.transition_state(OrchestratorState::SessionRunning)
                        .await?;
                    self.emit_event(OrchestratorEvent::SessionStarted).await;
                } else {
                    warn!(
                        "Max recovery attempts reached after session drop; transitioning to Failed"
                    );
                    self.transition_state(OrchestratorState::Failed).await?;
                }
            }
        }

        Ok(())
    }

    async fn transition_state(
        &self,
        new_state: OrchestratorState,
    ) -> Result<(), OrchestratorError> {
        let mut state = self.state.write().await;
        let current = *state;

        if !current.can_transition_to(new_state) {
            return Err(OrchestratorError::InvalidTransition {
                from: current,
                to: new_state,
            });
        }

        if current != new_state {
            info!(
                "Orchestrator state transition: {:?} -> {:?}",
                current, new_state
            );
            *state = new_state;
            drop(state);

            self.emit_event(OrchestratorEvent::StateChanged {
                from: current,
                to: new_state,
            })
            .await;
        }

        Ok(())
    }

    async fn emit_event(&self, event: OrchestratorEvent) {
        let _ = self.event_tx.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SessionState, WaydroidAdapter, WaydroidAdapterConfig};

    async fn create_test_orchestrator() -> (RuntimeOrchestrator, Arc<dyn WaydroidAdapterTrait>) {
        let config = WaydroidAdapterConfig {
            use_mock: true,
            mock_config: Some(crate::MockConfig {
                waydroid_installed: true,
                version: "1.6.3".to_string(),
                session_state: SessionState::Stopped,
                ..Default::default()
            }),
            ..Default::default()
        };

        let adapter = Arc::new(WaydroidAdapter::new(config).await.unwrap());
        adapter.initialize().await.unwrap();

        let orchestrator = RuntimeOrchestrator::new(adapter.clone(), OrchestratorConfig::default());
        (orchestrator, adapter)
    }

    #[tokio::test]
    async fn orchestrator_initializes() {
        let (orchestrator, _) = create_test_orchestrator().await;
        orchestrator.initialize().await.unwrap();
        assert_eq!(orchestrator.state().await, OrchestratorState::Ready);
    }

    #[tokio::test]
    async fn orchestrator_starts_session() {
        let (orchestrator, _) = create_test_orchestrator().await;
        orchestrator.initialize().await.unwrap();

        orchestrator
            .set_desired_state(DesiredState::SessionRunning)
            .await
            .unwrap();

        // Wait for transition
        for _ in 0..20 {
            if orchestrator.state().await == OrchestratorState::SessionRunning {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        assert_eq!(
            orchestrator.state().await,
            OrchestratorState::SessionRunning
        );
    }

    #[tokio::test]
    async fn orchestrator_stops_session() {
        let (orchestrator, _) = create_test_orchestrator().await;
        orchestrator.initialize().await.unwrap();
        orchestrator
            .set_desired_state(DesiredState::SessionRunning)
            .await
            .unwrap();

        // Wait for session running
        for _ in 0..20 {
            if orchestrator.state().await == OrchestratorState::SessionRunning {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        orchestrator
            .set_desired_state(DesiredState::SessionStopped)
            .await
            .unwrap();

        // Wait for transition
        for _ in 0..20 {
            if orchestrator.state().await == OrchestratorState::Ready {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        assert_eq!(orchestrator.state().await, OrchestratorState::Ready);
    }

    #[tokio::test]
    async fn orchestrator_state_transitions_valid() {
        assert!(
            OrchestratorState::Uninitialized.can_transition_to(OrchestratorState::Initializing)
        );
        assert!(OrchestratorState::Initializing.can_transition_to(OrchestratorState::Ready));
        assert!(OrchestratorState::Ready.can_transition_to(OrchestratorState::StartingSession));
        assert!(
            OrchestratorState::StartingSession.can_transition_to(OrchestratorState::SessionRunning)
        );
        assert!(
            OrchestratorState::SessionRunning.can_transition_to(OrchestratorState::StoppingSession)
        );
        assert!(OrchestratorState::StoppingSession.can_transition_to(OrchestratorState::Ready));
        assert!(OrchestratorState::Failed.can_transition_to(OrchestratorState::Initializing));
        assert!(!OrchestratorState::Ready.can_transition_to(OrchestratorState::SessionRunning)); // must go through StartingSession
        assert!(
            !OrchestratorState::SessionRunning
                .can_transition_to(OrchestratorState::StartingSession)
        );
    }

    #[tokio::test]
    async fn orchestrator_recovery_transitions_failed_to_ready_instead_of_wedging() {
        let (orchestrator, _) = create_test_orchestrator().await;
        orchestrator.initialize().await.unwrap();
        *orchestrator.state.write().await = OrchestratorState::Failed;
        *orchestrator.desired_state.write().await = DesiredState::SessionRunning;

        orchestrator.reconcile_now().await.unwrap();
        assert_eq!(orchestrator.state().await, OrchestratorState::Ready);

        orchestrator.reconcile_now().await.unwrap();
        assert_eq!(
            orchestrator.state().await,
            OrchestratorState::SessionRunning
        );
    }
}
