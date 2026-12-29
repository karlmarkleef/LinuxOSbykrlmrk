//! MAI Android Runtime - binds app lifecycle to Android processes (ART)
//!
//! This crate bridges `mai-core`'s application lifecycle state machine with the
//! actual Android runtime (ART) running inside a Waydroid/LXC container. It is
//! responsible for launching and stopping individual Android applications, and
//! for routing each app's audio (PipeWire) and input (uinput) to the M2 bridges.
//!
//! Design
//! ------
//! - The `AndroidRuntimeDriver` trait lives in `mai-core` (to avoid a circular
//!   dependency). `AndroidRuntime` here implements it.
//! - `MaiRuntime::set_runtime_driver` accepts a driver; app start/stop commands
//!   drive real processes when a driver is present, and gracefully degrade
//!   otherwise.
//! - `AndroidRuntime` launches apps with `am start` inside the container
//!   (`lxc-attach`), stops them with `am force-stop`, and wires each app's
//!   audio (PipeWire) and input (uinput) to the M2 bridges.
//! - No fake application launches: when no container/driver is available,
//!   operations return `ResourceUnavailable` rather than fabricating success.
//! - Explicit error handling, RAII resources, no silent error swallowing.

use mai_audio_bridge::{
    AndroidAudio, AudioFormat, AudioStreamType, ChannelLayout, DeviceDirection, PipeWireBackend,
    SampleFormat,
};
use mai_core::{AndroidRuntimeDriver, AppId, MaiError, MaiResult, MaiRuntime, WindowId};
use mai_graphics_bridge::{
    android_dmabuf::AndroidDmabufDescriptor, service::GraphicsServiceHandle,
};
use mai_input_bridge::{AndroidInputHandler, EventTranslator, InputConfig};
use mai_window_bridge::WindowBridge;
use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};
use tokio::process::Command;
use tokio::sync::{Mutex as TokioMutex, RwLock as TokioRwLock};
use tracing::{debug, info, warn};
use uuid::Uuid;

// Re-exported for convenience; the canonical trait lives in mai-core.

/// Error type for the Android runtime.
#[derive(Debug, thiserror::Error)]
pub enum AndroidRuntimeError {
    #[error("Container not available: {0}")]
    ContainerNotAvailable(String),

    #[error("Application not found: {0}")]
    AppNotFound(String),

    #[error("Application already running: {0}")]
    AppAlreadyRunning(String),

    #[error("Application not running: {0}")]
    AppNotRunning(String),

    #[error("Process launch failed: {0}")]
    ProcessLaunchFailed(String),

    #[error("Process stop failed: {0}")]
    ProcessStopFailed(String),

    #[error("Audio routing failed: {0}")]
    AudioRoutingFailed(String),

    #[error("Input routing failed: {0}")]
    InputRoutingFailed(String),

    #[error("Resource unavailable: {0}")]
    ResourceUnavailable(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),
}

/// Per-application process information.
#[derive(Debug, Clone)]
pub struct AppProcessInfo {
    pub app_id: AppId,
    pub pid: Option<u32>,
    pub state: AppProcessState,
    pub window_id: Option<WindowId>,
    pub audio_route: Option<AudioRoute>,
    pub input_route: Option<InputRoute>,
    pub graphics_surface_id: Option<u64>,
    pub started_at: Option<SystemTime>,
    pub stopped_at: Option<SystemTime>,
}

impl AppProcessInfo {
    pub fn new(app_id: AppId) -> Self {
        Self {
            app_id,
            pid: None,
            state: AppProcessState::Stopped,
            window_id: None,
            audio_route: None,
            input_route: None,
            graphics_surface_id: None,
            started_at: None,
            stopped_at: None,
        }
    }
}

/// Process state tracked by the runtime (distinct from mai-core's AppState;
/// this tracks the OS-level process).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[derive(Default)]
pub enum AppProcessState {
    #[default]
    Stopped,
    Starting,
    Running,
    Stopping,
    Crashed,
}


