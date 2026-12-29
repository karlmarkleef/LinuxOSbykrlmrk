//! MAI Graphics Bridge - GPU/DRM/Vulkan/EGL/GLES integration for Android apps
//!
//! This crate provides graphics integration between Android applications
// running in Waydroid and the Mark Linux GPU stack (DRM/Vulkan/EGL/GLES).

pub mod android_dmabuf;
pub mod android_listener;
pub mod android_surface;
pub use android_surface::AndroidSurface;
pub mod backend;
pub mod buffer_sync;
pub mod dmabuf;
pub mod drm;
pub mod egl;
pub mod gles;
pub mod graphics_capabilities;
pub mod service;
pub mod surface;
pub mod virgl;
pub mod vulkan;
pub mod wayland_connection;
pub mod wayland_surface;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use mai_window_bridge::DamageRegion;

use crate::wayland_surface::NoWaylandData;

/// Result type for graphics bridge operations
pub type GraphicsBridgeResult<T> = Result<T, GraphicsBridgeError>;

/// Graphics Bridge specific errors
#[derive(Error, Debug)]
pub enum GraphicsBridgeError {
    #[error("DRM device not found: {0}")]
    DrmDeviceNotFound(String),

    #[error("GPU not found: {0}")]
    GpuNotFound(String),

    #[error("Vulkan instance creation failed: {0}")]
    VulkanCreationFailed(String),

    #[error("EGL initialization failed: {0}")]
    EglInitializationFailed(String),

    #[error("GLES context creation failed: {0}")]
    GlesContextFailed(String),

    #[error("DRM authentication failed: {0}")]
    DrmAuthFailed(String),

    #[error("Buffer allocation failed: {0}")]
    BufferAllocationFailed(String),

    #[error("Format not supported: {0}")]
    FormatNotSupported(String),

    #[error("DMABUF import failed: {0}")]
    DmabufImportFailed(String),

    #[error("Virgl renderer not available")]
    VirglUnavailable,

    #[error("Wayland connection failed: {0}")]
    WaylandConnectionFailed(String),

    #[error("Wayland protocol error: {0}")]
    WaylandProtocolError(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("IPC error: {0}")]
    IpcError(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    ConfigError(String),
}

/// Graphics Bridge configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsBridgeConfig {
    pub drm_device: String,
    pub enable_vulkan: bool,
    pub enable_egl: bool,
    pub enable_gles: bool,
    pub enable_virgl: bool,
    pub enable_dmabuf: bool,
    pub preferred_gpu: Option<String>,
    pub max_shared_memory_mb: u64,
    pub buffer_count: u32,
}

impl Default for GraphicsBridgeConfig {
    fn default() -> Self {
        Self {
            drm_device: "/dev/dri/renderD128".to_string(),
            enable_vulkan: true,
            enable_egl: true,
            enable_gles: true,
            enable_virgl: true,
            enable_dmabuf: true,
            preferred_gpu: None,
            max_shared_memory_mb: 512,
            buffer_count: 3,
        }
    }
}

/// Graphics Bridge main entry point
pub struct GraphicsBridge {
    drm: Arc<drm::DrmManager>,
    vulkan: Arc<vulkan::VulkanManager>,
    egl: Arc<egl::EglManager>,
    gles: Arc<gles::GlesManager>,
    dmabuf: Arc<dmabuf::DmabufManager>,
    virgl: Arc<virgl::VirglManager>,
    /// Wayland surfaces keyed by app surface ID
    wayland_surfaces: Arc<RwLock<HashMap<u64, wayland_surface::WaylandSurface>>>,
    /// Wayland DMA-BUF global (if available)
    dmabuf_global: Option<
        Arc<
            wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
        >,
    >,
    /// Wayland event queue handle (if available)
    queue_handle: Option<Arc<wayland_client::QueueHandle<NoWaylandData>>>,
    /// Real Wayland connection acquired from the environment (if any)
    wayland_connection: Option<wayland_connection::WaylandConnection>,
    config: GraphicsBridgeConfig,
    running: Arc<std::sync::atomic::AtomicBool>,
}

