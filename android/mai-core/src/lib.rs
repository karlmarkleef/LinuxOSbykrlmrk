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
pub mod app_state;
pub mod ipc;
pub mod metadata;
pub mod runtime_driver;

pub use self::runtime_driver::AndroidRuntimeDriver;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use anyhow::Result;
use parking_lot::RwLock as ParkingRwLock;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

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

    #[error("Process launch failed: {0}")]
    ProcessLaunchFailed(String),

    #[error("Process stop failed: {0}")]
    ProcessStopFailed(String),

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
pub enum AppState {
    /// Application is stopped/not running
    Stopped,
    /// Application is starting up
    Starting,
    /// Application is running and visible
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

    /// Check if the application can transition to the given state
    pub fn can_transition_to(&self, new_state: AppState) -> bool {
        use AppState::*;
        match (self, new_state) {
            (Stopped, Starting) => true,
            (Starting, Running) | (Starting, Crashed) => true,
            (Running, Paused) | (Running, Stopping) | (Running, Suspending) => true,
            (Paused, Resuming) | (Paused, Stopping) => true,
            (Resuming, Running) | (Resuming, Crashed) => true,
            (Suspending, Stopped) | (Suspending, Crashed) => true,
            (Restoring, Running) | (Restoring, Crashed) => true,
            (Stopping, Stopped) | (Stopping, Crashed) => true,
            (Crashed, Stopped) | (Crashed, Starting) => true,
            _ => false,
        }
    }

    /// Get valid next states
    pub fn valid_next_states(&self) -> Vec<AppState> {
        use AppState::*;
        match self {
            Stopped => vec![Starting],
            Starting => vec![Running, Crashed],
            Running => vec![Paused, Stopping, Suspending],
            Paused => vec![Resuming, Stopping],
            Resuming => vec![Running, Crashed],
            Suspending => vec![Stopped, Crashed],
            Restoring => vec![Running, Crashed],
            Stopping => vec![Stopped, Crashed],
            Crashed => vec![Stopped, Starting],
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        AppState::Stopped
    }
}

/// Android application metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppMetadata {
    pub package_name: String,
    pub activity_name: String,
    pub label: String,
    pub version_name: String,
    pub version_code: i32,
    pub icon_path: Option<String>,
    pub categories: Vec<String>,
    pub permissions: Vec<String>,
    pub min_sdk_version: i32,
    pub target_sdk_version: i32,
    pub supports_native_x86_64: bool,
    pub supports_native_arm64: bool,
    pub requires_arm_translation: bool,
    pub icon_data: Option<Vec<u8>>,
}

impl Default for AppMetadata {
    fn default() -> Self {
        Self {
            package_name: String::new(),
            activity_name: String::new(),
            label: String::new(),
            version_name: String::new(),
            version_code: 0,
            icon_path: None,
            categories: Vec::new(),
            permissions: Vec::new(),
            min_sdk_version: 0,
            target_sdk_version: 0,
            supports_native_x86_64: false,
            supports_native_arm64: false,
            requires_arm_translation: false,
            icon_data: None,
        }
    }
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RestartPolicy {
    Never,
    Always,
    OnFailure,
    UnlessStopped,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        RestartPolicy::OnFailure
    }
}

/// Application runtime handle
pub struct AppHandle {
    pub app_id: AppId,
    pub config: Arc<AppConfig>,
    pub state: Arc<RwLock<AppState>>,
    pub runtime_info: Arc<RwLock<AppRuntimeInfo>>,
    pub window_id: Arc<RwLock<Option<WindowId>>>,
    pub tx: mpsc::UnboundedSender<AppCommand>,
    pub rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<AppCommand>>>,
}