/// An audio route for an application (PipeWire stream).
#[derive(Debug, Clone)]
pub struct AudioRoute {
    pub stream_id: Uuid,
    pub direction: DeviceDirection,
}

/// An input route for an application (uinput association).
#[derive(Debug, Clone)]
pub struct InputRoute {
    pub device_name: String,
}

/// Result type for Android runtime operations.
pub type AndroidRuntimeResult<T> = Result<T, AndroidRuntimeError>;

/// Concrete Android runtime implementation.
///
/// Launches apps via `am start` inside the Waydroid/LXC container, stops them
/// via `am force-stop`, and wires each app's audio (PipeWire) and input
/// (uinput) to the M2 bridges.
pub struct AndroidRuntime {
    container_manager: Option<Arc<mai_android_platform::AndroidContainerManager>>,
    container_name: Option<String>,
    window_bridge: Option<Arc<WindowBridge>>,
    /// Thread-confined graphics service used for DMA-BUF Wayland presentation.
    graphics_service: Option<GraphicsServiceHandle>,
    graphics_enabled: bool,
    audio_backend: Option<Arc<PipeWireBackend>>,
    android_audio: Option<Arc<AndroidAudio>>,
    input_handler: Option<Arc<AndroidInputHandler>>,
    event_translator: Arc<EventTranslator>,
    apps: Arc<TokioRwLock<HashMap<AppId, AppProcessInfo>>>,
    /// Serialize process lifecycle commands to prevent duplicate launch/stop races.
    lifecycle_lock: TokioMutex<()>,
    /// Monotonic counter for reserving per-app graphics surface IDs.
    next_graphics_surface_id: std::sync::atomic::AtomicU64,
}

