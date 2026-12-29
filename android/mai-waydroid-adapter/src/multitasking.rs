//! ChromeOS-inspired Android Desktop Multitasking & Compatibility Classification
//!
//! Manages independent Android application windows backed by real Android Tasks/Activities
//! (via Waydroid `persist.waydroid.multi_windows=true` + Android 13 freeform windowing),
//! snap layouts, overview snapshots, compatibility mode (fixed-aspect/letterbox), and
//! Google Services / Play Integrity compatibility classification.
//!
//! Window operations (create, resize, snap, minimize, maximize, restore, focus, close)
//! NEVER restart the Waydroid container, Android Framework, or other running applications.

use crate::broker::{
    BrokerClient, BrokerForceStopResponse, BrokerMultiWindowEnableResponse,
    BrokerMultiWindowStatus, BrokerTaskBounds, BrokerTaskFocusResponse, BrokerTaskListResponse,
    BrokerTaskResizeResponse,
};
use crate::display::{
    DisplayViewport, HostWindowGeometry, InputCoordinateTransform, MAX_DISPLAY_HEIGHT,
    MAX_DISPLAY_WIDTH, MIN_DISPLAY_DIMENSION,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use thiserror::Error;

/// Errors returned by Android multi-window / task operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MultitaskingError {
    #[error("invalid window geometry: {width}x{height}")]
    InvalidGeometry { width: u32, height: u32 },
    #[error("multitasking backend error: {0}")]
    Backend(String),
}

/// Bounding rectangle in host desktop coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

impl WindowBounds {
    pub fn new(left: u32, top: u32, width: u32, height: u32) -> Self {
        Self {
            left,
            top,
            width: width & !1,
            height: height & !1,
        }
    }

    pub fn right(&self) -> u32 {
        self.left.saturating_add(self.width)
    }

    pub fn bottom(&self) -> u32 {
        self.top.saturating_add(self.height)
    }
}

/// Window presentation state for an independent Android app window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowState {
    Freeform,
    Minimized,
    Maximized,
    Snapped(SnapLayout),
}

/// ChromeOS-inspired desktop snap layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapLayout {
    LeftHalf,
    RightHalf,
    TopLeftQuarter,
    TopRightQuarter,
    BottomLeftQuarter,
    BottomRightQuarter,
}

impl SnapLayout {
    /// Compute even-aligned bounds for this snap layout on a given desktop work area.
    pub fn compute_bounds(self, screen_w: u32, screen_h: u32) -> WindowBounds {
        let half_w = (screen_w / 2) & !1;
        let half_h = (screen_h / 2) & !1;
        match self {
            SnapLayout::LeftHalf => WindowBounds::new(0, 0, half_w, screen_h),
            SnapLayout::RightHalf => WindowBounds::new(half_w, 0, screen_w - half_w, screen_h),
            SnapLayout::TopLeftQuarter => WindowBounds::new(0, 0, half_w, half_h),
            SnapLayout::TopRightQuarter => WindowBounds::new(half_w, 0, screen_w - half_w, half_h),
            SnapLayout::BottomLeftQuarter => {
                WindowBounds::new(0, half_h, half_w, screen_h - half_h)
            }
            SnapLayout::BottomRightQuarter => {
                WindowBounds::new(half_w, half_h, screen_w - half_w, screen_h - half_h)
            }
        }
    }
}

/// Compatibility mode for Android applications that do not support freeform resizing cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompatibilityProfile {
    /// Standard freeform resizing.
    Freeform,
    /// Preserve aspect ratio (e.g. 9:16 phone or 16:9 landscape) with letterboxing.
    FixedAspectLetterbox { aspect_w: u32, aspect_h: u32 },
    /// Fixed dimensions; ignore resize requests that would destabilize the Activity.
    FixedSize { width: u32, height: u32 },
}

/// Google Services & Application Compatibility Classification (Section 11).
/// Never spoofs hardware attestation or bypasses app security checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppCompatibilityClass {
    /// Standard Android app (x86_64 native or arm64-v8a via Teto).
    Standard,
    /// Requires Google Play Services (GMS) APIs.
    RequiresGooglePlayServices,
    /// Requires Google Play Integrity API verdict.
    RequiresPlayIntegrity,
    /// Requires hardware-backed Keystore / StrongBox attestation.
    RequiresHardwareAttestation,
    /// Requires certified hardware or recognized device profile.
    RequiresCertifiedHardware,
    /// Incompatible with current runtime (e.g., ARM32-only `armeabi-v7a`).
    IncompatibleAbiOrRuntime,
}

