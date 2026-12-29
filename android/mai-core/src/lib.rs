//! MAI Core - Android Application Lifecycle Management for Mark Linux
//!
//! This crate provides the core runtime for managing Android application
// lifecycles within the Mark Linux desktop environment.
//!
//! ## Architecture
//!
//! The MAI Core manages the complete lifecycle of Android applications
// running as independent Wayland windows within the Mark Linux Hyprland
// desktop environment.
//!
//! ## Features
//!
//! - Application lifecycle management (launch, pause, resume, stop)
//! - Process isolation and sandboxing
//! - Application state persistence (save/restore)
//! - Inter-process communication with MAI bridges
//! - Application metadata management (icons, names, categories)
//! - Startup/shutdown sequencing

pub mod app_lifecycle;
pub mod app_registry;
pub mod app_state;
pub mod ipc;
pub mod metadata;
pub mod runtime_driver;

pub use self::app_registry::{
    AppQuery, AppRegistry, InstallState, RegisteredApp, RegistryError, RegistryResult,
    RegistryStats, RegistryStats as AppRegistryStats, ValidationReport,
};
pub use self::runtime_driver::AndroidRuntimeDriver;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::SystemTime;

use anyhow::Result;
use parking_lot::RwLock as ParkingRwLock;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};

/// Result type for MAI Core operations
pub type MaiResult<T> = Result<T, MaiError>;

/// MAI Core specific errors
#[derive(Error, Debug)]
pub enum MaiError {
    #[error("Application not found: {0}")]
    AppNotFound(String),

    #[error("Application already running: {0}")]
    AppAlreadyRunning(String),

    #[error("Application not running: {0}")]
    AppNotRunning(String),

    #[error("Invalid application state transition: {0} -> {1}")]
    InvalidStateTransition(String, String),

    #[error("IPC communication error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("UUID parse error: {0}")]
    UuidError(#[from] uuid::Error),

    #[error("Invalid application state: {0}")]
    InvalidState(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Resource not available: {0}")]
    ResourceUnavailable(String),

    #[error("Operation is not supported by the configured runtime: {0}")]
    UnsupportedOperation(String),

    #[error("Process launch failed: {0}")]
    ProcessLaunchFailed(String),

    #[error("Lifecycle operation timed out: {0}")]
    Timeout(String),

    #[error("Process stop failed: {0}")]
    ProcessStopFailed(String),

    /// A stop request completed without stopping the process; callers should
    /// restore the pre-stop active state when it is still known.
    #[error("Android process is confirmed still running: {0}")]
    ProcessStillRunning(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),
}

/// Unique identifier for an Android application
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AppId(pub String);

impl AppId {
    pub fn new(package_name: String, activity_name: String) -> Self {
        Self(format!("{}/{}", package_name, activity_name))
    }

    pub fn package_name(&self) -> &str {
        self.0.split('/').next().unwrap_or(&self.0)
    }

    pub fn activity_name(&self) -> &str {
        self.0.split('/').nth(1).unwrap_or("")
    }
}

impl std::fmt::Display for AppId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Unique identifier for a Wayland window
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowId(pub u64);

impl WindowId {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for WindowId {
    fn default() -> Self {
        Self::new()
    }
}

/// Application state machine
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord, Default)]
pub enum AppState {
    /// Application is stopped/not running
    #[default]
    Stopped,
    /// Application is starting up
    Starting,
    /// Android process is confirmed running; this does not imply a rendered window
    Running,
    /// Application is paused (in background)
    Paused,
    /// Application is resuming from paused state
    Resuming,
    /// Application is stopping
    Stopping,
    /// Application crashed
    Crashed,
    /// Application is being suspended (state saved)
    Suspending,
    /// Application is being restored from suspended state
    Restoring,
}

impl AppState {
    /// Check if the application is in a running state
    pub fn is_running(&self) -> bool {
        matches!(self, AppState::Running | AppState::Resuming)
    }

    /// Check if the application can transition to the given state.
    ///
    /// Transition rules are defined by [`AppState::valid_next_states`];
    /// this method is a single source of truth so the two cannot drift
    /// apart.
    pub fn can_transition_to(&self, new_state: AppState) -> bool {
        self.valid_next_states().contains(&new_state)
    }

    /// Get valid next states
    pub fn valid_next_states(&self) -> Vec<AppState> {
        use AppState::*;
        match self {
            Stopped => vec![Starting],
            Starting => vec![Running, Crashed],
            Running => vec![Paused, Stopping, Suspending],
            Paused => vec![Resuming, Stopping],
            Resuming => vec![Running, Paused, Crashed],
            Suspending => vec![Stopped, Crashed],
            Restoring => vec![Running, Crashed],
            Stopping => vec![Running, Paused, Stopped, Crashed],
            Crashed => vec![Stopped, Starting, Stopping, Running],
        }
    }
}

/// Android application metadata
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppMetadata {
    pub package_name: String,
    pub activity_name: String,
    pub label: String,
    pub version_name: String,
    pub version_code: i64,
    pub icon_path: Option<String>,
    pub categories: Vec<String>,
    pub permissions: Vec<String>,
    pub min_sdk_version: i32,
    pub target_sdk_version: i32,
    pub supports_native_x86_64: bool,
    #[serde(default)]
    pub supports_native_x86: bool,
    pub supports_native_arm64: bool,
    #[serde(default)]
    pub supports_native_arm32: bool,
    pub requires_arm_translation: bool,
    pub icon_data: Option<Vec<u8>>,
    /// SHA-256 fingerprint (64 hex chars) of the verified APK signing
    /// certificate recorded at install/update time; `None` when unknown.
    #[serde(default)]
    pub signer_sha256: Option<String>,
}

/// Application runtime information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRuntimeInfo {
    pub app_id: AppId,
    pub state: AppState,
    pub window_id: Option<WindowId>,
    pub pid: Option<u32>,
    pub started_at: Option<SystemTime>,
    pub last_activity: SystemTime,
    pub cpu_usage: f32,
    pub memory_usage: u64,
    pub gpu_memory: Option<u64>,
}