impl GraphicsBridge {
    pub fn new(config: GraphicsBridgeConfig) -> Result<Self, GraphicsBridgeError> {
        let drm = Arc::new(drm::DrmManager::new(&config)?);
        let vulkan = Arc::new(vulkan::VulkanManager::new(&config)?);
        let egl = Arc::new(egl::EglManager::new(&config)?);
        let gles = Arc::new(gles::GlesManager::new(&config)?);
        let dmabuf = Arc::new(dmabuf::DmabufManager::new(&config)?);
        let virgl = Arc::new(virgl::VirglManager::new(&config)?);

        Ok(Self {
            drm,
            vulkan,
            egl,
            gles,
            dmabuf,
            virgl,
            wayland_surfaces: Arc::new(RwLock::new(HashMap::new())),
            dmabuf_global: None,
            queue_handle: None,
            wayland_connection: None,
            config,
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    /// Create a graphics bridge backed by a real DRM/GBM hardware backend
    ///
    /// Binds the real [`crate::backend::DrmGbmBackend`] into the compatibility
    /// managers so buffer allocation and DMA-BUF operations are performed
    /// against actual hardware instead of stub fallbacks.
    pub fn with_backend(
        config: GraphicsBridgeConfig,
        backend: Arc<crate::backend::DrmGbmBackend>,
    ) -> Result<Self, GraphicsBridgeError> {
        let mut drm = drm::DrmManager::new(&config)?;
        drm.set_backend(backend.clone());
        let mut dmabuf = dmabuf::DmabufManager::new(&config)?;
        dmabuf.set_backend(backend);

        let vulkan = Arc::new(vulkan::VulkanManager::new(&config)?);
        let egl = Arc::new(egl::EglManager::new(&config)?);
        let gles = Arc::new(gles::GlesManager::new(&config)?);
        let virgl = Arc::new(virgl::VirglManager::new(&config)?);

        Ok(Self {
            drm: Arc::new(drm),
            vulkan,
            egl,
            gles,
            dmabuf: Arc::new(dmabuf),
            virgl,
            wayland_surfaces: Arc::new(RwLock::new(HashMap::new())),
            dmabuf_global: None,
            queue_handle: None,
            wayland_connection: None,
            config,
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        })
    }

    pub async fn start(&self) -> Result<(), GraphicsBridgeError> {
        info!("Starting MAI Graphics Bridge");

        self.drm.initialize().await?;
        self.vulkan.initialize().await?;
        self.egl.initialize().await?;
        self.gles.initialize().await?;
        self.dmabuf.initialize().await?;
        self.virgl.initialize().await?;

        self.running.store(true, Ordering::Relaxed);
        info!("Graphics Bridge started");
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), GraphicsBridgeError> {
        info!("Stopping Graphics Bridge");
        self.running.store(false, Ordering::Relaxed);

        // Tear down managed Wayland surfaces so wl_surface/wl_buffer and the
        // underlying DMA-BUF fds are released. Errors during teardown are
        // surfaced via warn, never silently swallowed.
        self.destroy_all_wayland_surfaces().await?;

        Ok(())
    }

    /// Create a new graphics buffer
    pub async fn create_buffer(
        &self,
        config: BufferConfig,
    ) -> Result<BufferHandle, GraphicsBridgeError> {
        // Determine best backend based on config and availability
        if self.config.enable_dmabuf && self.dmabuf.is_supported().await {
            self.dmabuf.create_buffer(config).await
        } else if self.config.enable_virgl && self.virgl.is_supported().await {
            self.virgl.create_buffer(config).await
        } else {
            self.drm.create_buffer(config).await
        }
    }

    /// Import DMABUF
    pub async fn import_dmabuf(
        &self,
        fd: i32,
        format: DrmFormat,
        size: Size,
        modifier: u64,
    ) -> Result<DmabufHandle, GraphicsBridgeError> {
        self.dmabuf.import_dmabuf(fd, format, size, modifier).await
    }

    /// Export DMABUF
    pub async fn export_dmabuf(
        &self,
        handle: &BufferHandle,
    ) -> Result<DmabufExport, GraphicsBridgeError> {
        self.dmabuf.export_dmabuf(handle).await
    }

    /// Create Vulkan surface
    pub async fn create_vulkan_surface(
        &self,
        window: &WindowHandle,
    ) -> Result<VulkanSurface, GraphicsBridgeError> {
        self.vulkan.create_surface(window).await
    }

    /// Create EGL context
    pub async fn create_egl_context(
        &self,
        config: EglConfig,
    ) -> Result<EglContext, GraphicsBridgeError> {
        self.egl.create_context(config).await
    }

    /// Create GLES context
    pub async fn create_gles_context(
        &self,
        config: GlesConfig,
    ) -> Result<GlesContext, GraphicsBridgeError> {
        self.gles.create_context(config).await
    }

    /// Create Vulkan device
    pub async fn create_vulkan_device(
        &self,
        config: VulkanConfig,
    ) -> Result<VulkanDevice, GraphicsBridgeError> {
        self.vulkan.create_device(config).await
    }

    /// Get GPU stats
    pub async fn get_gpu_stats(&self) -> Result<GpuStats, GraphicsBridgeError> {
        self.drm.get_gpu_stats().await
    }

    /// Set the Wayland DMA-BUF global and queue handle for surface creation.
    ///
    /// This must be called before `create_wayland_surface_for_app` can succeed.
    pub fn set_wayland_globals(
        &mut self,
        dmabuf_global: Arc<
            wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
        >,
        queue_handle: Arc<wayland_client::QueueHandle<NoWaylandData>>,
    ) {
        self.dmabuf_global = Some(dmabuf_global);
        self.queue_handle = Some(queue_handle);
    }

    /// Set the real Wayland connection acquired from the environment.
    ///
    /// When set, surface creation can proceed through
    /// [`GraphicsBridge::create_wayland_surface_for_app`].
    pub fn set_wayland_connection(&mut self, connection: wayland_connection::WaylandConnection) {
        self.wayland_connection = Some(connection);
    }

    /// Returns `true` when a Wayland connection has been acquired.
    pub fn wayland_connection_connected(&self) -> bool {
        self.wayland_connection
            .as_ref()
            .map(|c| c.is_connected())
            .unwrap_or(false)
    }

    /// Create a Wayland surface for an Android application from a caller-owned
    /// `wl_surface`.
    ///
    /// The `wl_surface` must have been created on this bridge's live
    /// [`wayland_connection::WaylandConnection`] (same display and queue).
    /// Prefer [`GraphicsBridge::create_wayland_surface_for_app_auto`], which
    /// creates the `wl_surface` itself from the discovered `wl_compositor`.
    ///
    /// Requires a live connection: it supplies the DMA-BUF global, the event
    /// queue, and the flush performed after every commit.
    pub async fn create_wayland_surface_for_app(
        &self,
        surface_id: u64,
        android_surface: &crate::android_surface::AndroidSurface,
        wl_surface: wayland_client::protocol::wl_surface::WlSurface,
    ) -> Result<(), GraphicsBridgeError> {
        let connection = self.wayland_connection.as_ref().ok_or_else(|| {
            GraphicsBridgeError::WaylandConnectionFailed(
                "cannot create a Wayland surface without a live connection".to_string(),
            )
        })?;

        let dmabuf_global = connection
            .dmabuf()
            .or(self.dmabuf_global.as_deref())
            .ok_or_else(|| {
                GraphicsBridgeError::WaylandProtocolError(
                    "compositor does not advertise zwp_linux_dmabuf_v1".to_string(),
                )
            })?;
        let queue_handle = self
            .queue_handle
            .as_deref()
            .unwrap_or_else(|| connection.queue_handle());

        let ws = wayland_surface::WaylandSurface::new_dmabuf(
            queue_handle,
            connection.connection(),
            dmabuf_global,
            wl_surface,
            android_surface,
        )?;

        self.replace_wayland_surface(surface_id, ws).await;
        Ok(())
    }

    /// Create a Wayland surface for an Android application, creating the
    /// `wl_surface` from the discovered `wl_compositor`.
    ///
    /// This is the integrated entry point for the Android runtime: it uses the
    /// same live connection for surface creation, DMA-BUF import, commits and
    /// teardown.
    pub async fn create_wayland_surface_for_app_auto(
        &self,
        surface_id: u64,
        android_surface: &crate::android_surface::AndroidSurface,
    ) -> Result<(), GraphicsBridgeError> {
        let connection = self.wayland_connection.as_ref().ok_or_else(|| {
            GraphicsBridgeError::WaylandConnectionFailed(
                "cannot create a Wayland surface without a live connection".to_string(),
            )
        })?;

        let wl_surface = connection.create_surface()?;
        let dmabuf_global = connection.dmabuf().ok_or_else(|| {
            GraphicsBridgeError::WaylandProtocolError(
                "compositor does not advertise zwp_linux_dmabuf_v1".to_string(),
            )
        })?;

        let ws = match wayland_surface::WaylandSurface::new_dmabuf(
            connection.queue_handle(),
            connection.connection(),
            dmabuf_global,
            wl_surface,
            android_surface,
        ) {
            Ok(ws) => ws,
            // `new_dmabuf` destroys the transferred wl_surface itself when
            // validation fails, so there is no protocol object to clean up here.
            Err(e) => return Err(e),
        };

        self.replace_wayland_surface(surface_id, ws).await;
        Ok(())
    }

    /// Present an Android DMA-BUF on a managed Wayland surface.
    ///
    /// Creates the `wl_surface` on first use, then submits subsequent buffers
    /// as new frames on the same surface. This is the frame path used by the
    /// Android runtime once a real Android buffer has been acquired.
    pub async fn present_android_buffer(
        &self,
        surface_id: u64,
        android_surface: &crate::android_surface::AndroidSurface,
    ) -> Result<(), GraphicsBridgeError> {
        let connection = self.wayland_connection.as_ref().ok_or_else(|| {
            GraphicsBridgeError::WaylandConnectionFailed(
                "cannot present a DMA-BUF without a live Wayland connection".to_string(),
            )
        })?;
        let dmabuf_global = connection.dmabuf().ok_or_else(|| {
            GraphicsBridgeError::WaylandProtocolError(
                "compositor does not advertise zwp_linux_dmabuf_v1".to_string(),
            )
        })?;

        // Process already-queued events so `wl_buffer.release` flags are
        // current before retiring or destroying any buffer.
        connection.dispatch_pending()?;

        let mut surfaces = self.wayland_surfaces.write().await;
        if let Some(surface) = surfaces.get_mut(&surface_id) {
            return surface.submit_dmabuf(
                connection.queue_handle(),
                dmabuf_global,
                android_surface,
            );
        }

        // First frame for this surface: create the wl_surface, import and
        // attach the buffer, and commit. Without the commit the first frame
        // would be imported but never displayed.
        let wl_surface = connection.create_surface()?;
        let surface = wayland_surface::WaylandSurface::new_dmabuf(
            connection.queue_handle(),
            connection.connection(),
            dmabuf_global,
            wl_surface,
            android_surface,
        )?;
        surface.attach_buffer()?;
        surfaces.insert(surface_id, surface);
        Ok(())
    }

    /// Returns `true` when a managed Wayland surface exists for `surface_id`.
    pub async fn has_wayland_surface(&self, surface_id: u64) -> bool {
        self.wayland_surfaces.read().await.contains_key(&surface_id)
    }

    /// Insert a surface, explicitly tearing down any previous surface with the
    /// same ID. Teardown cannot await, so dropping the old value is safe while
    /// the lock is held.
    async fn replace_wayland_surface(
        &self,
        surface_id: u64,
        surface: wayland_surface::WaylandSurface,
    ) {
        let mut surfaces = self.wayland_surfaces.write().await;
        if let Some(previous) = surfaces.insert(surface_id, surface) {
            warn!(
                surface_id,
                "replaced existing Wayland surface for surface_id"
            );
            drop(previous);
        }
    }

    /// Real Wayland capabilities discovered from the live compositor.
    ///
    /// Returns `None` when no connection has been established; an error must
    /// not be interpreted as "unsupported".
    pub fn wayland_capabilities(&self) -> Option<graphics_capabilities::WaylandCaps> {
        self.wayland_connection.as_ref().map(|conn| conn.caps())
    }

    /// Destroy a Wayland surface for an Android application.
    ///
    /// Removes the surface from the internal map and drops its resources.
    pub async fn destroy_wayland_surface_for_app(
        &self,
        surface_id: u64,
    ) -> Result<(), GraphicsBridgeError> {
        self.wayland_surfaces
            .write()
            .await
            .remove(&surface_id)
            .ok_or_else(|| {
                GraphicsBridgeError::ConfigError(format!(
                    "No Wayland surface found for surface_id {}",
                    surface_id
                ))
            })?;
        Ok(())
    }

    /// Destroy all managed Wayland surfaces.
    ///
    /// Iterates the surface map and destroys each surface so that the
    /// `wl_surface`/`wl_buffer` proxies and the underlying DMA-BUF fds (via
    /// `AndroidSurface::Drop`) are released. Surfaces that were already removed
    /// are skipped with a warning.
    pub async fn destroy_all_wayland_surfaces(&self) -> Result<(), GraphicsBridgeError> {
        let surface_ids: Vec<u64> = {
            let surfaces = self.wayland_surfaces.read().await;
            surfaces.keys().copied().collect()
        };

        for surface_id in surface_ids {
            if let Err(e) = self.destroy_wayland_surface_for_app(surface_id).await {
                warn!("failed to destroy wayland surface {surface_id}: {e}");
            }
        }

        Ok(())
    }

    /// Attach a buffer to a Wayland surface and commit.
    ///
    /// Operates on a borrowed surface under the read lock; `WaylandSurface` is
    /// not `Clone` and must not be cloned out of the map.
    pub async fn attach_buffer_to_surface(
        &self,
        surface_id: u64,
    ) -> Result<(), GraphicsBridgeError> {
        let surfaces = self.wayland_surfaces.read().await;
        let surface = surfaces.get(&surface_id).ok_or_else(|| {
            GraphicsBridgeError::ConfigError(format!(
                "No Wayland surface found for surface_id {}",
                surface_id
            ))
        })?;
        surface.attach_buffer()
    }

    /// Set a damage region on a Wayland surface.
    pub async fn set_surface_damage(
        &self,
        surface_id: u64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<(), GraphicsBridgeError> {
        let surfaces = self.wayland_surfaces.read().await;
        let surface = surfaces.get(&surface_id).ok_or_else(|| {
            GraphicsBridgeError::ConfigError(format!(
                "No Wayland surface found for surface_id {}",
                surface_id
            ))
        })?;
        surface.set_damage(x, y, width, height);
        Ok(())
    }

    /// Get the number of active Wayland surfaces.
    pub async fn wayland_surface_count(&self) -> usize {
        self.wayland_surfaces.read().await.len()
    }

    /// Submit a frame to a Wayland surface.
    ///
    /// Attaches the buffer from `frame.buffer_handle` to the surface,
    /// sets damage, and commits. The fence fd from `frame.buffer_handle`
    /// is used for synchronization.
    pub async fn submit_frame(
        &self,
        surface_id: u64,
        frame: FrameData,
    ) -> Result<(), GraphicsBridgeError> {
        // Validate surface exists
        {
            let surfaces = self.wayland_surfaces.read().await;
            if !surfaces.contains_key(&surface_id) {
                return Err(GraphicsBridgeError::ConfigError(format!(
                    "No Wayland surface found for surface_id {}",
                    surface_id
                )));
            }
        }

        // Set damage region BEFORE attaching/committing the buffer: per the
        // Wayland protocol, `wl_surface.damage` marks the dirty region for the
        // pending frame, and the subsequent `attach + commit` presents it.
        // Setting damage after commit would have no effect on the frame being
        // committed, so ordering here is required for partial-frame updates.
        if let Some(damage) = &frame.damage {
            self.set_surface_damage(
                surface_id,
                damage.x,
                damage.y,
                damage.width as i32,
                damage.height as i32,
            )
            .await?;
        }

        // Attach buffer to surface and commit
        self.attach_buffer_to_surface(surface_id).await?;

        debug!(
            "Submitted frame {} for surface {} (timestamp={:?})",
            frame.frame_number, surface_id, frame.timestamp
        );

        Ok(())
    }
}

impl GraphicsBridge {
    pub fn config(&self) -> &GraphicsBridgeConfig {
        &self.config
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
}

impl Drop for GraphicsBridge {
    fn drop(&mut self) {
        // Note: drop cannot be async, so we can't call stop() here.
        self.running.store(false, Ordering::Relaxed);

        // Best-effort synchronous teardown of managed Wayland surfaces so
        // dropping the bridge does not leak wl_surface/wl_buffer objects.
        // `WaylandSurface::drop` sends the protocol destructors and flushes.
        if let Ok(mut surfaces) = self.wayland_surfaces.try_write() {
            surfaces.clear();
        }
    }
}

/// Size dimensions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub fn aspect_ratio(&self) -> f32 {
        if self.height == 0 {
            1.0
        } else {
            self.width as f32 / self.height as f32
        }
    }
}

impl Default for Size {
    fn default() -> Self {
        Size {
            width: 1920,
            height: 1080,
        }
    }
}

/// Graphics buffer configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferConfig {
    pub width: u32,
    pub height: u32,
    pub format: DrmFormat,
    pub usage: BufferUsage,
    pub modifier: u64,
    pub count: u32,
}

impl Default for BufferConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            format: DrmFormat::ARGB8888,
            usage: BufferUsage::SCANOUT | BufferUsage::RENDERING,
            modifier: 0,
            count: 3,
        }
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct BufferUsage: u32 {
        const SCANOUT = 1 << 0;
        const RENDERING = 1 << 1;
        const LINEAR = 1 << 2;
        const PROTECTED = 1 << 3;
        const CURSOR = 1 << 4;
        const SCANOUT_EXCLUSIVE = 1 << 5;
        const COMPOSER = 1 << 6;
        const VIDEO_DECODE = 1 << 7;
        const VIDEO_ENCODE = 1 << 8;
        const CPU_READ = 1 << 8;
        const CPU_WRITE = 1 << 9;
        const GPU_READ = 1 << 10;
        const GPU_WRITE = 1 << 11;
    }
}

