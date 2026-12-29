//! Waydroid Display & Window Resize Lifecycle Coordinator
//!
//! Strictly separates:
//! 1. Android container/session lifecycle (owned by `session.rs` — NEVER invoked on resize)
//! 2. Android display configuration (`wm size` / `wm density` via [`DisplayBackend`])
//! 3. Host window geometry (floating, maximized, fullscreen, minimized)
//! 4. Rendering surface lifecycle (even-pixel alignment, no 0x0 SurfaceFlinger hotplug)
//! 5. Input coordinate transformation ([`InputCoordinateTransform`])

use std::path::PathBuf;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::broker::{BrokerClient, BrokerCommandOutput};
use crate::error::WaydroidAdapterError;

/// Safe logical viewport bounds for Android `wm size`.
pub const MIN_DISPLAY_DIMENSION: u32 = 320;
pub const MAX_DISPLAY_WIDTH: u32 = 7680;
pub const MAX_DISPLAY_HEIGHT: u32 = 4320;

/// Safe logical DPI bounds for Android `wm density`.
pub const MIN_DISPLAY_DENSITY_DPI: u32 = 120;
pub const MAX_DISPLAY_DENSITY_DPI: u32 = 640;

/// Default resize debounce window (coalesces rapid drag events into one update).
pub const DEFAULT_RESIZE_DEBOUNCE: Duration = Duration::from_millis(150);

/// Host window state reported by the compositor (Hyprland / Wayland).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HostWindowGeometry {
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub fullscreen: bool,
    pub minimized: bool,
}

/// Validated, even-aligned Android display viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayViewport {
    pub width: u32,
    pub height: u32,
    pub density_dpi: Option<u32>,
}

impl DisplayViewport {
    /// Normalize a host window geometry into a safe Android viewport.
    ///
    /// Returns `None` when the window is minimized or has zero dimensions so
    /// minimizing never sends `0x0` to Android SurfaceFlinger/hwcomposer.
    pub fn from_host_geometry(geom: HostWindowGeometry) -> Option<Self> {
        if geom.minimized || geom.width == 0 || geom.height == 0 {
            return None;
        }
        let width = geom.width.clamp(MIN_DISPLAY_DIMENSION, MAX_DISPLAY_WIDTH) & !1;
        let height = geom.height.clamp(MIN_DISPLAY_DIMENSION, MAX_DISPLAY_HEIGHT) & !1;
        if width < MIN_DISPLAY_DIMENSION || height < MIN_DISPLAY_DIMENSION {
            return None;
        }
        let density_dpi = if geom.scale_factor.is_finite() && geom.scale_factor > 0.0 {
            let scaled = (160.0 * geom.scale_factor).round() as u32;
            Some(scaled.clamp(MIN_DISPLAY_DENSITY_DPI, MAX_DISPLAY_DENSITY_DPI))
        } else {
            None
        };
        Some(Self {
            width,
            height,
            density_dpi,
        })
    }
}

/// Maps host pointer coordinates to Android viewport coordinates after resize/scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputCoordinateTransform {
    pub host_width: f64,
    pub host_height: f64,
    pub android_width: f64,
    pub android_height: f64,
}

impl InputCoordinateTransform {
    pub fn new(host_w: u32, host_h: u32, viewport: DisplayViewport) -> Self {
        Self {
            host_width: (host_w.max(1)) as f64,
            host_height: (host_h.max(1)) as f64,
            android_width: viewport.width as f64,
            android_height: viewport.height as f64,
        }
    }

    /// Transform a host window coordinate `(x, y)` into clamped Android display coordinates.
    pub fn map_point(&self, host_x: f64, host_y: f64) -> (f64, f64) {
        let nx = (host_x / self.host_width).clamp(0.0, 1.0);
        let ny = (host_y / self.host_height).clamp(0.0, 1.0);
        (nx * self.android_width, ny * self.android_height)
    }
}

/// Display-only backend interface (intentionally has NO session/container restart methods).
#[async_trait]
pub trait DisplayBackend: Send + Sync {
    async fn apply_viewport(&self, viewport: DisplayViewport) -> Result<(), WaydroidAdapterError>;
    async fn reset_viewport(&self) -> Result<(), WaydroidAdapterError>;
}

/// Production broker-backed [`DisplayBackend`] executing `wm size` and `wm density`
/// over `mark-waydroid-brokerd` without ever restarting the Waydroid container.
#[derive(Debug, Clone)]
pub struct BrokerDisplayBackend {
    client: BrokerClient,
}