impl Default for AppRuntimeInfo {
    fn default() -> Self {
        Self {
            app_id: AppId("unknown/unknown".to_string()),
            state: AppState::Stopped,
            window_id: None,
            pid: None,
            started_at: None,
            last_activity: SystemTime::now(),
            cpu_usage: 0.0,
            memory_usage: 0,
            gpu_memory: None,
        }
    }
}

/// Application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub app_id: AppId,
    pub metadata: AppMetadata,
    pub window_config: WindowConfig,
    pub resource_limits: ResourceLimits,
    pub auto_start: bool,
    pub auto_restart: bool,
    pub restart_policy: RestartPolicy,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            app_id: AppId("com.example.app/MainActivity".to_string()),
            metadata: AppMetadata::default(),
            window_config: WindowConfig::default(),
            resource_limits: ResourceLimits::default(),
            auto_start: false,
            auto_restart: true,
            restart_policy: RestartPolicy::OnFailure,
        }
    }
}

/// Window configuration for Android apps
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowConfig {
    pub initial_width: u32,
    pub initial_height: u32,
    pub min_width: u32,
    pub min_height: u32,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub resizable: bool,
    pub fullscreen: bool,
    pub always_on_top: bool,
    pub decorations: bool,
    pub opacity: f32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            initial_width: 1024,
            initial_height: 768,
            min_width: 320,
            min_height: 240,
            max_width: None,
            max_height: None,
            resizable: true,
            fullscreen: false,
            always_on_top: false,
            decorations: true,
            opacity: 1.0,
        }
    }
}

/// Resource limits for an application
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceLimits {
    pub max_memory_mb: Option<u64>,
    pub max_cpu_percent: Option<f32>,
    pub max_gpu_memory_mb: Option<u64>,
    pub max_fds: Option<u64>,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_memory_mb: Some(2048),
            max_cpu_percent: Some(80.0),
            max_gpu_memory_mb: Some(1024),
            max_fds: Some(1024),
        }
    }
}

/// Restart policy for applications
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RestartPolicy {
    Never,
    Always,
    #[default]
    OnFailure,
    UnlessStopped,
}

/// Application runtime handle
pub struct AppHandle {
    pub app_id: AppId,
    pub config: Arc<AppConfig>,
    state: Arc<RwLock<AppState>>,
    runtime_info: Arc<RwLock<AppRuntimeInfo>>,
    pub window_id: Arc<RwLock<Option<WindowId>>>,
    pub tx: mpsc::UnboundedSender<AppCommand>,
    pub rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AppCommand>>>,
}

impl AppHandle {
    pub fn new(app_id: AppId, config: AppConfig) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let runtime_info = AppRuntimeInfo {
            app_id: app_id.clone(),
            ..Default::default()
        };
        Self {
            app_id,
            config: Arc::new(config),
            state: Arc::new(RwLock::new(AppState::Stopped)),
            runtime_info: Arc::new(RwLock::new(runtime_info)),
            window_id: Arc::new(RwLock::new(None)),
            tx,
            rx: Arc::new(tokio::sync::Mutex::new(rx)),
        }
    }

    /// Get current application state
    pub async fn state(&self) -> AppState {
        *self.state.read().await
    }

    /// Set application state with validation
    pub(crate) async fn set_state(&self, new_state: AppState) -> Result<(), MaiError> {
        // Acquire both locks before mutating either value. There are no await
        // points after the state write, so canceling this future cannot leave
        // state changed while last_activity remains stale.
        let mut runtime_info = self.runtime_info.write().await;
        let mut state = self.state.write().await;
        let current = *state;
        if !current.can_transition_to(new_state) {
            return Err(MaiError::InvalidStateTransition(
                format!("{:?}", current),
                format!("{:?}", new_state),
            ));
        }
        *state = new_state;
        runtime_info.state = new_state;
        runtime_info.last_activity = std::time::SystemTime::now();
        Ok(())
    }

    /// Get runtime information
    pub async fn runtime_info(&self) -> AppRuntimeInfo {
        self.runtime_info.read().await.clone()
    }

    /// Set window ID
    pub async fn set_window_id(&self, window_id: WindowId) {
        *self.window_id.write().await = Some(window_id);
    }

    /// Get window ID
    pub async fn window_id(&self) -> Option<WindowId> {
        *self.window_id.read().await
    }

    /// Send command to application
    pub fn send_command(&self, cmd: AppCommand) -> Result<(), MaiError> {
        self.tx.send(cmd).map_err(|_| {
            MaiError::IpcError(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "Command channel closed",
            ))
        })
    }
}

/// Application commands sent via IPC
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AppCommand {
    Start,
    Stop,
    Pause,
    Resume,
    Suspend,
    Restore,
    Resize { width: u32, height: u32 },
    Move { x: i32, y: i32 },
    Focus,
    Blur,
    SetFullscreen(bool),
    SetTitle(String),
    SetIcon(Vec<u8>),
    SetState(AppState),
    Custom(String, serde_json::Value),
}

/// Core MAI runtime managing all Android applications
pub struct MaiRuntime {
    apps: Arc<RwLock<HashMap<AppId, Arc<AppHandle>>>>,
    config: Arc<RuntimeConfig>,
    command_tx: mpsc::UnboundedSender<RuntimeCommand>,
    #[allow(dead_code)]
    command_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<RuntimeCommand>>>,
    #[allow(dead_code)]
    event_tx: mpsc::UnboundedSender<RuntimeEvent>,
    event_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<RuntimeEvent>>>,
    runtime_driver: Arc<ParkingRwLock<Option<Arc<dyn AndroidRuntimeDriver>>>>,
}