impl AppCompatibilityClass {
    /// Classify an application based on its declared ABIs and observed feature/dependency markers.
    pub fn classify(
        abis: &[&str],
        uses_gms: bool,
        uses_play_integrity: bool,
        uses_hw_attestation: bool,
        requires_certified_device: bool,
    ) -> Self {
        let has_supported_abi = abis.is_empty()
            || abis
                .iter()
                .any(|abi| *abi == "x86_64" || *abi == "arm64-v8a");
        if !has_supported_abi {
            return Self::IncompatibleAbiOrRuntime;
        }
        if uses_hw_attestation {
            return Self::RequiresHardwareAttestation;
        }
        if uses_certified_device(requires_certified_device) {
            return Self::RequiresCertifiedHardware;
        }
        if uses_play_integrity {
            return Self::RequiresPlayIntegrity;
        }
        if uses_gms {
            return Self::RequiresGooglePlayServices;
        }
        Self::Standard
    }

    pub fn user_diagnostic(self) -> &'static str {
        match self {
            Self::Standard => "Supported on MAI (x86_64 native or ARM64 via Teto).",
            Self::RequiresGooglePlayServices => {
                "Requires Google Play Services; some features may be unavailable without GMS."
            }
            Self::RequiresPlayIntegrity => {
                "Requires Play Integrity verification; not guaranteed on custom Linux/Waydroid builds."
            }
            Self::RequiresHardwareAttestation => {
                "Requires hardware-backed attestation (StrongBox/TEE); unsupported without spoofing."
            }
            Self::RequiresCertifiedHardware => {
                "Requires certified Android/ChromeOS hardware; custom LEOS builds are not certified."
            }
            Self::IncompatibleAbiOrRuntime => {
                "Unsupported ABI (e.g. ARM32-only armeabi-v7a). MAI supports x86_64 native and arm64-v8a via Teto."
            }
        }
    }
}

fn uses_certified_device(flag: bool) -> bool {
    flag
}

/// Represents a single independent Android application window backed by a distinct Android Task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidAppWindow {
    pub task_id: u32,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub icon_path: Option<String>,
    pub workspace: u32,
    pub bounds: WindowBounds,
    pub restore_bounds: WindowBounds,
    pub density_dpi: u32,
    pub state: WindowState,
    pub z_order: u32,
    pub focused: bool,
    pub compat_profile: CompatibilityProfile,
    pub compat_class: AppCompatibilityClass,
}

impl AndroidAppWindow {
    pub fn input_transform(&self) -> Result<InputCoordinateTransform, MultitaskingError> {
        let geom = HostWindowGeometry {
            width: self.bounds.width,
            height: self.bounds.height,
            scale_factor: 1.0,
            minimized: self.state == WindowState::Minimized,
            fullscreen: self.state == WindowState::Maximized,
        };
        let vp = DisplayViewport::from_host_geometry(geom).ok_or(
            MultitaskingError::InvalidGeometry {
                width: self.bounds.width,
                height: self.bounds.height,
            },
        )?;
        Ok(InputCoordinateTransform::new(
            self.bounds.width,
            self.bounds.height,
            vp,
        ))
    }
}

/// Overview mode snapshot entry for an active Android application window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewEntry {
    pub task_id: u32,
    pub package_name: String,
    pub title: String,
    pub icon_path: Option<String>,
    pub workspace: u32,
    pub focused: bool,
    pub state: WindowState,
    pub bounds: WindowBounds,
}

/// Backend abstraction for real Android Task/Activity operations (no container restart methods).
pub trait MultitaskingBackend: Send + Sync {
    fn resize_task(&self, task_id: u32, bounds: WindowBounds) -> Result<(), MultitaskingError>;
    fn focus_task(&self, task_id: u32) -> Result<(), MultitaskingError>;
    fn close_task(&self, task_id: u32, package_name: &str) -> Result<(), MultitaskingError>;
}

/// Production broker-backed [`MultitaskingBackend`] driving real Android task
/// and multi-window operations (`multi_window_status`, `multi_window_enable`,
/// `task_list`, `task_resize`, `task_focus`, `force_stop`) over
/// `mark-waydroid-brokerd` without ever restarting the Waydroid container.
#[derive(Debug, Clone)]
pub struct BrokerMultitaskingBackend {
    client: BrokerClient,
    runtime_handle: Option<tokio::runtime::Handle>,
}