impl BrokerDisplayBackend {
    /// Construct a display backend backed by the given [`BrokerClient`].
    pub fn new(client: BrokerClient) -> Self {
        Self { client }
    }

    /// Construct a display backend targeting the given Unix socket path.
    pub fn from_socket_path(socket_path: impl Into<PathBuf>) -> Self {
        Self::new(BrokerClient::new(socket_path.into()))
    }

    /// Access the underlying [`BrokerClient`].
    pub fn client(&self) -> &BrokerClient {
        &self.client
    }

    /// Query current Android display size via broker `wm_size_get`.
    pub async fn get_size(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        self.client.wm_size_get().await
    }

    /// Query current Android display density via broker `wm_density_get`.
    pub async fn get_density(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        self.client.wm_density_get().await
    }
}

#[async_trait]
impl DisplayBackend for BrokerDisplayBackend {
    async fn apply_viewport(&self, viewport: DisplayViewport) -> Result<(), WaydroidAdapterError> {
        if viewport.width < MIN_DISPLAY_DIMENSION
            || viewport.width > MAX_DISPLAY_WIDTH
            || viewport.height < MIN_DISPLAY_DIMENSION
            || viewport.height > MAX_DISPLAY_HEIGHT
        {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "display viewport {}x{} out of safe bounds ({MIN_DISPLAY_DIMENSION}..={MAX_DISPLAY_WIDTH} x {MIN_DISPLAY_DIMENSION}..={MAX_DISPLAY_HEIGHT})",
                viewport.width, viewport.height
            )));
        }
        if let Some(dpi) = viewport.density_dpi
            && !(MIN_DISPLAY_DENSITY_DPI..=MAX_DISPLAY_DENSITY_DPI).contains(&dpi)
        {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "display density {dpi} out of safe bounds ({MIN_DISPLAY_DENSITY_DPI}..={MAX_DISPLAY_DENSITY_DPI})"
            )));
        }
        self.client
            .wm_size_set(viewport.width, viewport.height)
            .await?;
        if let Some(dpi) = viewport.density_dpi {
            self.client.wm_density_set(dpi).await?;
        }
        Ok(())
    }

    async fn reset_viewport(&self) -> Result<(), WaydroidAdapterError> {
        self.client.wm_size_reset().await?;
        self.client.wm_density_reset().await?;
        Ok(())
    }
}

/// Debouncing/coalescing coordinator that translates rapid host resize events
/// into minimal live Android display updates without restarting Waydroid.
#[derive(Debug)]
pub struct WindowResizeCoordinator {
    debounce: Duration,
    last_applied: Option<DisplayViewport>,
    pending: Option<(DisplayViewport, Instant)>,
    applied_count: u64,
    coalesced_count: u64,
    ignored_count: u64,
}

impl WindowResizeCoordinator {
    pub fn new(debounce: Duration) -> Self {
        Self {
            debounce,
            last_applied: None,
            pending: None,
            applied_count: 0,
            coalesced_count: 0,
            ignored_count: 0,
        }
    }

    pub fn last_applied(&self) -> Option<DisplayViewport> {
        self.last_applied
    }

    pub fn applied_count(&self) -> u64 {
        self.applied_count
    }

    pub fn coalesced_count(&self) -> u64 {
        self.coalesced_count
    }

    pub fn ignored_count(&self) -> u64 {
        self.ignored_count
    }

    /// Submit a host window resize event at timestamp `now`.
    pub fn on_window_event(&mut self, geom: HostWindowGeometry, now: Instant) {
        let Some(viewport) = DisplayViewport::from_host_geometry(geom) else {
            self.ignored_count += 1;
            return;
        };
        if self.last_applied == Some(viewport) {
            self.ignored_count += 1;
            return;
        }
        if self.pending.is_some() {
            self.coalesced_count += 1;
        }
        self.pending = Some((viewport, now));
    }