impl MaiRuntime {
    pub fn new(config: RuntimeConfig) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        Self {
            apps: Arc::new(RwLock::new(HashMap::new())),
            config: Arc::new(config),
            command_tx: cmd_tx,
            command_rx: Arc::new(tokio::sync::Mutex::new(cmd_rx)),
            event_tx,
            event_rx: Arc::new(tokio::sync::Mutex::new(event_rx)),
            runtime_driver: Arc::new(ParkingRwLock::new(None)),
        }
    }

    /// Register a new application
    pub async fn register_app(&self, config: AppConfig) -> Result<Arc<AppHandle>, MaiError> {
        let app_id = config.app_id.clone();
        let handle = Arc::new(AppHandle::new(config.app_id.clone(), config.clone()));

        // Check and insert under one write lock so concurrent registrations
        // cannot replace the handle that won the registration race.
        {
            let mut apps = self.apps.write().await;
            match apps.entry(app_id.clone()) {
                std::collections::hash_map::Entry::Occupied(_) => {
                    return Err(MaiError::AppAlreadyRunning(app_id.0));
                }
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(handle.clone());
                }
            }
        }

        // Start command processing task
        let handle_clone = handle.clone();
        let runtime_apps = self.apps.clone();
        let runtime_driver = self.runtime_driver.clone();
        let app_id = config.app_id.clone();

        tokio::spawn(async move {
            let rx = handle_clone.rx.clone();
            Self::process_commands(rx, handle_clone, runtime_apps, runtime_driver, app_id).await;
        });

        Ok(handle)
    }

    /// Get application handle by ID
    pub async fn get_app(&self, app_id: &AppId) -> Option<Arc<AppHandle>> {
        self.apps.read().await.get(app_id).cloned()
    }

    /// Remove an application
    pub async fn unregister_app(&self, app_id: &AppId) -> bool {
        self.apps.write().await.remove(app_id).is_some()
    }

    /// List all registered applications
    pub async fn list_apps(&self) -> Vec<AppId> {
        self.apps.read().await.keys().cloned().collect()
    }

    /// Get runtime configuration
    pub fn config(&self) -> &RuntimeConfig {
        &self.config
    }

    /// Send runtime command
    pub fn send_command(&self, cmd: RuntimeCommand) -> Result<(), MaiError> {
        self.command_tx.send(cmd).map_err(|_| {
            MaiError::IpcError(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "Command channel closed",
            ))
        })
    }

    /// Set the Android runtime driver.
    ///
    /// Lifecycle commands require a concrete driver. With no driver configured,
    /// operations fail closed and leave the application state unchanged.
    pub fn set_runtime_driver(&self, driver: Arc<dyn AndroidRuntimeDriver>) {
        *self.runtime_driver.write() = Some(driver);
    }

    /// Get event receiver
    pub async fn events(&self) -> RuntimeEvent {
        self.event_rx
            .lock()
            .await
            .recv()
            .await
            .unwrap_or(RuntimeEvent::Shutdown)
    }

    /// Process commands for an application
    async fn process_commands(
        rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AppCommand>>>,
        handle: Arc<AppHandle>,
        apps: Arc<RwLock<HashMap<AppId, Arc<AppHandle>>>>,
        runtime_driver: Arc<ParkingRwLock<Option<Arc<dyn AndroidRuntimeDriver>>>>,
        app_id: AppId,
    ) {
        loop {
            let cmd = {
                let mut rx_lock = rx.lock().await;
                match rx_lock.recv().await {
                    Some(cmd) => cmd,
                    None => break,
                }
            };
            if let Err(e) = Self::handle_command(&handle, cmd, &runtime_driver).await {
                tracing::error!("Command failed for {}: {}", app_id, e);
            }
        }
        apps.write().await.remove(&app_id);
    }

    async fn handle_command(
        handle: &Arc<AppHandle>,
        cmd: AppCommand,
        runtime_driver: &Arc<ParkingRwLock<Option<Arc<dyn AndroidRuntimeDriver>>>>,
    ) -> Result<(), MaiError> {
        // Snapshot the driver (Arc is cloneable) without holding the lock across
        // any await point, since parking_lot guards are not Send.
        let driver_opt = runtime_driver.read().clone();
        match cmd {
            AppCommand::Start => {
                let driver = driver_opt.ok_or_else(|| {
                    MaiError::ResourceUnavailable("Android runtime driver is not configured".into())
                })?;
                if !matches!(handle.state().await, AppState::Stopped | AppState::Crashed) {
                    return Err(MaiError::InvalidState(format!(
                        "cannot start app from {:?}",
                        handle.state().await
                    )));
                }
                handle.set_state(AppState::Starting).await?;
                let operation_handle = handle.clone();
                run_detached_lifecycle(
                    operation_handle.clone(),
                    Some(AppState::Crashed),
                    async move {
                        match tokio::time::timeout(
                            LAUNCH_TIMEOUT,
                            driver.launch_app(&operation_handle.app_id),
                        )
                        .await
                        {
                            Ok(Ok(pid)) if pid > 0 => {
                                operation_handle.set_state(AppState::Running).await
                            }
                            Ok(Ok(_)) => {
                                let _ = operation_handle.set_state(AppState::Crashed).await;
                                Err(MaiError::ProcessLaunchFailed(
                                    "runtime driver returned an invalid PID (0)".into(),
                                ))
                            }
                            Ok(Err(error)) => {
                                let _ = operation_handle.set_state(AppState::Crashed).await;
                                Err(error)
                            }
                            Err(_) => {
                                // The launch future did not confirm a PID in
                                // time. Run a bounded cleanup stop so a slow
                                // driver cannot leave an untracked process
                                // behind. Cleanup failures never mask the
                                // timeout classification; the state is
                                // Crashed because no positive PID was ever
                                // confirmed.
                                let cleanup = tokio::time::timeout(
                                    LAUNCH_CLEANUP_TIMEOUT,
                                    driver.stop_app(&operation_handle.app_id),
                                )
                                .await;
                                match cleanup {
                                    Ok(Ok(())) => {}
                                    // Nothing was tracked by the runtime, so
                                    // there is nothing left to clean up.
                                    Ok(Err(MaiError::AppNotFound(_))) => {}
                                    Ok(Err(error)) => tracing::warn!(
                                        app = %operation_handle.app_id,
                                        "launch-timeout cleanup stop failed: {error}"
                                    ),
                                    Err(_) => tracing::warn!(
                                        app = %operation_handle.app_id,
                                        "launch-timeout cleanup stop did not finish within {:?}",
                                        LAUNCH_CLEANUP_TIMEOUT
                                    ),
                                }
                                let _ = operation_handle.set_state(AppState::Crashed).await;
                                Err(MaiError::Timeout(format!(
                                    "launch of {} was not confirmed within {:?}",
                                    operation_handle.app_id, LAUNCH_TIMEOUT
                                )))
                            }
                        }
                    },
                )
                .await?;
            }
            AppCommand::Stop => {
                let driver = driver_opt.ok_or_else(|| {
                    MaiError::ResourceUnavailable("Android runtime driver is not configured".into())
                })?;
                let previous_state = handle.state().await;
                if !matches!(
                    previous_state,
                    AppState::Running | AppState::Paused | AppState::Crashed | AppState::Stopping
                ) {
                    return Err(MaiError::AppNotRunning(handle.app_id.0.clone()));
                }
                if previous_state != AppState::Stopping {
                    handle.set_state(AppState::Stopping).await?;
                }
                // A panicked stop task proves nothing about the process, so
                // restore the last confirmed active state when one is known.
                let panic_fallback = matches!(previous_state, AppState::Running | AppState::Paused)
                    .then_some(previous_state);
                let operation_handle = handle.clone();
                run_detached_lifecycle(operation_handle.clone(), panic_fallback, async move {
                    match driver.stop_app(&operation_handle.app_id).await {
                        Ok(()) => operation_handle.set_state(AppState::Stopped).await,
                        // The runtime has no record of this app at all (for
                        // example, a launch that failed before the runtime
                        // inserted it). With no tracked instance there is
                        // nothing left to stop, so Stop is idempotently
                        // successful instead of stranding the app in
                        // `Stopping`.
                        Err(MaiError::AppNotFound(_)) => {
                            operation_handle.set_state(AppState::Stopped).await
                        }
                        Err(error @ MaiError::ProcessStillRunning(_)) => {
                            let confirmed_state = if previous_state == AppState::Paused {
                                AppState::Paused
                            } else {
                                AppState::Running
                            };
                            let _ = operation_handle.set_state(confirmed_state).await;
                            Err(error)
                        }
                        // An unconfirmed stop stays Stopping so the caller can
                        // retry or reconcile; it is not proof of a crash.
                        Err(error) => Err(error),
                    }
                })
                .await?;
            }
            AppCommand::Pause => {
                let driver = driver_opt.ok_or_else(|| {
                    MaiError::ResourceUnavailable("Android runtime driver is not configured".into())
                })?;
                if handle.state().await != AppState::Running {
                    return Err(MaiError::AppNotRunning(handle.app_id.0.clone()));
                }
                let operation_handle = handle.clone();
                run_detached_lifecycle(operation_handle.clone(), None, async move {
                    driver.pause_app(&operation_handle.app_id).await?;
                    operation_handle.set_state(AppState::Paused).await
                })
                .await?;
            }
            AppCommand::Resume => {
                let driver = driver_opt.ok_or_else(|| {
                    MaiError::ResourceUnavailable("Android runtime driver is not configured".into())
                })?;
                if handle.state().await != AppState::Paused {
                    return Err(MaiError::InvalidState(
                        "only a paused app can resume".into(),
                    ));
                }
                handle.set_state(AppState::Resuming).await?;
                let operation_handle = handle.clone();
                run_detached_lifecycle(
                    operation_handle.clone(),
                    Some(AppState::Paused),
                    async move {
                        // Presence check before asking the runtime to resume.
                        // A paused entry whose process disappeared must not be
                        // resumed into a fake Running state.
                        match tokio::time::timeout(
                            LAUNCH_TIMEOUT,
                            confirm_positive_pid(driver.as_ref(), &operation_handle.app_id),
                        )
                        .await
                        {
                            Ok(Ok(_)) => {}
                            Ok(Err(error)) => {
                                let _ = operation_handle.set_state(AppState::Paused).await;
                                return Err(error);
                            }
                            Err(_) => {
                                let _ = operation_handle.set_state(AppState::Paused).await;
                                return Err(MaiError::Timeout(format!(
                                    "presence check for {} was not confirmed within {:?}",
                                    operation_handle.app_id, LAUNCH_TIMEOUT
                                )));
                            }
                        }

                        match tokio::time::timeout(
                            LAUNCH_TIMEOUT,
                            driver.resume_app(&operation_handle.app_id),
                        )
                        .await
                        {
                            Ok(Ok(())) => {}
                            Ok(Err(error)) => {
                                let _ = operation_handle.set_state(AppState::Paused).await;
                                return Err(error);
                            }
                            Err(_) => {
                                let _ = operation_handle.set_state(AppState::Paused).await;
                                return Err(MaiError::Timeout(format!(
                                    "resume of {} was not confirmed within {:?}",
                                    operation_handle.app_id, LAUNCH_TIMEOUT
                                )));
                            }
                        }

                        // The driver's `Ok(())` is not proof of a live
                        // process. Re-check the PID before reporting Running;
                        // a resume that cannot confirm presence is a crash,
                        // not a running app.
                        match tokio::time::timeout(
                            LAUNCH_TIMEOUT,
                            confirm_positive_pid(driver.as_ref(), &operation_handle.app_id),
                        )
                        .await
                        {
                            Ok(Ok(_)) => operation_handle.set_state(AppState::Running).await,
                            Ok(Err(error)) => {
                                let _ = operation_handle.set_state(AppState::Crashed).await;
                                Err(error)
                            }
                            Err(_) => {
                                let _ = operation_handle.set_state(AppState::Crashed).await;
                                Err(MaiError::Timeout(format!(
                                    "resume of {} succeeded but a live process was not confirmed within {:?}",
                                    operation_handle.app_id, LAUNCH_TIMEOUT
                                )))
                            }
                        }
                    },
                )
                .await?;
            }
            AppCommand::Suspend => {
                return Err(MaiError::UnsupportedOperation(
                    "suspend is not implemented by the configured runtime".into(),
                ));
            }
            AppCommand::Restore => {
                return Err(MaiError::UnsupportedOperation(
                    "restore is not implemented by the configured runtime".into(),
                ));
            }
            AppCommand::SetState(_) => {
                return Err(MaiError::UnsupportedOperation(
                    "direct state mutation is disabled; use a lifecycle operation".into(),
                ));
            }
            _ => {
                // Handle other commands
            }
        }
        Ok(())
    }
}