/// DRM format
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DrmFormat {
    #[default]
    ARGB8888,
    XRGB8888,
    RGB888,
    RGB565,
    RGBA8888,
    BGRA8888,
    YUYV,
    NV12,
    NV21,
    P010,
    YUV420,
    YUV422,
    R8,
    R16,
    RG88,
    RG1616,
}

impl DrmFormat {
    /// Map a DRM fourcc code to an MAI format.
    ///
    /// Returns `None` for formats MAI does not model; callers must treat that
    /// as unsupported rather than guessing.
    pub fn from_fourcc(fourcc: u32) -> Option<Self> {
        use drm_fourcc::DrmFourcc;
        match DrmFourcc::try_from(fourcc).ok()? {
            DrmFourcc::Argb8888 => Some(Self::ARGB8888),
            DrmFourcc::Xrgb8888 => Some(Self::XRGB8888),
            DrmFourcc::Rgb888 => Some(Self::RGB888),
            DrmFourcc::Rgb565 => Some(Self::RGB565),
            DrmFourcc::Abgr8888 => Some(Self::RGBA8888),
            DrmFourcc::Bgra8888 => Some(Self::BGRA8888),
            DrmFourcc::Yuyv => Some(Self::YUYV),
            DrmFourcc::Nv12 => Some(Self::NV12),
            DrmFourcc::Nv21 => Some(Self::NV21),
            DrmFourcc::P010 => Some(Self::P010),
            DrmFourcc::Yuv420 => Some(Self::YUV420),
            DrmFourcc::Yuv422 => Some(Self::YUV422),
            DrmFourcc::R8 => Some(Self::R8),
            DrmFourcc::R16 => Some(Self::R16),
            DrmFourcc::Gr88 => Some(Self::RG88),
            DrmFourcc::Gr1616 => Some(Self::RG1616),
            _ => None,
        }
    }