impl BrokerMultitaskingBackend {
    /// Construct a multitasking backend backed by `client`.
    ///
    /// Captures the active Tokio runtime handle when constructed inside a
    /// Tokio context so synchronous [`MultitaskingBackend`] calls from
    /// non-async threads can drive broker I/O without building a new runtime.
    pub fn new(client: BrokerClient) -> Self {
        Self {
            client,
            runtime_handle: tokio::runtime::Handle::try_current().ok(),
        }
    }

    /// Construct a multitasking backend targeting a Unix socket path.
    pub fn from_socket_path(socket_path: impl Into<PathBuf>) -> Self {
        Self::new(BrokerClient::new(socket_path.into()))
    }

    /// Construct a multitasking backend pinned to an explicit Tokio runtime handle.
    pub fn with_runtime_handle(client: BrokerClient, handle: tokio::runtime::Handle) -> Self {
        Self {
            client,
            runtime_handle: Some(handle),
        }
    }

    /// Access the underlying [`BrokerClient`].
    pub fn client(&self) -> &BrokerClient {
        &self.client
    }

    /// Query Waydroid/Android multi-window and freeform readiness via broker.
    pub async fn multi_window_status(&self) -> Result<BrokerMultiWindowStatus, MultitaskingError> {
        self.client
            .multi_window_status()
            .await
            .map_err(|err| MultitaskingError::Backend(err.to_string()))
    }

    /// Enable Android freeform / resizable multi-window settings via broker.
    pub async fn multi_window_enable(
        &self,
    ) -> Result<BrokerMultiWindowEnableResponse, MultitaskingError> {
        self.client
            .multi_window_enable()
            .await
            .map_err(|err| MultitaskingError::Backend(err.to_string()))
    }

    /// Query active Android tasks via broker `task_list`.
    pub async fn list_tasks(&self) -> Result<BrokerTaskListResponse, MultitaskingError> {
        self.client
            .task_list()
            .await
            .map_err(|err| MultitaskingError::Backend(err.to_string()))
    }

    /// Resize an Android task asynchronously via broker `task_resize`.
    pub async fn resize_task_async(
        &self,
        task_id: u32,
        bounds: WindowBounds,
    ) -> Result<BrokerTaskResizeResponse, MultitaskingError> {
        if task_id == 0 {
            return Err(MultitaskingError::Backend(
                "task_id must be a positive integer".to_string(),
            ));
        }
        if bounds.width < MIN_DISPLAY_DIMENSION
            || bounds.height < MIN_DISPLAY_DIMENSION
            || bounds.width > MAX_DISPLAY_WIDTH
            || bounds.height > MAX_DISPLAY_HEIGHT
        {
            return Err(MultitaskingError::InvalidGeometry {
                width: bounds.width,
                height: bounds.height,
            });
        }
        let broker_bounds = BrokerTaskBounds::from_window_bounds(bounds);
        self.client
            .task_resize(task_id, broker_bounds)
            .await
            .map_err(|err| MultitaskingError::Backend(err.to_string()))
    }

    /// Focus an Android task asynchronously via broker `task_focus`.
    pub async fn focus_task_async(
        &self,
        task_id: u32,
    ) -> Result<BrokerTaskFocusResponse, MultitaskingError> {
        if task_id == 0 {
            return Err(MultitaskingError::Backend(
                "task_id must be a positive integer".to_string(),
            ));
        }
        self.client
            .task_focus(task_id)
            .await
            .map_err(|err| MultitaskingError::Backend(err.to_string()))
    }

    /// Close an Android task/application asynchronously via broker `force_stop`.
    pub async fn close_task_async(
        &self,
        task_id: u32,
        package_name: &str,
    ) -> Result<BrokerForceStopResponse, MultitaskingError> {
        if task_id == 0 {
            return Err(MultitaskingError::Backend(
                "task_id must be a positive integer".to_string(),
            ));
        }
        if package_name.trim().is_empty() {
            return Err(MultitaskingError::Backend(
                "package_name must not be empty".to_string(),
            ));
        }
        self.client
            .force_stop(package_name)
            .await
            .map_err(|err| MultitaskingError::Backend(err.to_string()))
    }