/// Maximum time allowed for the runtime driver to confirm an app launch or
/// resume.
///
/// A launch that is not confirmed within this window is treated as a failure:
/// the app moves to `Crashed` and the caller receives [`MaiError::Timeout`].
/// The manager never reports `Running` without a confirmed positive PID.
const LAUNCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Maximum time allowed for the best-effort `stop_app` cleanup that follows a
/// launch timeout.
///
/// A cleanup that does not finish in this window is abandoned with a warning;
/// it must never delay or replace the timeout result. The app is `Crashed`
/// either way because no positive PID was confirmed.
const LAUNCH_CLEANUP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Confirm that the runtime reports a live, positive PID for the app.
///
/// `None` means the runtime has no tracked process; `0` is not a valid PID.
/// Both are errors: lifecycle state must not claim `Running` (or a resumable
/// `Paused`) on that basis.
async fn confirm_positive_pid(
    driver: &dyn AndroidRuntimeDriver,
    app_id: &AppId,
) -> Result<u32, MaiError> {
    match driver.app_pid(app_id).await? {
        Some(pid) if pid > 0 => Ok(pid),
        Some(pid) => Err(MaiError::ProcessLaunchFailed(format!(
            "runtime reported an invalid PID ({pid}) for {app_id}"
        ))),
        None => Err(MaiError::AppNotRunning(format!(
            "runtime has no live process for {app_id}"
        ))),
    }
}