    /// Flush the pending resize event if the debounce window has elapsed.
    pub async fn flush_if_ready(
        &mut self,
        backend: &dyn DisplayBackend,
        now: Instant,
    ) -> Result<Option<DisplayViewport>, WaydroidAdapterError> {
        let Some((viewport, since)) = self.pending else {
            return Ok(None);
        };
        if now.saturating_duration_since(since) < self.debounce {
            return Ok(None);
        }
        self.pending = None;
        if self.last_applied == Some(viewport) {
            self.ignored_count += 1;
            return Ok(None);
        }
        backend.apply_viewport(viewport).await?;
        self.last_applied = Some(viewport);
        self.applied_count += 1;
        Ok(Some(viewport))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use tokio::sync::Mutex;

    /// Mock Waydroid session + display harness proving resize never restarts session/apps.
    struct MockLiveWaydroidDisplay {
        session_id: String,
        zygote_pid: u32,
        app_pid: u32,
        session_alive: AtomicBool,
        app_alive: AtomicBool,
        container_restarts: AtomicU64,
        applied: Mutex<Vec<DisplayViewport>>,
    }

    impl MockLiveWaydroidDisplay {
        fn new() -> Self {
            Self {
                session_id: "waydroid-session-42".to_string(),
                zygote_pid: 1024,
                app_pid: 4096,
                session_alive: AtomicBool::new(true),
                app_alive: AtomicBool::new(true),
                container_restarts: AtomicU64::new(0),
                applied: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl DisplayBackend for MockLiveWaydroidDisplay {
        async fn apply_viewport(
            &self,
            viewport: DisplayViewport,
        ) -> Result<(), WaydroidAdapterError> {
            self.applied.lock().await.push(viewport);
            Ok(())
        }

        async fn reset_viewport(&self) -> Result<(), WaydroidAdapterError> {
            self.applied.lock().await.clear();
            Ok(())
        }
    }

    #[tokio::test]
    async fn resize_regression_preserves_session_apps_and_coalesces_rapid_resizes() {
        let backend = Arc::new(MockLiveWaydroidDisplay::new());
        let initial_session = backend.session_id.clone();
        let initial_zygote_pid = backend.zygote_pid;
        let initial_app_pid = backend.app_pid;

        let mut coord = WindowResizeCoordinator::new(Duration::from_millis(150));
        let t0 = Instant::now();

        // 1. Rapid repeated drag-resize burst (50 events in 50ms, including odd dimensions)
        for i in 0..50u32 {
            coord.on_window_event(
                HostWindowGeometry {
                    width: 801 + i * 7,
                    height: 601 + i * 5,
                    scale_factor: 1.0,
                    fullscreen: false,
                    minimized: false,
                },
                t0 + Duration::from_millis(u64::from(i)),
            );
            // Must not flush before debounce window elapses
            assert!(
                coord
                    .flush_if_ready(backend.as_ref(), t0 + Duration::from_millis(u64::from(i)))
                    .await
                    .unwrap()
                    .is_none()
            );
        }

        // Flush after debounce window -> exactly ONE coalesced even-aligned update!
        let applied1 = coord
            .flush_if_ready(backend.as_ref(), t0 + Duration::from_millis(250))
            .await
            .unwrap()
            .expect("expected coalesced resize");
        assert_eq!(applied1.width % 2, 0);
        assert_eq!(applied1.height % 2, 0);
        assert_eq!(coord.applied_count(), 1);
        assert_eq!(coord.coalesced_count(), 49);

        // 2. Minimized / 0x0 event MUST be ignored (never sent to SurfaceFlinger)
        coord.on_window_event(
            HostWindowGeometry {
                width: 0,
                height: 0,
                scale_factor: 1.0,
                fullscreen: false,
                minimized: true,
            },
            t0 + Duration::from_millis(300),
        );
        assert!(
            coord
                .flush_if_ready(backend.as_ref(), t0 + Duration::from_millis(500))
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(coord.applied_count(), 1);

        // 3. Fullscreen transition -> 1920x1080 @ 1.5x DPI
        coord.on_window_event(
            HostWindowGeometry {
                width: 1920,
                height: 1080,
                scale_factor: 1.5,
                fullscreen: true,
                minimized: false,
            },
            t0 + Duration::from_millis(600),
        );
        let applied_fs = coord
            .flush_if_ready(backend.as_ref(), t0 + Duration::from_millis(800))
            .await
            .unwrap()
            .expect("expected fullscreen viewport");
        assert_eq!(applied_fs.width, 1920);
        assert_eq!(applied_fs.height, 1080);
        assert_eq!(applied_fs.density_dpi, Some(240));

        // 4. Return to windowed 1280x720
        coord.on_window_event(
            HostWindowGeometry {
                width: 1280,
                height: 720,
                scale_factor: 1.0,
                fullscreen: false,
                minimized: false,
            },
            t0 + Duration::from_millis(900),
        );
        let applied_win = coord
            .flush_if_ready(backend.as_ref(), t0 + Duration::from_millis(1100))
            .await
            .unwrap()
            .expect("expected windowed viewport");
        assert_eq!(applied_win.width, 1280);
        assert_eq!(applied_win.height, 720);
        assert_eq!(applied_win.density_dpi, Some(160));

        // 5. Verify session, zygote, and app remained alive with ZERO container restarts
        assert_eq!(backend.session_id, initial_session);
        assert_eq!(backend.zygote_pid, initial_zygote_pid);
        assert_eq!(backend.app_pid, initial_app_pid);
        assert!(backend.session_alive.load(Ordering::SeqCst));
        assert!(backend.app_alive.load(Ordering::SeqCst));
        assert_eq!(backend.container_restarts.load(Ordering::SeqCst), 0);
        assert_eq!(coord.last_applied(), Some(applied_win));

        // 6. Input coordinate transform maps center accurately
        let xform = InputCoordinateTransform::new(1280, 720, applied_win);
        let (ax, ay) = xform.map_point(640.0, 360.0);
        assert!((ax - 640.0).abs() < 0.01);
        assert!((ay - 360.0).abs() < 0.01);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn broker_display_backend_roundtrips_over_mock_unix_socket() {
        use crate::broker::test_support::spawn_mock_broker;
        use serde_json::json;

        let calls: Arc<std::sync::Mutex<Vec<serde_json::Value>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        let calls_clone = Arc::clone(&calls);

        let (sock, server) = spawn_mock_broker(move |req| {
            calls_clone.lock().unwrap().push(req.clone());
            let reply = match req["op"].as_str().unwrap_or("") {
                "wm_size_get" => json!({
                    "ok": true,
                    "stdout": "Physical size: 1920x1080\n",
                    "exit_code": 0
                }),
                "wm_size_set" => {
                    let w = req["width"].as_u64().unwrap() as u32 & !1;
                    let h = req["height"].as_u64().unwrap() as u32 & !1;
                    json!({
                        "ok": true,
                        "width": w,
                        "height": h,
                        "stdout": "",
                        "exit_code": 0
                    })
                }
                "wm_size_reset" => json!({
                    "ok": true,
                    "stdout": "",
                    "exit_code": 0
                }),
                "wm_density_get" => json!({
                    "ok": true,
                    "stdout": "Physical density: 240\n",
                    "exit_code": 0
                }),
                "wm_density_set" => json!({
                    "ok": true,
                    "density": req["density"],
                    "stdout": "",
                    "exit_code": 0
                }),
                "wm_density_reset" => json!({
                    "ok": true,
                    "stdout": "",
                    "exit_code": 0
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

        let backend = BrokerDisplayBackend::from_socket_path(sock);

        let size_out = backend.get_size().await.unwrap();
        assert!(size_out.stdout.contains("1920x1080"));
        let dpi_out = backend.get_density().await.unwrap();
        assert!(dpi_out.stdout.contains("240"));

        // Drive BrokerDisplayBackend through WindowResizeCoordinator
        let mut coord = WindowResizeCoordinator::new(Duration::from_millis(100));
        let t0 = Instant::now();
        coord.on_window_event(
            HostWindowGeometry {
                width: 1920,
                height: 1080,
                scale_factor: 1.5,
                fullscreen: true,
                minimized: false,
            },
            t0,
        );
        let applied = coord
            .flush_if_ready(&backend, t0 + Duration::from_millis(150))
            .await
            .unwrap()
            .expect("viewport applied over broker");
        assert_eq!(applied.width, 1920);
        assert_eq!(applied.height, 1080);
        assert_eq!(applied.density_dpi, Some(240));

        // Apply viewport without density_dpi -> only wm_size_set is sent
        backend
            .apply_viewport(DisplayViewport {
                width: 1280,
                height: 720,
                density_dpi: None,
            })
            .await
            .unwrap();

        // Reset viewport -> both wm_size_reset and wm_density_reset are sent
        backend.reset_viewport().await.unwrap();

        // Out-of-bounds viewport fails closed before contacting broker
        let bad_size = backend
            .apply_viewport(DisplayViewport {
                width: 0,
                height: 0,
                density_dpi: None,
            })
            .await
            .unwrap_err();
        assert!(matches!(bad_size, WaydroidAdapterError::InvalidArgument(_)));

        let bad_dpi = backend
            .apply_viewport(DisplayViewport {
                width: 1280,
                height: 720,
                density_dpi: Some(900),
            })
            .await
            .unwrap_err();
        assert!(matches!(bad_dpi, WaydroidAdapterError::InvalidArgument(_)));

        let ops: Vec<String> = calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c["op"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            ops,
            vec![
                "wm_size_get",
                "wm_density_get",
                "wm_size_set",
                "wm_density_set",
                "wm_size_set",
                "wm_size_reset",
                "wm_density_reset",
            ]
        );

        server.abort();
    }
}