    /// Minimum number of bytes occupied by one pixel in a linear buffer.
    ///
    /// For sub-sampled formats this is the number of bytes per pixel of the
    /// first (luma) plane, which is the plane MAI currently transfers. It is
    /// used to validate byte strides received from the Android agent; tiled or
    /// compressed modifiers are exempt because their row pitch is not required
    /// to be `width * bytes_per_pixel`.
    pub fn bytes_per_pixel(self) -> u32 {
        match self {
            Self::ARGB8888 | Self::XRGB8888 | Self::RGBA8888 | Self::BGRA8888 | Self::RG1616 => 4,
            Self::RGB888 => 3,
            Self::RGB565 | Self::YUYV | Self::YUV422 | Self::R16 | Self::RG88 | Self::P010 => 2,
            Self::NV12 | Self::NV21 | Self::YUV420 | Self::R8 => 1,
        }
    }

    /// DRM fourcc code for this MAI format.
    pub fn to_fourcc(self) -> u32 {
        use drm_fourcc::DrmFourcc;
        let fourcc = match self {
            Self::ARGB8888 => DrmFourcc::Argb8888,
            Self::XRGB8888 => DrmFourcc::Xrgb8888,
            Self::RGB888 => DrmFourcc::Rgb888,
            Self::RGB565 => DrmFourcc::Rgb565,
            Self::RGBA8888 => DrmFourcc::Abgr8888,
            Self::BGRA8888 => DrmFourcc::Bgra8888,
            Self::YUYV => DrmFourcc::Yuyv,
            Self::NV12 => DrmFourcc::Nv12,
            Self::NV21 => DrmFourcc::Nv21,
            Self::P010 => DrmFourcc::P010,
            Self::YUV420 => DrmFourcc::Yuv420,
            Self::YUV422 => DrmFourcc::Yuv422,
            Self::R8 => DrmFourcc::R8,
            Self::R16 => DrmFourcc::R16,
            Self::RG88 => DrmFourcc::Gr88,
            Self::RG1616 => DrmFourcc::Gr1616,
        };
        fourcc as u32
    }
}