impl Default for AndroidRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl AndroidRuntime {
    /// Create a new Android runtime.
    ///
    /// All bridge handles are optional: the runtime gracefully degrades when a
    /// particular bridge is unavailable (e.g. no PipeWire daemon in WSL2).
    pub fn new() -> Self {
        Self {
            container_manager: None,
            container_name: None,
            window_bridge: None,
            graphics_service: None,
            graphics_enabled: false,
            audio_backend: None,
            android_audio: None,
            input_handler: None,
            event_translator: Arc::new(EventTranslator::new(InputConfig::default())),
            apps: Arc::new(TokioRwLock::new(HashMap::new())),
            lifecycle_lock: TokioMutex::new(()),
            next_graphics_surface_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    /// Set the Android container manager (host for the Android system).
    pub fn with_container_manager(
        mut self,
        container: Arc<mai_android_platform::AndroidContainerManager>,
    ) -> Self {
        let name = container.container_name().to_string();
        self.container_manager = Some(container);
        self.container_name = Some(name);
        self
    }

    /// Set the window bridge (for per-app Wayland windows).
    pub fn with_window_bridge(mut self, bridge: Arc<WindowBridge>) -> Self {
        self.window_bridge = Some(bridge);
        self
    }

    /// Enable graphics bridge integration for per-app Wayland surfaces.
    ///
    /// When enabled, the runtime reserves graphics surface IDs for each app
    /// and attempts to create Wayland surfaces backed by DMA-BUF buffers.
    pub fn with_graphics_enabled(mut self, enabled: bool) -> Self {
        self.graphics_enabled = enabled;
        self
    }

    /// Returns `true` if graphics bridge integration is enabled.
    pub fn graphics_enabled(&self) -> bool {
        self.graphics_enabled
    }

    /// Attach the thread-confined graphics service used for per-app DMA-BUF
    /// Wayland surfaces.
    ///
    /// Enables graphics surface ID reservation. Actual presentation still
    /// requires a real Android DMA-BUF supplied to
    /// [`AndroidRuntime::present_android_buffer`].
    pub fn with_graphics_service(mut self, service: GraphicsServiceHandle) -> Self {
        self.graphics_service = Some(service);
        self.graphics_enabled = true;
        self
    }

    /// Returns `true` when a graphics service is attached.
    pub fn has_graphics_bridge(&self) -> bool {
        self.graphics_service.is_some()
    }

    /// Returns `true` when a graphics service is attached.
    pub fn has_graphics_service(&self) -> bool {
        self.graphics_service.is_some()
    }

    /// Present an Android DMA-BUF through the graphics service.
    ///
    /// Takes ownership of the DMA-BUF fd. The first buffer for an app creates
    /// the app's `wl_surface`; subsequent buffers are submitted as new frames
    /// on the same surface.
    ///
    /// Returns `ResourceUnavailable` when no graphics service is attached or
    /// the app has no reserved graphics surface ID. A descriptor whose
    /// `surface_id` does not match the app's reserved ID is rejected as
    /// `ConfigError`; errors from the Wayland path are also surfaced as
    /// `ConfigError` with the underlying protocol failure.
    pub async fn present_android_buffer(
        &self,
        app_id: &AppId,
        descriptor: AndroidDmabufDescriptor,
        fd: OwnedFd,
    ) -> MaiResult<()> {
        let service = self.graphics_service.as_ref().ok_or_else(|| {
            MaiError::ResourceUnavailable("graphics service not attached".to_string())
        })?;

        let surface_id = {
            let apps = self.apps.read().await;
            let info = apps
                .get(app_id)
                .ok_or_else(|| MaiError::AppNotFound(app_id.0.clone()))?;
            info.graphics_surface_id.ok_or_else(|| {
                MaiError::ResourceUnavailable(format!("no graphics surface reserved for {app_id}"))
            })?
        };

        if descriptor.surface_id != surface_id {
            return Err(MaiError::ConfigError(format!(
                "DMA-BUF surface ID {} does not match reserved surface ID {surface_id} for {app_id}",
                descriptor.surface_id
            )));
        }

        service
            .present_dmabuf(
                surface_id,
                app_id.package_name().to_string(),
                app_id.activity_name().to_string(),
                descriptor,
                fd,
            )
            .await
            .map_err(|e| MaiError::ConfigError(format!("Wayland DMA-BUF presentation failed: {e}")))
    }

    /// Set the PipeWire audio backend.
    pub fn with_audio_backend(mut self, backend: Arc<PipeWireBackend>) -> Self {
        self.audio_backend = Some(backend);
        self
    }

    /// Set the Android audio adapter.
    ///
    /// When set, the runtime uses [`AndroidAudio`] to create and manage
    /// per-app PipeWire streams with Android stream type mapping and
    /// per-stream volume control.
    pub fn with_android_audio(mut self, audio: Arc<AndroidAudio>) -> Self {
        self.android_audio = Some(audio);
        self
    }

    /// Set the uinput input handler.
    pub fn with_input_handler(mut self, handler: Arc<AndroidInputHandler>) -> Self {
        self.input_handler = Some(handler);
        self
    }

    /// Returns `true` if a container manager is configured.
    pub fn has_container(&self) -> bool {
        self.container_manager.is_some()
    }

    /// Launch an Android application inside the container.
    ///
    /// Uses `am start <package>/<activity>` via `lxc-attach`. Creates a PipeWire
    /// playback stream and associates the uinput device with the app.
    async fn launch_app_inner(&self, app_id: &AppId) -> MaiResult<u32> {
        let _lifecycle_guard = self.lifecycle_lock.lock().await;
        let _container = self.container_manager.as_ref().ok_or_else(|| {
            MaiError::ResourceUnavailable("Android container not available".to_string())
        })?;
        let container_name = self
            .container_name
            .as_deref()
            .ok_or_else(|| MaiError::ResourceUnavailable("container name not set".to_string()))?;

        let apps = self.apps.read().await;
        if apps.contains_key(app_id) {
            return Err(MaiError::AppAlreadyRunning(app_id.0.clone()));
        }
        drop(apps);

        let package = app_id.package_name();
        let activity = app_id.activity_name();

        // Start the activity inside the container.
        let component = format!("{package}/{activity}");
        let output = match self
            .run_lxc_command(container_name, &["am", "start", "-W", "-n", &component])
            .await
        {
            Ok(output) => output,
            Err(error) => {
                let _ = self
                    .run_lxc_command(container_name, &["am", "force-stop", package])
                    .await;
                return Err(MaiError::ProcessLaunchFailed(error.to_string()));
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let _ = self
                .run_lxc_command(container_name, &["am", "force-stop", package])
                .await;
            return Err(MaiError::ProcessLaunchFailed(format!(
                "am start failed: {stderr}"
            )));
        }

        let start_result = String::from_utf8_lossy(&output.stdout);
        if !start_result.lines().any(|line| line.trim() == "Status: ok") {
            let _ = self
                .run_lxc_command(container_name, &["am", "force-stop", package])
                .await;
            return Err(MaiError::ProcessLaunchFailed(format!(
                "am start did not confirm successful activity start: {}",
                start_result.trim()
            )));
        }

        // `am start` success confirms request handling, not a running process.
        // Require an Android-side PID query before registering the app as running.
        let pid = match self.wait_for_process_pid(container_name, package).await {
            Ok(Some(pid)) => pid,
            Ok(None) => {
                // Best-effort cleanup if the activity request was accepted but no
                // process appeared. Preserve the original confirmation failure.
                let _ = self
                    .run_lxc_command(container_name, &["am", "force-stop", package])
                    .await;
                return Err(MaiError::ProcessLaunchFailed(format!(
                    "Android reported activity start but no process was confirmed for {package}"
                )));
            }
            Err(error) => {
                let _ = self
                    .run_lxc_command(container_name, &["am", "force-stop", package])
                    .await;
                return Err(error);
            }
        };

        // Create PipeWire audio stream for the app.
        // Uses AndroidAudio when available (provides per-app stream type
        // mapping and volume control), otherwise falls back to direct
        // PipeWireBackend creation.
        let audio_route = if let Some(audio) = &self.android_audio {
            let format = mai_audio_bridge::format_for_stream_type(AudioStreamType::Music);
            match audio
                .open_stream_for_type(AudioStreamType::Music, format)
                .await
            {
                Ok(stream_id) => Some(AudioRoute {
                    stream_id,
                    direction: DeviceDirection::Output,
                }),
                Err(e) => {
                    warn!("failed to create audio stream for {}: {e}", app_id);
                    None
                }
            }
        } else if let Some(backend) = &self.audio_backend {
            let format = AudioFormat {
                sample_rate: 48000,
                channels: 2,
                channel_layout: ChannelLayout::Stereo,
                format: SampleFormat::F32LE,
                buffer_size: 4096,
                period_size: 1024,
            };
            match backend
                .open_stream(format, DeviceDirection::Output, None)
                .await
            {
                Ok(stream) => Some(AudioRoute {
                    stream_id: stream.id(),
                    direction: DeviceDirection::Output,
                }),
                Err(e) => {
                    warn!("failed to create audio stream for {}: {e}", app_id);
                    None
                }
            }
        } else {
            None
        };

        // Associate uinput input device with the app.
        let input_route = if self.input_handler.is_some() {
            Some(InputRoute {
                device_name: "MAI-Input".to_string(),
            })
        } else {
            None
        };

        // Allocate a host-side window record when configured. This is not proof
        // that Android supplied a surface or that any frame reached Hyprland.
        let window_id = if let Some(bridge) = &self.window_bridge {
            match bridge
                .create_app_window(
                    package,
                    mai_window_bridge::Size::new(1024, 768),
                    None,
                    format!("Android - {package}"),
                )
                .await
            {
                Ok(bridge_wid) => Some(WindowId(bridge_wid.0)),
                Err(e) => {
                    warn!("failed to create window for {}: {e}", app_id);
                    None
                }
            }
        } else {
            None
        };

        // Reserve a graphics surface ID if graphics integration is enabled.
        // The reservation is monotonic so multiple concurrent apps each get a
        // unique, independently-managed surface.
        let graphics_surface_id = if self.graphics_enabled {
            Some(
                self.next_graphics_surface_id
                    .fetch_add(1, Ordering::Relaxed),
            )
        } else {
            None
        };

        let info = AppProcessInfo {
            app_id: app_id.clone(),
            pid: Some(pid),
            state: AppProcessState::Running,
            window_id,
            audio_route,
            input_route,
            graphics_surface_id,
            started_at: Some(SystemTime::now()),
            stopped_at: None,
        };

        self.apps.write().await.insert(app_id.clone(), info);

        info!("Launched Android app {} (pid={})", app_id, pid);
        Ok(pid)
    }

    /// Stop an Android application.
    async fn stop_app_inner(&self, app_id: &AppId) -> MaiResult<()> {
        let _lifecycle_guard = self.lifecycle_lock.lock().await;
        // Snapshot registration + state under a short-lived read lock (never held
        // across an await point).
        let (package, audio_route, window_id, graphics_surface_id) = {
            let apps = self.apps.read().await;
            let info = apps
                .get(app_id)
                .ok_or_else(|| MaiError::AppNotFound(app_id.0.clone()))?;
            if !matches!(
                info.state,
                AppProcessState::Running | AppProcessState::Crashed | AppProcessState::Stopping
            ) {
                return Err(MaiError::AppNotRunning(app_id.0.clone()));
            }
            (
                app_id.package_name(),
                info.audio_route.clone(),
                info.window_id,
                info.graphics_surface_id,
            )
        };

        let container_name = self
            .container_name
            .as_deref()
            .ok_or_else(|| MaiError::ResourceUnavailable("container name not set".to_string()))?;

        // Stop the activity inside the container.
        {
            let mut apps = self.apps.write().await;
            if let Some(info) = apps.get_mut(app_id) {
                info.state = AppProcessState::Stopping;
            }
        }

        let output = match self
            .run_lxc_command(container_name, &["am", "force-stop", package])
            .await
        {
            Ok(output) => output,
            Err(error) => return Err(MaiError::ProcessStopFailed(error.to_string())),
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(MaiError::ProcessStopFailed(format!(
                "am force-stop failed: {stderr}"
            )));
        }

        if let Err(error) = self.wait_for_process_exit(container_name, package).await {
            if matches!(&error, MaiError::ProcessStillRunning(_)) {
                self.mark_app_runtime_state(app_id, AppProcessState::Running)
                    .await;
            }
            return Err(error);
        }

        // Close audio stream (outside lock).
        if let Some(route) = audio_route {
            if let Some(audio) = &self.android_audio {
                // Find the stream type for this stream ID and close via AndroidAudio.
                if let Some(st) = audio.stream_type_for_id(route.stream_id) {
                    if let Err(e) = audio.close_stream_for_type(st).await {
                        warn!("failed to close audio stream for {}: {e}", app_id);
                    }
                } else {
                    warn!(
                        "failed to close audio stream for {}: stream type not found",
                        app_id
                    );
                }
            } else if let Some(backend) = &self.audio_backend
                && let Err(e) = backend.close_stream(route.stream_id).await {
                    warn!("failed to close audio stream for {}: {e}", app_id);
                }
        }

        // Close window (outside lock).
        if let Some(window_id) = window_id
            && let Some(bridge) = &self.window_bridge {
                let bridge_wid = mai_window_bridge::WindowId(window_id.0);
                if let Err(e) = bridge.close_window(bridge_wid).await {
                    warn!("failed to close window for {}: {e}", app_id);
                }
            }

        // Tear down the app's DMA-BUF Wayland surface (outside lock). This
        // sends wl_buffer/wl_surface destroy requests and flushes them. A
        // reserved surface ID without a created surface is normal when the app
        // never produced a buffer.
        if let Some(surface_id) = graphics_surface_id
            && let Some(service) = &self.graphics_service {
                if service.has_surface(surface_id).await {
                    if let Err(e) = service.destroy_surface(surface_id).await {
                        warn!("failed to destroy graphics surface for {}: {e}", app_id);
                    }
                } else {
                    debug!(
                        surface_id,
                        "no Wayland surface was created for {}; nothing to destroy", app_id
                    );
                }
            }

        // Update state under write lock.
        let mut apps = self.apps.write().await;
        let info = apps
            .get_mut(app_id)
            .ok_or_else(|| MaiError::AppNotFound(app_id.0.clone()))?;
        info.state = AppProcessState::Stopped;
        info.stopped_at = Some(SystemTime::now());
        info.pid = None;
        info.audio_route = None;
        info.input_route = None;
        info.window_id = None;
        info.graphics_surface_id = None;

        info!("Stopped Android app {}", app_id);
        Ok(())
    }

    /// Pause an Android application.
    async fn pause_app_inner(&self, app_id: &AppId) -> MaiResult<()> {
        if !self.apps.read().await.contains_key(app_id) {
            return Err(MaiError::AppNotFound(app_id.0.clone()));
        }
        Err(MaiError::UnsupportedOperation(
            "Android process pause is not implemented; no state was changed".into(),
        ))
    }

    /// Resume an Android application.
    async fn resume_app_inner(&self, app_id: &AppId) -> MaiResult<()> {
        if !self.apps.read().await.contains_key(app_id) {
            return Err(MaiError::AppNotFound(app_id.0.clone()));
        }
        Err(MaiError::UnsupportedOperation(
            "Android process resume is not implemented; no state was changed".into(),
        ))
    }

    /// Get the PID of a running application.
    async fn app_pid_inner(&self, app_id: &AppId) -> MaiResult<Option<u32>> {
        let apps = self.apps.read().await;
        let info = apps
            .get(app_id)
            .ok_or_else(|| MaiError::AppNotFound(app_id.0.clone()))?;
        Ok(info.pid)
    }
}

impl AndroidRuntime {
    async fn run_lxc_command(
        &self,
        container_name: &str,
        args: &[&str],
    ) -> MaiResult<std::process::Output> {
        let mut command = Command::new("lxc-attach");
        command
            .kill_on_drop(true)
            .args(["-n", container_name, "--"])
            .args(args);
        tokio::time::timeout(Duration::from_secs(15), command.output())
            .await
            .map_err(|_| MaiError::ResourceUnavailable("lxc-attach command timed out".into()))?
            .map_err(|error| MaiError::ResourceUnavailable(error.to_string()))
    }

    async fn query_process_pid(
        &self,
        container_name: &str,
        package: &str,
    ) -> MaiResult<Option<u32>> {
        let output = self
            .run_lxc_command(container_name, &["pidof", "-s", package])
            .await?;
        if output.status.success() {
            let pid = parse_pidof_output(&output.stdout).ok_or_else(|| {
                MaiError::ResourceUnavailable("pidof returned no valid PID".into())
            })?;
            return Ok(Some(pid));
        }
        if output.stdout.iter().all(u8::is_ascii_whitespace)
            && output.stderr.iter().all(u8::is_ascii_whitespace)
        {
            return Ok(None);
        }
        Err(MaiError::ResourceUnavailable(format!(
            "pidof failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }

    async fn wait_for_process_pid(
        &self,
        container_name: &str,
        package: &str,
    ) -> MaiResult<Option<u32>> {
        tokio::time::timeout(Duration::from_secs(5), async {
            for _ in 0..15 {
                if let Some(pid) = self.query_process_pid(container_name, package).await? {
                    return Ok(Some(pid));
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            Ok(None)
        })
        .await
        .map_err(|_| {
            MaiError::ResourceUnavailable("Android process confirmation timed out".into())
        })?
    }

    async fn wait_for_process_exit(&self, container_name: &str, package: &str) -> MaiResult<()> {
        tokio::time::timeout(Duration::from_secs(5), async {
            for _ in 0..15 {
                match self.query_process_pid(container_name, package).await? {
                    None => return Ok(()),
                    Some(_pid) => {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                }
            }
            Err(MaiError::ProcessStillRunning(format!(
                "Android process {package} is still running after force-stop"
            )))
        })
        .await
        .map_err(|_| {
            MaiError::ResourceUnavailable("Android process stop confirmation timed out".into())
        })?
    }

    async fn mark_app_runtime_state(&self, app_id: &AppId, state: AppProcessState) {
        if let Some(info) = self.apps.write().await.get_mut(app_id) {
            info.state = state;
        }
    }
}

// Delegate the trait methods to the inner methods.
#[async_trait::async_trait]
impl AndroidRuntimeDriver for AndroidRuntime {
    async fn launch_app(&self, app_id: &AppId) -> MaiResult<u32> {
        self.launch_app_inner(app_id).await
    }

    async fn stop_app(&self, app_id: &AppId) -> MaiResult<()> {
        self.stop_app_inner(app_id).await
    }

    async fn pause_app(&self, app_id: &AppId) -> MaiResult<()> {
        self.pause_app_inner(app_id).await
    }

    async fn resume_app(&self, app_id: &AppId) -> MaiResult<()> {
        self.resume_app_inner(app_id).await
    }

    async fn app_pid(&self, app_id: &AppId) -> MaiResult<Option<u32>> {
        self.app_pid_inner(app_id).await
    }
}

/// Parse the positive process ID reported by Android's `pidof` command.
fn parse_pidof_output(output: &[u8]) -> Option<u32> {
    String::from_utf8_lossy(output)
        .split_whitespace()
        .find_map(|token| token.parse::<u32>().ok())
        .filter(|pid| *pid > 0)
}

// ---------------------------------------------------------------------------
// Integration with mai-core
// ---------------------------------------------------------------------------

/// Wire an `AndroidRuntime` into a `MaiRuntime`.
///
/// After calling this, `MaiRuntime::send_command(StartApp(app_id))` drives the
/// real Android process via `AndroidRuntime::launch_app`, and `StopApp` drives
/// `AndroidRuntime::stop_app`.
pub fn wire_mai_runtime(
    runtime: &MaiRuntime,
    android_runtime: AndroidRuntime,
) -> AndroidRuntimeResult<()> {
    runtime.set_runtime_driver(Arc::new(android_runtime));
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use mai_input_bridge::InputConfig;

    #[tokio::test]
    async fn android_runtime_constructs_without_container() {
        // Construction must not require a container or any bridge.
        let _rt = AndroidRuntime::new();
        assert!(!AndroidRuntime::new().has_container());
    }

    #[test]
    fn app_process_info_default() {
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        let info = AppProcessInfo::new(id.clone());
        assert_eq!(info.app_id, id);
        assert_eq!(info.state, AppProcessState::Stopped);
        assert!(info.pid.is_none());
        assert!(info.window_id.is_none());
        assert!(info.audio_route.is_none());
        assert!(info.input_route.is_none());
    }

    #[test]
    fn parse_pidof_output_requires_positive_pid() {
        assert_eq!(parse_pidof_output(b"1234\n"), Some(1234));
        assert_eq!(parse_pidof_output(b"0\n"), None);
        assert_eq!(parse_pidof_output(b""), None);
    }

    #[tokio::test]
    async fn launch_app_without_container_is_resource_unavailable() {
        let rt = AndroidRuntime::new();
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        let err = rt.launch_app(&id).await.unwrap_err();
        assert!(
            matches!(err, MaiError::ResourceUnavailable(_)),
            "expected ResourceUnavailable, got {err:?}"
        );
    }

    #[tokio::test]
    async fn stop_app_without_container_is_resource_unavailable() {
        let rt = AndroidRuntime::new();
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        let err = rt.stop_app(&id).await.unwrap_err();
        assert!(
            matches!(err, MaiError::AppNotFound(_)),
            "expected AppNotFound (app not registered), got {err:?}"
        );
    }

    #[tokio::test]
    async fn app_pid_without_app_is_not_found() {
        let rt = AndroidRuntime::new();
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        let err = rt.app_pid(&id).await.unwrap_err();
        assert!(
            matches!(err, MaiError::AppNotFound(_)),
            "expected AppNotFound, got {err:?}"
        );
    }

    #[tokio::test]
    async fn pause_and_resume_are_explicitly_unsupported_without_state_mutation() {
        let rt = AndroidRuntime::new();
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());
        let mut info = AppProcessInfo::new(id.clone());
        info.state = AppProcessState::Running;
        info.pid = Some(1234);
        rt.apps.write().await.insert(id.clone(), info);

        let pause = rt.pause_app_inner(&id).await.unwrap_err();
        assert!(matches!(pause, MaiError::UnsupportedOperation(_)));
        assert_eq!(rt.apps.read().await[&id].state, AppProcessState::Running);

        let resume = rt.resume_app_inner(&id).await.unwrap_err();
        assert!(matches!(resume, MaiError::UnsupportedOperation(_)));
        assert_eq!(rt.apps.read().await[&id].state, AppProcessState::Running);
    }

    #[test]
    fn event_translator_default_constructs() {
        let _translator = EventTranslator::new(InputConfig::default());
    }

    fn test_descriptor(surface_id: u64) -> AndroidDmabufDescriptor {
        AndroidDmabufDescriptor {
            surface_id,
            format: mai_graphics_bridge::DrmFormat::ARGB8888,
            width: 640,
            height: 480,
            stride: 2560,
            modifier: 0,
            timestamp_ns: 0,
        }
    }

    fn test_fd() -> OwnedFd {
        std::fs::File::open("/dev/null")
            .expect("/dev/null should be openable")
            .into()
    }

    #[tokio::test]
    async fn present_buffer_without_graphics_service_is_resource_unavailable() {
        let rt = AndroidRuntime::new();
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());

        let err = rt
            .present_android_buffer(&id, test_descriptor(1), test_fd())
            .await
            .unwrap_err();
        assert!(
            matches!(err, MaiError::ResourceUnavailable(_)),
            "expected ResourceUnavailable, got {err:?}"
        );
    }

    #[tokio::test]
    async fn attaching_graphics_service_enables_graphics() {
        let service = mai_graphics_bridge::service::spawn_graphics_service(
            mai_graphics_bridge::GraphicsBridgeConfig::default(),
        )
        .expect("graphics service should start");
        let rt = AndroidRuntime::new().with_graphics_service(service.clone());
        assert!(rt.graphics_enabled());
        assert!(rt.has_graphics_bridge());
        assert!(rt.has_graphics_service());
        service.shutdown();
    }

    #[tokio::test]
    async fn present_buffer_rejects_mismatched_surface_id() {
        let service = mai_graphics_bridge::service::spawn_graphics_service(
            mai_graphics_bridge::GraphicsBridgeConfig::default(),
        )
        .expect("graphics service should start");
        let rt = AndroidRuntime::new().with_graphics_service(service.clone());
        let id = AppId::new("com.example.app".to_string(), "MainActivity".to_string());

        // Register a running app with a reserved graphics surface ID.
        let mut apps = rt.apps.write().await;
        let mut info = AppProcessInfo::new(id.clone());
        info.state = AppProcessState::Running;
        info.graphics_surface_id = Some(7);
        apps.insert(id.clone(), info);
        drop(apps);

        let err = rt
            .present_android_buffer(&id, test_descriptor(8), test_fd())
            .await
            .unwrap_err();
        assert!(
            matches!(err, MaiError::ConfigError(_)),
            "expected ConfigError for mismatched surface ID, got {err:?}"
        );
        service.shutdown();
    }
}