/// Run an operation that owns its state finalization independently of the
/// caller future. Cancellation of the waiter drops only the JoinHandle; the
/// spawned operation continues and finalizes app state. The canceled caller
/// receives no result and must inspect app state or events later. This avoids
/// stranding an app in Starting/Stopping/Resuming.
///
/// If the spawned task panics or is aborted, the operation is reported as a
/// failure and `panic_fallback`, when given, is applied so the app does not
/// stay in a transitional state.
///
/// Panic scope: `JoinError` fallback only exists for unwinding builds (the dev
/// and test profiles). The release profile sets `panic = "abort"` (see
/// `android/Cargo.toml`), so a panicking lifecycle task aborts the process;
/// this function does not and cannot recover state in a release build. A
/// driver must therefore not panic on a lifecycle path in production.
async fn run_detached_lifecycle<F>(
    handle: Arc<AppHandle>,
    panic_fallback: Option<AppState>,
    operation: F,
) -> Result<(), MaiError>
where
    F: Future<Output = Result<(), MaiError>> + Send + 'static,
{
    match tokio::spawn(operation).await {
        Ok(result) => result,
        Err(error) => {
            if let Some(fallback) = panic_fallback {
                let _ = handle.set_state(fallback).await;
            }
            Err(MaiError::ResourceUnavailable(format!(
                "lifecycle operation task failed: {error}"
            )))
        }
    }
}

/// Runtime configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeConfig {
    pub max_concurrent_apps: usize,
    pub default_app_config: AppConfig,
    pub ipc_socket_path: String,
    pub log_level: String,
    pub enable_gpu: bool,
    pub enable_audio: bool,
    pub enable_notifications: bool,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            max_concurrent_apps: 16,
            default_app_config: AppConfig::default(),
            ipc_socket_path: crate::ipc::default_socket_path()
                .to_string_lossy()
                .into_owned(),
            log_level: "info".to_string(),
            enable_gpu: true,
            enable_audio: true,
            enable_notifications: true,
        }
    }
}

/// Runtime commands
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum RuntimeCommand {
    RegisterApp(AppConfig),
    UnregisterApp(AppId),
    StartApp(AppId),
    StopApp(AppId),
    PauseApp(AppId),
    ResumeApp(AppId),
    SuspendApp(AppId),
    RestoreApp(AppId),
    ListApps,
    GetAppInfo(AppId),
    Shutdown,
}