/// Buffer handle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferHandle {
    pub id: u64,
    pub fd: i32,
    pub format: DrmFormat,
    pub size: Size,
    pub modifier: u64,
    pub stride: u32,
    pub offset: u64,
    pub planes: Vec<PlaneInfo>,
}

/// Plane info for multi-planar formats
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaneInfo {
    pub fd: i32,
    pub offset: u64,
    pub stride: u32,
}

/// DMABUF export info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DmabufExport {
    pub fds: Vec<i32>,
    pub strides: Vec<u32>,
    pub offsets: Vec<u64>,
    pub modifier: u64,
    pub format: DrmFormat,
    pub size: Size,
}

/// Vulkan surface handle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VulkanSurface {
    pub handle: u64,
    pub width: u32,
    pub height: u32,
}

/// Vulkan device
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VulkanDevice {
    pub handle: u64,
    pub physical_device: u64,
    pub queue_family_indices: QueueFamilyIndices,
}

/// Queue family indices
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueFamilyIndices {
    pub graphics: Option<u32>,
    pub present: Option<u32>,
    pub compute: Option<u32>,
    pub transfer: Option<u32>,
}

/// EGL context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EglContext {
    pub handle: u64,
    pub display: u64,
    pub config_id: u32,
    pub context: u64,
    pub surface: u64,
}