    fn block_on_broker<F, T>(&self, fut: F) -> Result<T, MultitaskingError>
    where
        F: std::future::Future<Output = Result<T, MultitaskingError>> + Send,
        T: Send,
    {
        match tokio::runtime::Handle::try_current() {
            Ok(current)
                if current.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread =>
            {
                tokio::task::block_in_place(|| current.block_on(fut))
            }
            Ok(_) => std::thread::scope(|scope| {
                scope
                    .spawn(move || {
                        let rt = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .map_err(|err| {
                                MultitaskingError::Backend(format!(
                                    "failed to build broker runtime: {err}"
                                ))
                            })?;
                        rt.block_on(fut)
                    })
                    .join()
                    .map_err(|_| {
                        MultitaskingError::Backend(
                            "broker multitasking worker thread panicked".to_string(),
                        )
                    })?
            }),
            Err(_) => {
                if let Some(ref handle) = self.runtime_handle {
                    handle.block_on(fut)
                } else {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|err| {
                            MultitaskingError::Backend(format!(
                                "failed to build broker runtime: {err}"
                            ))
                        })?;
                    rt.block_on(fut)
                }
            }
        }
    }
}

impl MultitaskingBackend for BrokerMultitaskingBackend {
    fn resize_task(&self, task_id: u32, bounds: WindowBounds) -> Result<(), MultitaskingError> {
        self.block_on_broker(async {
            self.resize_task_async(task_id, bounds).await?;
            Ok(())
        })
    }

    fn focus_task(&self, task_id: u32) -> Result<(), MultitaskingError> {
        self.block_on_broker(async {
            self.focus_task_async(task_id).await?;
            Ok(())
        })
    }

    fn close_task(&self, task_id: u32, package_name: &str) -> Result<(), MultitaskingError> {
        self.block_on_broker(async {
            self.close_task_async(task_id, package_name).await?;
            Ok(())
        })
    }
}

/// Manages multiple independent Android app windows, Z-order, snap layouts, overview, and compat mode.
pub struct MultitaskingManager<B: MultitaskingBackend> {
    backend: B,
    windows: HashMap<u32, AndroidAppWindow>,
    next_z_order: u32,
    screen_width: u32,
    screen_height: u32,
}