impl AppHandle {
    pub fn new(app_id: AppId, config: AppConfig) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            app_id,
            config: Arc::new(config),
            state: Arc::new(RwLock::new(AppState::Stopped)),
            runtime_info: Arc::new(RwLock::new(AppRuntimeInfo::default())),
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
    pub async fn set_state(&self, new_state: AppState) -> Result<(), MaiError> {
        let current = *self.state.read().await;
        if !current.can_transition_to(new_state) {
            return Err(MaiError::InvalidStateTransition(
                format!("{:?}", current),
                format!("{:?}", new_state),
            ));
        }
        *self.state.write().await = new_state;
        self.runtime_info.write().await.last_activity = std::time::SystemTime::now();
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
    command_rx: Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<RuntimeCommand>>>,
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

        // Check if app already exists
        if self.apps.read().await.contains_key(&config.app_id) {
            return Err(MaiError::AppAlreadyRunning(config.app_id.0));
        }

        let handle = Arc::new(AppHandle::new(config.app_id.clone(), config.clone()));

        // Start command processing task
        let handle_clone = handle.clone();
        let runtime_apps = self.apps.clone();
        let runtime_driver = self.runtime_driver.clone();
        let app_id = config.app_id.clone();

        tokio::spawn(async move {
            let rx = handle_clone.rx.clone();
            Self::process_commands(rx, handle_clone, runtime_apps, runtime_driver, app_id).await;
        });

        self.apps
            .write()
            .await
            .insert(config.app_id.clone(), handle.clone());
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
    /// When a driver is set, `StartApp`/`StopApp`/`PauseApp`/`ResumeApp`
    /// commands drive real Android processes through the driver. When no driver
    /// is set, those commands transition the state machine but log a warning
    /// (graceful degradation — no fake application launch).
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
                handle.set_state(AppState::Starting).await?;
                if let Some(driver) = driver_opt {
                    driver.launch_app(&handle.app_id).await?;
                } else {
                    tracing::warn!(
                        "StartApp for {} with no runtime driver; state transition only",
                        handle.app_id
                    );
                }
                handle.set_state(AppState::Running).await?;
            }
            AppCommand::Stop => {
                handle.set_state(AppState::Stopping).await?;
                if let Some(driver) = &driver_opt {
                    driver.stop_app(&handle.app_id).await?;
                } else {
                    tracing::warn!(
                        "StopApp for {} with no runtime driver; state transition only",
                        handle.app_id
                    );
                }
                handle.set_state(AppState::Stopped).await?;
            }
            AppCommand::Pause => {
                handle.set_state(AppState::Paused).await?;
                if let Some(driver) = &driver_opt {
                    driver.pause_app(&handle.app_id).await?;
                } else {
                    tracing::warn!(
                        "PauseApp for {} with no runtime driver; state transition only",
                        handle.app_id
                    );
                }
            }
            AppCommand::Resume => {
                handle.set_state(AppState::Resuming).await?;
                if let Some(driver) = &driver_opt {
                    driver.resume_app(&handle.app_id).await?;
                } else {
                    tracing::warn!(
                        "ResumeApp for {} with no runtime driver; state transition only",
                        handle.app_id
                    );
                }
                handle.set_state(AppState::Running).await?;
            }
            AppCommand::Suspend => handle.set_state(AppState::Suspending).await?,
            AppCommand::Restore => handle.set_state(AppState::Restoring).await?,
            AppCommand::SetState(state) => handle.set_state(state).await?,
            _ => {
                // Handle other commands
            }
        }
        Ok(())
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
            ipc_socket_path: "/run/mai/ipc.sock".to_string(),
            log_level: "info".to_string(),
            enable_gpu: true,
            enable_audio: true,
            enable_notifications: true,
        }
    }
}

/// Runtime commands
#[derive(Debug, Clone, Serialize, Deserialize)]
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

    #[test]
    fn test_app_id_creation() {
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        assert_eq!(id.package_name(), "com.example.app");
        assert_eq!(id.activity_name(), "MainActivity");
        assert_eq!(id.to_string(), "com.example.app/MainActivity");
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

    #[test]
    fn test_app_config_default() {
        let config = AppConfig::default();
        assert_eq!(config.auto_start, false);
        assert_eq!(config.auto_restart, true);
        assert_eq!(config.restart_policy, RestartPolicy::OnFailure);
    }
}