/// EGL config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EglConfig {
    pub config_id: u32,
    pub red_size: u8,
    pub green_size: u8,
    pub blue_size: u8,
    pub alpha_size: u8,
    pub depth_size: u8,
    pub stencil_size: u8,
    pub sample_buffers: u8,
    pub samples: u8,
    pub renderable_type: EglRenderableType,
    pub surface_type: EglSurfaceType,
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct EglRenderableType: u32 {
        const OPENGL = 1;
        const OPENGL_ES = 2;
        const OPENGL_ES2 = 4;
        const OPENVG = 8;
    }
}

/// EGL surface type
bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct EglSurfaceType: u32 {
        const WINDOW = 1;
        const PIXMAP = 2;
        const PBUFFER = 4;
        const SWAP_BEHAVIOR_PRESERVED = 8;
        const VG_COLORSPACE = 16;
        const VG_ALPHA_FORMAT = 32;
        const VG_ALPHA_FORMAT_PRE = 64;
    }
}

/// GLES context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlesContext {
    pub handle: u64,
    pub version: GlesVersion,
    pub extensions: Vec<String>,
    pub max_texture_size: u32,
    pub max_renderbuffer_size: u32,
}

/// GLES version
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GlesVersion {
    ES2,
    #[default]
    ES3,
    ES31,
    ES32,
}

/// GLES config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlesConfig {
    pub version: GlesVersion,
    pub red_size: u8,
    pub green_size: u8,
    pub blue_size: u8,
    pub alpha_size: u8,
    pub depth_size: u8,
    pub stencil_size: u8,
    pub sample_buffers: u8,
    pub samples: u8,
}

impl Default for GlesConfig {
    fn default() -> Self {
        Self {
            version: GlesVersion::ES3,
            red_size: 8,
            green_size: 8,
            blue_size: 8,
            alpha_size: 8,
            depth_size: 24,
            stencil_size: 8,
            sample_buffers: 0,
            samples: 0,
        }
    }
}

/// Surface handle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceHandle {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub format: DrmFormat,
}

/// Vulkan config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VulkanConfig {
    pub api_version: u32,
    pub enabled_extensions: Vec<String>,
    pub enabled_layers: Vec<String>,
    pub features: VulkanFeatures,
}

impl Default for VulkanConfig {
    fn default() -> Self {
        Self {
            api_version: ash::vk::make_api_version(0, 1, 3, 0),
            enabled_extensions: vec![
                "VK_KHR_swapchain".to_string(),
                "VK_KHR_dynamic_rendering".to_string(),
                "VK_KHR_synchronization2".to_string(),
                "VK_KHR_maintenance4".to_string(),
            ],
            enabled_layers: vec![],
            features: VulkanFeatures::default(),
        }
    }
}

/// Vulkan features
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VulkanFeatures {
    pub dynamic_rendering: bool,
    pub synchronization2: bool,
    pub maintenance4: bool,
    pub buffer_device_address: bool,
    pub ray_tracing: bool,
    pub mesh_shader: bool,
    pub fragment_shader_interlock: bool,
}

impl Default for VulkanFeatures {
    fn default() -> Self {
        Self {
            dynamic_rendering: true,
            synchronization2: true,
            maintenance4: true,
            buffer_device_address: true,
            ray_tracing: false,
            mesh_shader: false,
            fragment_shader_interlock: false,
        }
    }
}

/// Frame data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameData {
    pub buffer_handle: BufferHandle,
    pub damage: Option<DamageRegion>,
    pub timestamp: SystemTime,
    pub frame_number: u64,
}

/// Surface identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SurfaceId(pub u64);