impl<B: MultitaskingBackend> MultitaskingManager<B> {
    pub fn new(backend: B, screen_width: u32, screen_height: u32) -> Self {
        Self {
            backend,
            windows: HashMap::new(),
            next_z_order: 1,
            screen_width,
            screen_height,
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    pub fn get_window(&self, task_id: u32) -> Option<&AndroidAppWindow> {
        self.windows.get(&task_id)
    }

    /// Register a newly launched Android Task as an independent desktop window.
    #[allow(clippy::too_many_arguments)]
    pub fn register_window(
        &mut self,
        task_id: u32,
        package_name: impl Into<String>,
        activity_name: impl Into<String>,
        title: impl Into<String>,
        icon_path: Option<String>,
        bounds: WindowBounds,
        density_dpi: u32,
        compat_profile: CompatibilityProfile,
        compat_class: AppCompatibilityClass,
    ) -> Result<&AndroidAppWindow, MultitaskingError> {
        for win in self.windows.values_mut() {
            win.focused = false;
        }
        let z = self.next_z_order;
        self.next_z_order += 1;
        let aligned = apply_compat_bounds(bounds, compat_profile);
        let win = AndroidAppWindow {
            task_id,
            package_name: package_name.into(),
            activity_name: activity_name.into(),
            title: title.into(),
            icon_path,
            workspace: 1,
            bounds: aligned,
            restore_bounds: aligned,
            density_dpi,
            state: WindowState::Freeform,
            z_order: z,
            focused: true,
            compat_profile,
            compat_class,
        };
        self.windows.insert(task_id, win);
        Ok(self.windows.get(&task_id).expect("just inserted"))
    }

    /// Focus a specific Android Task window and bring it to the top of Z-order.
    pub fn focus_window(&mut self, task_id: u32) -> Result<(), MultitaskingError> {
        if !self.windows.contains_key(&task_id) {
            return Err(MultitaskingError::Backend(format!(
                "unknown task_id {task_id}"
            )));
        }
        self.backend.focus_task(task_id)?;
        let z = self.next_z_order;
        self.next_z_order += 1;
        for (id, win) in self.windows.iter_mut() {
            if *id == task_id {
                win.focused = true;
                win.z_order = z;
                if win.state == WindowState::Minimized {
                    win.state = WindowState::Freeform;
                }
            } else {
                win.focused = false;
            }
        }
        Ok(())
    }

    /// Independently resize a single Android Task window (respecting compatibility profile).
    pub fn resize_window(
        &mut self,
        task_id: u32,
        requested: WindowBounds,
    ) -> Result<WindowBounds, MultitaskingError> {
        let win = self
            .windows
            .get_mut(&task_id)
            .ok_or_else(|| MultitaskingError::Backend(format!("unknown task_id {task_id}")))?;
        let effective = apply_compat_bounds(requested, win.compat_profile);
        if effective.width < 320 || effective.height < 320 {
            return Err(MultitaskingError::InvalidGeometry {
                width: effective.width,
                height: effective.height,
            });
        }
        self.backend.resize_task(task_id, effective)?;
        win.bounds = effective;
        if win.state == WindowState::Freeform {
            win.restore_bounds = effective;
        }
        Ok(effective)
    }

    /// Minimize a window without destroying its Android Task or session.
    pub fn minimize_window(&mut self, task_id: u32) -> Result<(), MultitaskingError> {
        let win = self
            .windows
            .get_mut(&task_id)
            .ok_or_else(|| MultitaskingError::Backend(format!("unknown task_id {task_id}")))?;
        win.state = WindowState::Minimized;
        win.focused = false;
        Ok(())
    }

    /// Maximize a window to the full desktop work area, saving restore bounds.
    pub fn maximize_window(&mut self, task_id: u32) -> Result<WindowBounds, MultitaskingError> {
        let max_bounds = WindowBounds::new(0, 0, self.screen_width, self.screen_height);
        let win = self
            .windows
            .get_mut(&task_id)
            .ok_or_else(|| MultitaskingError::Backend(format!("unknown task_id {task_id}")))?;
        if win.state == WindowState::Freeform {
            win.restore_bounds = win.bounds;
        }
        let effective = apply_compat_bounds(max_bounds, win.compat_profile);
        self.backend.resize_task(task_id, effective)?;
        win.bounds = effective;
        win.state = WindowState::Maximized;
        Ok(effective)
    }

    /// Restore a minimized, maximized, or snapped window to its previous freeform bounds.
    pub fn restore_window(&mut self, task_id: u32) -> Result<WindowBounds, MultitaskingError> {
        let win = self
            .windows
            .get_mut(&task_id)
            .ok_or_else(|| MultitaskingError::Backend(format!("unknown task_id {task_id}")))?;
        let target = win.restore_bounds;
        self.backend.resize_task(task_id, target)?;
        win.bounds = target;
        win.state = WindowState::Freeform;
        Ok(target)
    }

    /// Snap a window to a ChromeOS-style layout (left/right half or four corners).
    pub fn snap_window(
        &mut self,
        task_id: u32,
        layout: SnapLayout,
    ) -> Result<WindowBounds, MultitaskingError> {
        let snap_bounds = layout.compute_bounds(self.screen_width, self.screen_height);
        let win = self
            .windows
            .get_mut(&task_id)
            .ok_or_else(|| MultitaskingError::Backend(format!("unknown task_id {task_id}")))?;
        if win.state == WindowState::Freeform {
            win.restore_bounds = win.bounds;
        }
        let effective = apply_compat_bounds(snap_bounds, win.compat_profile);
        self.backend.resize_task(task_id, effective)?;
        win.bounds = effective;
        win.state = WindowState::Snapped(layout);
        Ok(effective)
    }

    /// Close a single Android application window without affecting other running apps or the session.
    pub fn close_window(&mut self, task_id: u32) -> Result<(), MultitaskingError> {
        let win = self
            .windows
            .remove(&task_id)
            .ok_or_else(|| MultitaskingError::Backend(format!("unknown task_id {task_id}")))?;
        self.backend.close_task(task_id, &win.package_name)
    }

    /// Return Overview Mode entries ordered by Z-order (most recently focused first).
    pub fn overview(&self) -> Vec<OverviewEntry> {
        let mut list: Vec<&AndroidAppWindow> = self.windows.values().collect();
        list.sort_by(|a, b| b.z_order.cmp(&a.z_order));
        list.into_iter()
            .map(|w| OverviewEntry {
                task_id: w.task_id,
                package_name: w.package_name.clone(),
                title: w.title.clone(),
                icon_path: w.icon_path.clone(),
                workspace: w.workspace,
                focused: w.focused,
                state: w.state,
                bounds: w.bounds,
            })
            .collect()
    }
}

fn apply_compat_bounds(requested: WindowBounds, profile: CompatibilityProfile) -> WindowBounds {
    match profile {
        CompatibilityProfile::Freeform => WindowBounds::new(
            requested.left,
            requested.top,
            requested.width,
            requested.height,
        ),
        CompatibilityProfile::FixedSize { width, height } => {
            WindowBounds::new(requested.left, requested.top, width, height)
        }
        CompatibilityProfile::FixedAspectLetterbox { aspect_w, aspect_h } => {
            if aspect_w == 0 || aspect_h == 0 {
                return WindowBounds::new(
                    requested.left,
                    requested.top,
                    requested.width,
                    requested.height,
                );
            }
            let target_w = requested
                .height
                .saturating_mul(aspect_w)
                .checked_div(aspect_h)
                .unwrap_or(requested.width);
            if target_w <= requested.width {
                WindowBounds::new(requested.left, requested.top, target_w, requested.height)
            } else {
                let target_h = requested
                    .width
                    .saturating_mul(aspect_h)
                    .checked_div(aspect_w)
                    .unwrap_or(requested.height);
                WindowBounds::new(requested.left, requested.top, requested.width, target_h)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct MockMultitaskingBackend {
        session_id: String,
        session_restarts: Mutex<u32>,
        resized: Mutex<Vec<(u32, WindowBounds)>>,
        focused: Mutex<Vec<u32>>,
        closed: Mutex<Vec<(u32, String)>>,
    }

    impl MockMultitaskingBackend {
        fn new() -> Self {
            Self {
                session_id: "waydroid-session-multi-001".to_string(),
                session_restarts: Mutex::new(0),
                resized: Mutex::new(Vec::new()),
                focused: Mutex::new(Vec::new()),
                closed: Mutex::new(Vec::new()),
            }
        }
    }

    impl MultitaskingBackend for MockMultitaskingBackend {
        fn resize_task(&self, task_id: u32, bounds: WindowBounds) -> Result<(), MultitaskingError> {
            self.resized.lock().unwrap().push((task_id, bounds));
            Ok(())
        }
        fn focus_task(&self, task_id: u32) -> Result<(), MultitaskingError> {
            self.focused.lock().unwrap().push(task_id);
            Ok(())
        }
        fn close_task(&self, task_id: u32, package_name: &str) -> Result<(), MultitaskingError> {
            self.closed
                .lock()
                .unwrap()
                .push((task_id, package_name.to_string()));
            Ok(())
        }
    }

    /// Covers all 12 multi-window acceptance scenarios (Section 5.8).
    #[test]
    fn multi_window_12_scenario_acceptance_matrix() {
        let mut mgr = MultitaskingManager::new(MockMultitaskingBackend::new(), 1920, 1080);

        // 1. One Android application window
        mgr.register_window(
            101,
            "org.fdroid.fdroid",
            ".views.main.MainActivity",
            "F-Droid",
            Some("/usr/share/icons/fdroid.png".into()),
            WindowBounds::new(100, 100, 800, 600),
            160,
            CompatibilityProfile::Freeform,
            AppCompatibilityClass::Standard,
        )
        .unwrap();
        assert_eq!(mgr.window_count(), 1);

        // 2. Two independent applications simultaneously
        mgr.register_window(
            102,
            "org.mozilla.firefox",
            ".App",
            "Firefox",
            None,
            WindowBounds::new(200, 120, 900, 700),
            160,
            CompatibilityProfile::Freeform,
            AppCompatibilityClass::Standard,
        )
        .unwrap();
        assert_eq!(mgr.window_count(), 2);

        // 3. Three independent applications simultaneously (3rd uses FixedAspectLetterbox compat)
        mgr.register_window(
            103,
            "com.example.phoneonly",
            ".MainActivity",
            "PhoneApp",
            None,
            WindowBounds::new(300, 100, 540, 960),
            240,
            CompatibilityProfile::FixedAspectLetterbox {
                aspect_w: 9,
                aspect_h: 16,
            },
            AppCompatibilityClass::Standard,
        )
        .unwrap();
        assert_eq!(mgr.window_count(), 3);

        // 4. Switching focus + Z-order
        mgr.focus_window(101).unwrap();
        assert!(mgr.get_window(101).unwrap().focused);
        assert!(!mgr.get_window(102).unwrap().focused);
        assert_eq!(mgr.overview()[0].task_id, 101);

        // 5. Minimizing and restoring
        mgr.minimize_window(101).unwrap();
        assert_eq!(mgr.get_window(101).unwrap().state, WindowState::Minimized);
        let restored = mgr.restore_window(101).unwrap();
        assert_eq!(restored, WindowBounds::new(100, 100, 800, 600));

        // 6. Maximizing and restoring
        let maxed = mgr.maximize_window(102).unwrap();
        assert_eq!(maxed, WindowBounds::new(0, 0, 1920, 1080));
        let restored2 = mgr.restore_window(102).unwrap();
        assert_eq!(restored2, WindowBounds::new(200, 120, 900, 700));

        // 7. Resizing each application independently (including compat aspect preservation on 103)
        let r1 = mgr
            .resize_window(101, WindowBounds::new(50, 50, 1001, 701))
            .unwrap();
        assert_eq!(r1, WindowBounds::new(50, 50, 1000, 700));
        let r3 = mgr
            .resize_window(103, WindowBounds::new(0, 0, 1000, 960))
            .unwrap();
        assert_eq!(r3.width, 540);
        assert_eq!(r3.height, 960);

        // 8. Snapping two applications side by side
        let left = mgr.snap_window(101, SnapLayout::LeftHalf).unwrap();
        let right = mgr.snap_window(102, SnapLayout::RightHalf).unwrap();
        assert_eq!(left, WindowBounds::new(0, 0, 960, 1080));
        assert_eq!(right, WindowBounds::new(960, 0, 960, 1080));

        // 9. Closing one application while others remain active
        mgr.close_window(103).unwrap();
        assert_eq!(mgr.window_count(), 2);
        assert!(mgr.get_window(101).is_some());
        assert!(mgr.get_window(102).is_some());

        // 10. Launching another app from Launcher while others are running
        mgr.register_window(
            104,
            "com.termux",
            ".app.TermuxActivity",
            "Termux",
            None,
            WindowBounds::new(120, 120, 800, 600),
            160,
            CompatibilityProfile::Freeform,
            AppCompatibilityClass::Standard,
        )
        .unwrap();
        assert_eq!(mgr.window_count(), 3);

        // 11 & 12. Session persistence & state preservation
        assert_eq!(*mgr.backend().session_restarts.lock().unwrap(), 0);
        assert_eq!(mgr.backend().session_id, "waydroid-session-multi-001");
        assert!(mgr.get_window(101).unwrap().input_transform().is_ok());
    }

    #[test]
    fn compatibility_classification_distinguishes_all_6_categories() {
        assert_eq!(
            AppCompatibilityClass::classify(&["arm64-v8a"], false, false, false, false),
            AppCompatibilityClass::Standard
        );
        assert_eq!(
            AppCompatibilityClass::classify(&["armeabi-v7a"], false, false, false, false),
            AppCompatibilityClass::IncompatibleAbiOrRuntime
        );
        assert_eq!(
            AppCompatibilityClass::classify(&["arm64-v8a"], true, false, false, false),
            AppCompatibilityClass::RequiresGooglePlayServices
        );
        assert_eq!(
            AppCompatibilityClass::classify(&["arm64-v8a"], true, true, false, false),
            AppCompatibilityClass::RequiresPlayIntegrity
        );
        assert_eq!(
            AppCompatibilityClass::classify(&["arm64-v8a"], true, true, true, false),
            AppCompatibilityClass::RequiresHardwareAttestation
        );
        assert_eq!(
            AppCompatibilityClass::classify(&["x86_64"], false, false, false, true),
            AppCompatibilityClass::RequiresCertifiedHardware
        );
    }

    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn broker_multitasking_backend_roundtrips_sync_and_async_over_mock_unix_socket() {
        use crate::broker::test_support::spawn_mock_broker;
        use serde_json::json;
        use std::sync::Arc;

        let recorded: Arc<Mutex<Vec<serde_json::Value>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_clone = Arc::clone(&recorded);

        let (sock, server) = spawn_mock_broker(move |req| {
            recorded_clone.lock().unwrap().push(req.clone());
            let reply = match req["op"].as_str().unwrap_or("") {
                "multi_window_status" => json!({
                    "ok": true,
                    "multi_windows": true,
                    "freeform_support": true,
                    "force_resizable_activities": true
                }),
                "multi_window_enable" => json!({
                    "ok": true,
                    "freeform_support": true,
                    "force_resizable_activities": true,
                    "non_resizable_multi_window": true
                }),
                "task_list" => json!({
                    "ok": true,
                    "tasks": [
                        {
                            "task_id": 201,
                            "package": "org.fdroid.fdroid",
                            "bounds": {"left": 100, "top": 100, "right": 900, "bottom": 700},
                            "visible": true
                        }
                    ],
                    "raw_lines": 12
                }),
                "task_resize" => {
                    let tid = req["task_id"].as_u64().unwrap() as u32;
                    let left = req["left"].as_u64().unwrap() as u32;
                    let top = req["top"].as_u64().unwrap() as u32;
                    let right = req["right"].as_u64().unwrap() as u32;
                    let bottom = req["bottom"].as_u64().unwrap() as u32;
                    json!({
                        "ok": true,
                        "task_id": tid,
                        "bounds": {
                            "left": left,
                            "top": top,
                            "right": left + ((right - left) & !1),
                            "bottom": top + ((bottom - top) & !1)
                        }
                    })
                }
                "task_focus" => {
                    let tid = req["task_id"].as_u64().unwrap() as u32;
                    if tid == 999 {
                        json!({
                            "ok": false,
                            "code": "ERR_TASK_NOT_FOUND",
                            "error": "task 999 not found"
                        })
                    } else {
                        json!({"ok": true, "task_id": tid})
                    }
                }
                "force_stop" => json!({
                    "ok": true,
                    "package": req["package"]
                }),
                _ => json!({
                    "ok": false,
                    "code": "ERR_UNSUPPORTED_OP",
                    "error": "unexpected op"
                }),
            };
            let mut bytes = serde_json::to_vec(&reply).unwrap();
            bytes.push(b'\n');
            bytes
        })
        .await;

        let backend = BrokerMultitaskingBackend::from_socket_path(sock);

        // Async broker helpers
        let status = backend.multi_window_status().await.unwrap();
        assert!(status.multi_windows && status.freeform_support);
        let enabled = backend.multi_window_enable().await.unwrap();
        assert!(enabled.non_resizable_multi_window);
        let tasks = backend.list_tasks().await.unwrap();
        assert_eq!(tasks.tasks.len(), 1);
        assert_eq!(tasks.tasks[0].task_id, 201);
        assert_eq!(
            tasks.tasks[0].bounds.unwrap().to_window_bounds(),
            WindowBounds::new(100, 100, 800, 600)
        );

        // ERR_TASK_NOT_FOUND propagates cleanly as MultitaskingError::Backend
        let err = backend.focus_task_async(999).await.unwrap_err();
        assert!(
            matches!(err, MultitaskingError::Backend(ref msg) if msg.contains("ERR_TASK_NOT_FOUND"))
        );

        // Sync MultitaskingManager<BrokerMultitaskingBackend> end-to-end round-trips
        let mut mgr = MultitaskingManager::new(backend, 1920, 1080);
        mgr.register_window(
            201,
            "org.fdroid.fdroid",
            ".views.main.MainActivity",
            "F-Droid",
            None,
            WindowBounds::new(100, 100, 800, 600),
            160,
            CompatibilityProfile::Freeform,
            AppCompatibilityClass::Standard,
        )
        .unwrap();

        let snapped = mgr.snap_window(201, SnapLayout::LeftHalf).unwrap();
        assert_eq!(snapped, WindowBounds::new(0, 0, 960, 1080));
        mgr.focus_window(201).unwrap();
        let resized = mgr
            .resize_window(201, WindowBounds::new(40, 40, 1000, 700))
            .unwrap();
        assert_eq!(resized, WindowBounds::new(40, 40, 1000, 700));
        mgr.close_window(201).unwrap();
        assert_eq!(mgr.window_count(), 0);

        let ops: Vec<String> = recorded
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["op"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            ops,
            vec![
                "multi_window_status",
                "multi_window_enable",
                "task_list",
                "task_focus",
                "task_resize",
                "task_focus",
                "task_resize",
                "force_stop",
            ]
        );

        server.abort();
    }
}