/// Runtime events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RuntimeEvent {
    AppRegistered(AppId),
    AppUnregistered(AppId),
    AppStateChanged(AppId, AppState),
    AppError(AppId, String),
    AppStarted(AppId),
    AppStopped(AppId),
    AppCrashed(AppId, String),
    Shutdown,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDriver {
        launch: MaiResult<u32>,
    }

    struct BlockingDriver {
        entered: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
        block_stop: bool,
    }

    struct StopOutcomeDriver {
        still_running: bool,
    }

    struct HangingLaunchDriver;

    /// Launch and cleanup stop both hang forever; records cleanup attempts.
    struct HangingLaunchAndStopDriver {
        stop_calls: std::sync::atomic::AtomicUsize,
    }

    /// Driver that spawns detached work which completes after the launch
    /// future was already abandoned by the timeout.
    struct LateLaunchDriver {
        release: Arc<tokio::sync::Notify>,
        completed: Arc<std::sync::atomic::AtomicBool>,
    }

    /// Driver whose `app_pid` replies follow a script and which records
    /// whether `resume_app` was ever called.
    struct ResumeProbeDriver {
        pids: std::sync::Mutex<Vec<Option<u32>>>,
        resume_called: std::sync::atomic::AtomicBool,
    }

    impl ResumeProbeDriver {
        fn new(pids: Vec<Option<u32>>) -> Self {
            Self {
                pids: std::sync::Mutex::new(pids),
                resume_called: std::sync::atomic::AtomicBool::new(false),
            }
        }

        fn resume_called(&self) -> bool {
            self.resume_called.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    struct PanicLaunchDriver;

    struct PanicResumeDriver;

    /// Production-like driver: `launch_app` fails, and `stop_app` reports
    /// `AppNotFound` because the runtime never tracked the app (the same
    /// behavior as `AndroidRuntime::stop_app` for an app that was never
    /// inserted into its `apps` map).
    struct AppNotFoundStopDriver;

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for TestDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            match &self.launch {
                Ok(pid) => Ok(*pid),
                Err(error) => Err(MaiError::ProcessLaunchFailed(error.to_string())),
            }
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Err(MaiError::UnsupportedOperation("pause".into()))
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Err(MaiError::UnsupportedOperation("resume".into()))
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(Some(1234))
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for BlockingDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            self.entered.notify_one();
            self.release.notified().await;
            Ok(4321)
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            if self.block_stop {
                self.entered.notify_one();
                self.release.notified().await;
            }
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(Some(4321))
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for StopOutcomeDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            Ok(987)
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            if self.still_running {
                Err(MaiError::ProcessStillRunning("app".into()))
            } else {
                Err(MaiError::ProcessStopFailed("outcome unknown".into()))
            }
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(Some(987))
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for HangingLaunchDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            std::future::pending().await
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(None)
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for HangingLaunchAndStopDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            std::future::pending().await
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            self.stop_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::future::pending().await
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(None)
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for LateLaunchDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            let release = self.release.clone();
            let completed = self.completed.clone();
            // Detached side effect: it outlives the launch future that the
            // timeout abandons, simulating a driver whose external work keeps
            // running after the manager stopped waiting.
            tokio::spawn(async move {
                release.notified().await;
                completed.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            std::future::pending().await
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(None)
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for ResumeProbeDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            Ok(4242)
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            self.resume_called
                .store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            let mut pids = self
                .pids
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if pids.len() > 1 {
                Ok(pids.remove(0))
            } else {
                Ok(*pids.first().unwrap_or(&None))
            }
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for PanicLaunchDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            panic!("injected launch panic")
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(None)
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for PanicResumeDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            Ok(1111)
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            panic!("injected resume panic")
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(Some(1111))
        }
    }

    #[async_trait::async_trait]
    impl AndroidRuntimeDriver for AppNotFoundStopDriver {
        async fn launch_app(&self, _app_id: &AppId) -> MaiResult<u32> {
            Err(MaiError::ProcessLaunchFailed(
                "injected launch failure".into(),
            ))
        }
        async fn stop_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Err(MaiError::AppNotFound("pkg/.Main".into()))
        }
        async fn pause_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn resume_app(&self, _app_id: &AppId) -> MaiResult<()> {
            Ok(())
        }
        async fn app_pid(&self, _app_id: &AppId) -> MaiResult<Option<u32>> {
            Ok(None)
        }
    }

    #[test]
    fn test_app_id_creation() {
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        assert_eq!(id.package_name(), "com.example.app");
        assert_eq!(id.activity_name(), "MainActivity");
        assert_eq!(id.to_string(), "com.example.app/MainActivity");
    }

    #[tokio::test]
    async fn concurrent_register_app_rejects_duplicate_without_overwriting() {
        let runtime = MaiRuntime::new(RuntimeConfig::default());
        let config = AppConfig::default();

        let (first, second) = tokio::join!(
            runtime.register_app(config.clone()),
            runtime.register_app(config),
        );

        assert_ne!(first.is_ok(), second.is_ok());
        let winner = first
            .as_ref()
            .ok()
            .or_else(|| second.as_ref().ok())
            .unwrap();
        let stored = runtime.get_app(&winner.app_id).await.unwrap();
        assert!(Arc::ptr_eq(winner, &stored));
        assert_eq!(runtime.apps.read().await.len(), 1);
    }

    #[test]
    fn test_app_state_transitions() {
        assert!(AppState::Stopped.can_transition_to(AppState::Starting));
        assert!(AppState::Starting.can_transition_to(AppState::Running));
        assert!(AppState::Running.can_transition_to(AppState::Paused));
        assert!(AppState::Paused.can_transition_to(AppState::Resuming));
        assert!(!AppState::Running.can_transition_to(AppState::Starting));
    }

    #[test]
    fn test_app_id_parsing() {
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        assert_eq!(id.package_name(), "com.example.app");
        assert_eq!(id.activity_name(), "MainActivity");
    }

    #[test]
    fn test_app_state_default() {
        assert_eq!(AppState::default(), AppState::Stopped);
    }

    #[tokio::test]
    async fn start_without_driver_fails_without_state_change() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver = Arc::new(ParkingRwLock::new(None));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::ResourceUnavailable(_))));
        assert_eq!(handle.state().await, AppState::Stopped);
    }

    #[tokio::test]
    async fn launch_failure_moves_to_recoverable_crashed_state() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver {
            launch: Err(MaiError::ProcessLaunchFailed("injected failure".into())),
        });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::ProcessLaunchFailed(_))));
        assert_eq!(handle.state().await, AppState::Crashed);
    }

    #[tokio::test]
    async fn launch_rejects_zero_pid_without_reporting_running() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver { launch: Ok(0) });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::ProcessLaunchFailed(_))));
        assert_eq!(handle.state().await, AppState::Crashed);
    }

    #[tokio::test]
    async fn launch_requires_driver_confirmation_before_running() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver { launch: Ok(1234) });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        MaiRuntime::handle_command(&handle, AppCommand::Start, &driver)
            .await
            .unwrap();
        assert_eq!(handle.state().await, AppState::Running);
    }

    #[tokio::test]
    async fn unsupported_pause_preserves_running_state() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Running).await.unwrap();
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver { launch: Ok(1234) });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Pause, &driver).await;
        assert!(matches!(result, Err(MaiError::UnsupportedOperation(_))));
        assert_eq!(handle.state().await, AppState::Running);
    }

    #[tokio::test]
    async fn resume_error_restores_paused_state() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Running).await.unwrap();
        handle.set_state(AppState::Paused).await.unwrap();
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver { launch: Ok(123) });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Resume, &driver).await;
        assert!(matches!(result, Err(MaiError::UnsupportedOperation(_))));
        assert_eq!(handle.state().await, AppState::Paused);
    }

    #[tokio::test]
    async fn direct_state_command_cannot_forge_running() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver = Arc::new(ParkingRwLock::new(None));
        let result =
            MaiRuntime::handle_command(&handle, AppCommand::SetState(AppState::Running), &driver)
                .await;
        assert!(matches!(result, Err(MaiError::UnsupportedOperation(_))));
        assert_eq!(handle.state().await, AppState::Stopped);
    }

    #[tokio::test]
    async fn crashed_app_can_be_stopped_for_recovery() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Crashed).await.unwrap();
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver { launch: Ok(123) });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        MaiRuntime::handle_command(&handle, AppCommand::Stop, &driver)
            .await
            .unwrap();
        assert_eq!(handle.state().await, AppState::Stopped);
    }

    #[tokio::test]
    async fn canceling_start_waiter_does_not_strand_starting_state() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(BlockingDriver {
            entered: entered.clone(),
            release: release.clone(),
            block_stop: false,
        });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let task_handle = handle.clone();
        let task_driver = driver.clone();
        let task = tokio::spawn(async move {
            MaiRuntime::handle_command(&task_handle, AppCommand::Start, &task_driver).await
        });
        entered.notified().await;
        task.abort();
        let _ = task.await;
        release.notify_one();
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while handle.state().await != AppState::Running {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("detached launch must finalize state");
    }

    #[tokio::test]
    async fn canceling_stop_waiter_does_not_strand_stopping_state() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Running).await.unwrap();
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(BlockingDriver {
            entered: entered.clone(),
            release: release.clone(),
            block_stop: true,
        });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let task_handle = handle.clone();
        let task_driver = driver.clone();
        let task = tokio::spawn(async move {
            MaiRuntime::handle_command(&task_handle, AppCommand::Stop, &task_driver).await
        });
        entered.notified().await;
        task.abort();
        let _ = task.await;
        release.notify_one();
        tokio::time::timeout(std::time::Duration::from_secs(1), async {
            while handle.state().await != AppState::Stopped {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("detached stop must finalize state");
    }

    #[tokio::test]
    async fn stop_state_reflects_confirmed_alive_vs_unknown_outcome() {
        let make_running_handle = || async {
            let handle = Arc::new(AppHandle::new(
                AppId("pkg/.Main".into()),
                AppConfig::default(),
            ));
            handle.set_state(AppState::Starting).await.unwrap();
            handle.set_state(AppState::Running).await.unwrap();
            handle
        };

        let alive_handle = make_running_handle().await;
        let alive_driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(StopOutcomeDriver {
            still_running: true,
        });
        let alive_driver = Arc::new(ParkingRwLock::new(Some(alive_driver)));
        let result =
            MaiRuntime::handle_command(&alive_handle, AppCommand::Stop, &alive_driver).await;
        assert!(matches!(result, Err(MaiError::ProcessStillRunning(_))));
        assert_eq!(alive_handle.state().await, AppState::Running);

        let paused_handle = make_running_handle().await;
        paused_handle.set_state(AppState::Paused).await.unwrap();
        let paused_driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(StopOutcomeDriver {
            still_running: true,
        });
        let paused_driver = Arc::new(ParkingRwLock::new(Some(paused_driver)));
        let result =
            MaiRuntime::handle_command(&paused_handle, AppCommand::Stop, &paused_driver).await;
        assert!(matches!(result, Err(MaiError::ProcessStillRunning(_))));
        assert_eq!(paused_handle.state().await, AppState::Paused);

        let unknown_handle = make_running_handle().await;
        let unknown_driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(StopOutcomeDriver {
            still_running: false,
        });
        let unknown_driver = Arc::new(ParkingRwLock::new(Some(unknown_driver)));
        let result =
            MaiRuntime::handle_command(&unknown_handle, AppCommand::Stop, &unknown_driver).await;
        assert!(matches!(result, Err(MaiError::ProcessStopFailed(_))));
        assert_eq!(unknown_handle.state().await, AppState::Stopping);
    }

    #[test]
    fn test_app_config_default() {
        let config = AppConfig::default();
        assert!(!config.auto_start);
        assert!(config.auto_restart);
        assert_eq!(config.restart_policy, RestartPolicy::OnFailure);
    }

    #[tokio::test(start_paused = true)]
    async fn launch_timeout_moves_to_crashed_instead_of_starting() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(HangingLaunchDriver);
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::Timeout(_))));
        assert_eq!(handle.state().await, AppState::Crashed);
    }

    #[tokio::test(start_paused = true)]
    async fn launch_timeout_cleanup_stop_is_bounded_and_precedes_crash() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let probe = Arc::new(HangingLaunchAndStopDriver {
            stop_calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let driver: Arc<dyn AndroidRuntimeDriver> = probe.clone();
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;

        assert!(matches!(result, Err(MaiError::Timeout(_))));
        assert_eq!(handle.state().await, AppState::Crashed);
        assert_eq!(
            probe.stop_calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "launch timeout must attempt exactly one cleanup stop"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn late_launch_side_effect_cannot_flip_crashed_to_running() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let release = Arc::new(tokio::sync::Notify::new());
        let completed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(LateLaunchDriver {
            release: release.clone(),
            completed: completed.clone(),
        });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::Timeout(_))));
        assert_eq!(handle.state().await, AppState::Crashed);

        // Let the driver's detached work finish after the manager already
        // classified the launch as timed out. It has no path to state.
        release.notify_one();
        for _ in 0..100 {
            if completed.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(
            completed.load(std::sync::atomic::Ordering::SeqCst),
            "late driver work never ran"
        );
        assert_eq!(
            handle.state().await,
            AppState::Crashed,
            "a late launch result must not resurrect a timed-out launch"
        );
    }

    async fn paused_handle() -> Arc<AppHandle> {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Running).await.unwrap();
        handle.set_state(AppState::Paused).await.unwrap();
        handle
    }

    #[tokio::test]
    async fn resume_without_live_pid_stays_paused_and_never_calls_driver() {
        let handle = paused_handle().await;
        let probe = Arc::new(ResumeProbeDriver::new(vec![None]));
        let driver: Arc<dyn AndroidRuntimeDriver> = probe.clone();
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Resume, &driver).await;

        assert!(matches!(result, Err(MaiError::AppNotRunning(_))));
        assert_eq!(handle.state().await, AppState::Paused);
        assert!(
            !probe.resume_called(),
            "resume_app must not run when the process is already gone"
        );
    }

    #[tokio::test]
    async fn resume_with_zero_pid_stays_paused_and_never_calls_driver() {
        let handle = paused_handle().await;
        let probe = Arc::new(ResumeProbeDriver::new(vec![Some(0)]));
        let driver: Arc<dyn AndroidRuntimeDriver> = probe.clone();
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Resume, &driver).await;

        assert!(matches!(result, Err(MaiError::ProcessLaunchFailed(_))));
        assert_eq!(handle.state().await, AppState::Paused);
        assert!(!probe.resume_called());
    }

    #[tokio::test]
    async fn resume_that_loses_its_process_moves_to_crashed_not_running() {
        let handle = paused_handle().await;
        // First reply confirms presence before resume; the second reply is
        // the post-resume check and reports the process gone.
        let probe = Arc::new(ResumeProbeDriver::new(vec![Some(4242), None]));
        let driver: Arc<dyn AndroidRuntimeDriver> = probe.clone();
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Resume, &driver).await;

        assert!(matches!(result, Err(MaiError::AppNotRunning(_))));
        assert_eq!(handle.state().await, AppState::Crashed);
        assert!(probe.resume_called());
    }

    #[tokio::test]
    async fn resume_with_confirmed_pid_reports_running() {
        let handle = paused_handle().await;
        let probe = Arc::new(ResumeProbeDriver::new(vec![Some(4242)]));
        let driver: Arc<dyn AndroidRuntimeDriver> = probe.clone();
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        MaiRuntime::handle_command(&handle, AppCommand::Resume, &driver)
            .await
            .expect("confirmed resume");

        assert_eq!(handle.state().await, AppState::Running);
        assert!(probe.resume_called());
    }

    #[tokio::test]
    async fn panicked_launch_task_moves_to_crashed() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(PanicLaunchDriver);
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::ResourceUnavailable(_))));
        assert_eq!(handle.state().await, AppState::Crashed);
    }

    #[tokio::test]
    async fn panicked_resume_task_restores_paused() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Running).await.unwrap();
        handle.set_state(AppState::Paused).await.unwrap();
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(PanicResumeDriver);
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));
        let result = MaiRuntime::handle_command(&handle, AppCommand::Resume, &driver).await;
        assert!(matches!(result, Err(MaiError::ResourceUnavailable(_))));
        assert_eq!(handle.state().await, AppState::Paused);
    }

    #[tokio::test]
    async fn stop_after_failed_launch_reaches_stopped() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver {
            launch: Err(MaiError::ProcessLaunchFailed("injected failure".into())),
        });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::ProcessLaunchFailed(_))));
        assert_eq!(handle.state().await, AppState::Crashed);

        let result = MaiRuntime::handle_command(&handle, AppCommand::Stop, &driver).await;
        assert!(result.is_ok());
        assert_eq!(handle.state().await, AppState::Stopped);
    }

    #[tokio::test]
    async fn stop_after_failed_launch_reaches_stopped_when_driver_reports_app_not_found() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(AppNotFoundStopDriver);
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::ProcessLaunchFailed(_))));
        assert_eq!(handle.state().await, AppState::Crashed);

        // Same behavior as the real AndroidRuntime: it never learned about
        // this app, so stop_app returns AppNotFound. Stop must still settle
        // the state machine at Stopped.
        let result = MaiRuntime::handle_command(&handle, AppCommand::Stop, &driver).await;
        assert!(result.is_ok());
        assert_eq!(handle.state().await, AppState::Stopped);
    }

    #[tokio::test]
    async fn start_from_running_is_rejected_without_state_change() {
        let handle = Arc::new(AppHandle::new(
            AppId("pkg/.Main".into()),
            AppConfig::default(),
        ));
        handle.set_state(AppState::Starting).await.unwrap();
        handle.set_state(AppState::Running).await.unwrap();
        let driver: Arc<dyn AndroidRuntimeDriver> = Arc::new(TestDriver { launch: Ok(1) });
        let driver = Arc::new(ParkingRwLock::new(Some(driver)));

        let result = MaiRuntime::handle_command(&handle, AppCommand::Start, &driver).await;
        assert!(matches!(result, Err(MaiError::InvalidState(_))));
        assert_eq!(handle.state().await, AppState::Running);
    }

    #[tokio::test]
    async fn app_handle_set_state_keeps_runtime_info_state_in_sync() {
        let app_id = AppId("com.example.sync/.Main".into());
        let handle = AppHandle::new(app_id.clone(), AppConfig::default());
        assert_eq!(handle.runtime_info().await.app_id, app_id);
        assert_eq!(handle.runtime_info().await.state, AppState::Stopped);

        handle.set_state(AppState::Starting).await.unwrap();
        assert_eq!(handle.state().await, AppState::Starting);
        assert_eq!(handle.runtime_info().await.state, AppState::Starting);

        handle.set_state(AppState::Running).await.unwrap();
        assert_eq!(handle.state().await, AppState::Running);
        assert_eq!(handle.runtime_info().await.state, AppState::Running);
    }

    #[test]
    fn app_metadata_deserializes_legacy_json_without_32bit_abi_fields() {
        let legacy_json = serde_json::json!({
            "package_name": "com.example.legacy",
            "activity_name": "com.example.legacy.MainActivity",
            "label": "Legacy App",
            "version_name": "1.2.3",
            "version_code": 42,
            "icon_path": null,
            "categories": ["Utility"],
            "permissions": ["android.permission.INTERNET"],
            "min_sdk_version": 24,
            "target_sdk_version": 34,
            "supports_native_x86_64": false,
            "supports_native_arm64": true,
            "requires_arm_translation": true,
            "icon_data": null
        });

        let parsed: AppMetadata =
            serde_json::from_value(legacy_json).expect("legacy JSON must deserialize cleanly");
        assert_eq!(parsed.package_name, "com.example.legacy");
        assert!(!parsed.supports_native_x86_64);
        assert!(!parsed.supports_native_x86);
        assert!(parsed.supports_native_arm64);
        assert!(!parsed.supports_native_arm32);
        assert!(parsed.requires_arm_translation);
        assert_eq!(parsed.signer_sha256, None);
    }

    #[test]
    fn app_metadata_roundtrips_32bit_and_64bit_abi_fields() {
        let metadata = AppMetadata {
            package_name: "com.example.arm32".to_string(),
            activity_name: "com.example.arm32.MainActivity".to_string(),
            label: "ARM32 App".to_string(),
            version_name: "2.0".to_string(),
            version_code: 20,
            supports_native_x86_64: false,
            supports_native_x86: true,
            supports_native_arm64: false,
            supports_native_arm32: true,
            requires_arm_translation: false,
            ..Default::default()
        };

        let encoded = serde_json::to_string(&metadata).expect("serialize metadata");
        let decoded: AppMetadata = serde_json::from_str(&encoded).expect("deserialize metadata");
        assert!(!decoded.supports_native_x86_64);
        assert!(decoded.supports_native_x86);
        assert!(!decoded.supports_native_arm64);
        assert!(decoded.supports_native_arm32);
        assert!(!decoded.requires_arm_translation);
    }
}