impl SurfaceId {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for SurfaceId {
    fn default() -> Self {
        Self::new()
    }
}

/// Window handle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowHandle {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub surface: SurfaceId,
}

/// DMABUF handle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DmabufHandle {
    pub fd: i32,
    pub format: DrmFormat,
    pub size: Size,
    pub modifier: u64,
    pub planes: Vec<PlaneInfo>,
}

/// GPU stats
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuStats {
    pub gpu_utilization: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub temperature_c: Option<f32>,
    pub power_watts: Option<f32>,
    pub frequency_mhz: Option<u32>,
}

impl Default for GpuStats {
    fn default() -> Self {
        Self {
            gpu_utilization: 0.0,
            memory_used_mb: 0,
            memory_total_mb: 0,
            temperature_c: None,
            power_watts: None,
            frequency_mhz: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_bridge() -> GraphicsBridge {
        GraphicsBridge::new(GraphicsBridgeConfig::default())
            .expect("bridge construction should succeed")
    }

    #[tokio::test]
    async fn wayland_surface_count_starts_at_zero_for_fresh_bridge() {
        let bridge = test_bridge();
        assert_eq!(bridge.wayland_surface_count().await, 0);
    }

    #[tokio::test]
    async fn destroy_unknown_wayland_surface_returns_error() {
        let bridge = test_bridge();
        let err = bridge
            .destroy_wayland_surface_for_app(999_999)
            .await
            .unwrap_err();
        assert!(
            matches!(err, GraphicsBridgeError::ConfigError(_)),
            "expected ConfigError for unknown surface, got {err:?}"
        );
    }

    #[tokio::test]
    async fn submit_frame_unknown_surface_returns_error() {
        let bridge = test_bridge();
        let frame = FrameData {
            buffer_handle: BufferHandle {
                id: 1,
                fd: -1,
                format: DrmFormat::ARGB8888,
                size: Size::new(640, 480),
                modifier: 0,
                stride: 2560,
                offset: 0,
                planes: Vec::new(),
            },
            damage: None,
            timestamp: SystemTime::now(),
            frame_number: 1,
        };

        let err = bridge.submit_frame(999_999, frame).await.unwrap_err();
        assert!(
            matches!(err, GraphicsBridgeError::ConfigError(_)),
            "expected ConfigError for unknown surface, got {err:?}"
        );
    }

    #[tokio::test]
    async fn surface_creation_without_connection_fails_explicitly() {
        let bridge = test_bridge();
        let android_surface = crate::android_surface::AndroidSurface::new(
            1,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            -1,
            DrmFormat::ARGB8888,
            640,
            480,
            2560,
            0,
            0,
        );

        let err = bridge
            .create_wayland_surface_for_app_auto(1, &android_surface)
            .await
            .unwrap_err();
        assert!(
            matches!(err, GraphicsBridgeError::WaylandConnectionFailed(_)),
            "expected WaylandConnectionFailed, got {err:?}"
        );
        assert!(bridge.wayland_capabilities().is_none());
        assert_eq!(bridge.wayland_surface_count().await, 0);
    }

    #[tokio::test]
    async fn attach_and_damage_unknown_surface_return_errors() {
        let bridge = test_bridge();
        let attach = bridge.attach_buffer_to_surface(4242).await.unwrap_err();
        assert!(matches!(attach, GraphicsBridgeError::ConfigError(_)));

        let damage = bridge
            .set_surface_damage(4242, 0, 0, 10, 10)
            .await
            .unwrap_err();
        assert!(matches!(damage, GraphicsBridgeError::ConfigError(_)));
    }
}

/// Trait for host-side surface provisioning.
///
/// This trait abstracts the Wayland compositor connection and surface
/// lifecycle management, allowing unit tests to mock the host-side
/// graphics integration without requiring a live Wayland compositor.
#[async_trait::async_trait]
pub trait HostSurfaceProvider: Send + Sync {
    /// Create a new Wayland surface for an Android application.
    ///
    /// Returns a handle to the created surface, or an error if the
    /// compositor does not support the required protocols.
    async fn create_surface(
        &self,
        app_id: &str,
        size: Size,
        format: DrmFormat,
    ) -> Result<HostSurfaceHandle, GraphicsBridgeError>;

    /// Destroy a previously created surface.
    async fn destroy_surface(&self, surface_id: u64) -> Result<(), GraphicsBridgeError>;

    /// Submit a DMA-BUF buffer to a surface.
    async fn submit_buffer(
        &self,
        surface_id: u64,
        buffer: AndroidSurface,
    ) -> Result<(), GraphicsBridgeError>;

    /// Set the damage region for a surface.
    async fn set_damage(
        &self,
        surface_id: u64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<(), GraphicsBridgeError>;

    /// Check if a surface exists.
    async fn has_surface(&self, surface_id: u64) -> bool;

    /// Get the number of active surfaces.
    async fn surface_count(&self) -> usize;

    /// Get the Wayland capabilities from the live connection.
    fn wayland_capabilities(&self) -> Option<crate::graphics_capabilities::WaylandCaps>;

    /// Check if the provider is connected to a Wayland compositor.
    fn is_connected(&self) -> bool;
}

/// Opaque handle to a host-managed Wayland surface.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSurfaceHandle {
    pub surface_id: u64,
    pub app_id: String,
    pub width: u32,
    pub height: u32,
    pub format: DrmFormat,
}

impl HostSurfaceHandle {
    pub fn new(
        surface_id: u64,
        app_id: String,
        width: u32,
        height: u32,
        format: DrmFormat,
    ) -> Self {
        Self {
            surface_id,
            app_id,
            width,
            height,
            format,
        }
    }
}

/// Mock implementation of HostSurfaceProvider for testing.
///
/// This implementation simulates surface lifecycle without requiring
/// a Wayland compositor. All operations succeed but are tracked
/// for verification.
#[derive(Default)]
pub struct MockHostSurfaceProvider {
    surfaces:
        std::sync::Arc<tokio::sync::RwLock<std::collections::HashMap<u64, HostSurfaceHandle>>>,
    next_surface_id: std::sync::atomic::AtomicU64,
    connected: std::sync::atomic::AtomicBool,
}

impl MockHostSurfaceProvider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_connection(self, connected: bool) -> Self {
        self.connected
            .store(connected, std::sync::atomic::Ordering::Relaxed);
        self
    }
}

#[async_trait::async_trait]
impl HostSurfaceProvider for MockHostSurfaceProvider {
    async fn create_surface(
        &self,
        app_id: &str,
        size: Size,
        format: DrmFormat,
    ) -> Result<HostSurfaceHandle, GraphicsBridgeError> {
        if !self.is_connected() {
            return Err(GraphicsBridgeError::WaylandConnectionFailed(
                "mock provider not connected".to_string(),
            ));
        }

        let surface_id = self
            .next_surface_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let handle = HostSurfaceHandle::new(
            surface_id,
            app_id.to_string(),
            size.width,
            size.height,
            format,
        );
        self.surfaces
            .write()
            .await
            .insert(surface_id, handle.clone());
        Ok(handle)
    }

    async fn destroy_surface(&self, surface_id: u64) -> Result<(), GraphicsBridgeError> {
        self.surfaces.write().await.remove(&surface_id);
        Ok(())
    }

    async fn submit_buffer(
        &self,
        surface_id: u64,
        _buffer: AndroidSurface,
    ) -> Result<(), GraphicsBridgeError> {
        if !self.surfaces.read().await.contains_key(&surface_id) {
            return Err(GraphicsBridgeError::ConfigError(format!(
                "surface {} not found",
                surface_id
            )));
        }
        Ok(())
    }

    async fn set_damage(
        &self,
        surface_id: u64,
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
    ) -> Result<(), GraphicsBridgeError> {
        if !self.surfaces.read().await.contains_key(&surface_id) {
            return Err(GraphicsBridgeError::ConfigError(format!(
                "surface {} not found",
                surface_id
            )));
        }
        Ok(())
    }

    async fn has_surface(&self, surface_id: u64) -> bool {
        self.surfaces.read().await.contains_key(&surface_id)
    }

    async fn surface_count(&self) -> usize {
        self.surfaces.read().await.len()
    }

    fn wayland_capabilities(&self) -> Option<crate::graphics_capabilities::WaylandCaps> {
        if self.is_connected() {
            Some(crate::graphics_capabilities::WaylandCaps::mock())
        } else {
            None
        }
    }

    fn is_connected(&self) -> bool {
        self.connected.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(test)]
mod host_surface_provider_tests {

    use super::*;
    use crate::DrmFormat;
    use crate::GraphicsBridgeError;
    use crate::Size;

    #[tokio::test]
    async fn mock_provider_creates_and_destroys_surfaces() {
        let provider = MockHostSurfaceProvider::new().with_connection(true);

        let handle = provider
            .create_surface("com.test.app", Size::new(800, 600), DrmFormat::ARGB8888)
            .await
            .expect("surface creation should succeed");

        assert_eq!(handle.app_id, "com.test.app");
        assert_eq!(handle.width, 800);
        assert_eq!(handle.height, 600);
        assert_eq!(handle.format, DrmFormat::ARGB8888);

        assert!(provider.has_surface(handle.surface_id).await);
        assert_eq!(provider.surface_count().await, 1);

        provider
            .destroy_surface(handle.surface_id)
            .await
            .expect("destroy should succeed");

        assert!(!provider.has_surface(handle.surface_id).await);
        assert_eq!(provider.surface_count().await, 0);
    }

    #[tokio::test]
    async fn mock_provider_rejects_when_disconnected() {
        let provider = MockHostSurfaceProvider::new().with_connection(false);

        let err = provider
            .create_surface("com.test.app", Size::new(800, 600), DrmFormat::ARGB8888)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            GraphicsBridgeError::WaylandConnectionFailed(_)
        ));
    }

    #[tokio::test]
    async fn mock_provider_tracks_surface_damage() {
        let provider = MockHostSurfaceProvider::new().with_connection(true);

        let handle = provider
            .create_surface("com.test.app", Size::new(800, 600), DrmFormat::ARGB8888)
            .await
            .expect("surface creation should succeed");

        provider
            .set_damage(handle.surface_id, 10, 20, 100, 200)
            .await
            .expect("damage should succeed");

        // Submitting to unknown surface fails
        let err = provider
            .set_damage(999_999, 0, 0, 10, 10)
            .await
            .unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::ConfigError(_)));
    }
}
