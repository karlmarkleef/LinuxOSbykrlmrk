//! Wayland surface integration for MAI Graphics Bridge
//!
//! Real implementation using `zwp_linux_dmabuf_v1` / `zwp_linux_buffer_params_v1`
//! protocol for DMA-BUF buffer sharing with Wayland compositors (e.g. Hyprland).
//!
//! Each Android application gets an independent `wl_surface` backed by a
//! DMA-BUF buffer imported from the Android container.
//!
//! # Ownership
//!
//! `WaylandSurface` is deliberately **not** `Clone`. The DMA-BUF file
//! descriptor remains owned by the caller's [`AndroidSurface`]; this type only
//! stores the buffer metadata needed for presentation. This removes the
//! previous double-ownership hazard where cloning a surface cloned the raw fd
//! owner.
//!
//! Dropping a `wayland-client` proxy does **not** send the protocol destructor
//! request (the generated proxies have no `Drop` implementation). Teardown is
//! therefore explicit: `wl_buffer.destroy()` and `wl_surface.destroy()` are
//! sent, followed by a connection flush.

use std::os::fd::RawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use wayland_client::Connection;
use wayland_client::Dispatch;
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::{
    Flags, ZwpLinuxBufferParamsV1,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1;

use crate::wayland_connection::{DmabufFormat, GlobalInfo, GlobalList};
use crate::{BufferHandle, DrmFormat, GraphicsBridgeError, android_surface::AndroidSurface};

/// Dispatch state for all MAI-created Wayland proxies.
///
/// Registry and linux-dmabuf events are recorded into shared storage when it
/// has been attached (discovery); otherwise the state is inert. Using one
/// state type for every proxy keeps a single [`QueueHandle`] type across the
/// bridge.
#[derive(Debug, Clone, Default)]
pub struct NoWaylandData {
    globals: Option<Arc<Mutex<GlobalList>>>,
    dmabuf_formats: Option<Arc<Mutex<Vec<DmabufFormat>>>>,
    /// Release flag for the `wl_buffer` this state is attached to.
    ///
    /// A buffer may only be destroyed after the compositor sends
    /// `wl_buffer.release`; destroying it earlier can leave the compositor
    /// referencing freed backing storage.
    buffer_release: Option<Arc<AtomicBool>>,
}

impl NoWaylandData {
    /// State that records discovery events into the connection's shared lists.
    pub(crate) fn with_storage(
        globals: Arc<Mutex<GlobalList>>,
        dmabuf_formats: Arc<Mutex<Vec<DmabufFormat>>>,
    ) -> Self {
        Self {
            globals: Some(globals),
            dmabuf_formats: Some(dmabuf_formats),
            buffer_release: None,
        }
    }

    /// Per-buffer state that records the `wl_buffer.release` event.
    fn for_buffer(release: Arc<AtomicBool>) -> Self {
        Self {
            buffer_release: Some(release),
            ..Self::default()
        }
    }

    pub(crate) fn record_global(&mut self, info: GlobalInfo) {
        if let Some(globals) = &self.globals {
            lock(globals).insert(info);
        }
    }

    pub(crate) fn remove_global(&mut self, name: u32) {
        if let Some(globals) = &self.globals {
            lock(globals).remove(name);
        }
    }

    pub(crate) fn record_dmabuf_format(&mut self, format: DmabufFormat) {
        if let Some(formats) = &self.dmabuf_formats {
            let mut formats = lock(formats);
            if !formats.contains(&format) {
                formats.push(format);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Dispatch<ZwpLinuxBufferParamsV1, NoWaylandData> for NoWaylandData {
    fn event(
        _state: &mut NoWaylandData,
        _proxy: &ZwpLinuxBufferParamsV1,
        _event: <ZwpLinuxBufferParamsV1 as wayland_client::Proxy>::Event,
        _data: &NoWaylandData,
        _conn: &Connection,
        _qhandle: &QueueHandle<NoWaylandData>,
    ) {
        // `create_immed` reports failures as a fatal wl_display error rather
        // than buffer-params events, so there is nothing to handle here.
    }
}

impl Dispatch<WlBuffer, NoWaylandData> for NoWaylandData {
    fn event(
        _state: &mut NoWaylandData,
        _proxy: &WlBuffer,
        event: <WlBuffer as wayland_client::Proxy>::Event,
        data: &NoWaylandData,
        _conn: &Connection,
        _qhandle: &QueueHandle<NoWaylandData>,
    ) {
        // `release` is the only wl_buffer event. It is delivered with the
        // per-proxy user data created by `NoWaylandData::for_buffer`.
        if matches!(event, wayland_client::protocol::wl_buffer::Event::Release)
            && let Some(release) = &data.buffer_release
        {
            release.store(true, Ordering::Release);
        }
    }
}

impl Dispatch<WlSurface, NoWaylandData> for NoWaylandData {
    fn event(
        _state: &mut NoWaylandData,
        _proxy: &WlSurface,
        _event: <WlSurface as wayland_client::Proxy>::Event,
        _data: &NoWaylandData,
        _conn: &Connection,
        _qhandle: &QueueHandle<NoWaylandData>,
    ) {
        // wl_surface has no events in the core protocol.
    }
}

impl Dispatch<WlCompositor, NoWaylandData> for NoWaylandData {
    fn event(
        _state: &mut NoWaylandData,
        _proxy: &WlCompositor,
        _event: <WlCompositor as wayland_client::Proxy>::Event,
        _data: &NoWaylandData,
        _conn: &Connection,
        _qhandle: &QueueHandle<NoWaylandData>,
    ) {
        // wl_compositor has no events.
    }
}

/// Result type for Wayland surface operations
pub type WaylandSurfaceResult<T> = Result<T, GraphicsBridgeError>;

/// Metadata copied from an [`AndroidSurface`] for presentation.
///
/// The DMA-BUF fd itself is **not** stored here so that the
/// [`AndroidSurface`] remains the single owner of the descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SurfaceMetadata {
    android_surface_id: u64,
    width: u32,
    height: u32,
    format: DrmFormat,
    stride: u32,
    modifier: u64,
}

impl SurfaceMetadata {
    fn from_android(surface: &AndroidSurface) -> Self {
        Self {
            android_surface_id: surface.surface_id,
            width: surface.width,
            height: surface.height,
            format: surface.format,
            stride: surface.stride,
            modifier: surface.modifier,
        }
    }
}

/// A Wayland surface backed by a DMA-BUF buffer.
///
/// Wraps a `wl_surface` and a `wl_buffer` created from a DMA-BUF fd via
/// `zwp_linux_dmabuf_v1` / `zwp_linux_buffer_params_v1`. The surface is tied to
/// an Android application's surface and is destroyed when the application
/// stops. The `wl_buffer` and `wl_surface` are destroyed explicitly; the
/// DMA-BUF fd is closed by the owning [`AndroidSurface`].
pub struct WaylandSurface {
    /// The Wayland surface object
    surface: WlSurface,
    /// The associated DMA-BUF wl_buffer
    wl_buffer: Option<WlBuffer>,
    /// Release flag for the current `wl_buffer`
    current_release: Arc<AtomicBool>,
    /// Replaced buffers that the compositor has not released yet
    retired_buffers: Vec<(WlBuffer, Arc<AtomicBool>)>,
    /// Connection used to flush commits and teardown requests
    connection: Connection,
    /// Buffer metadata copied from the Android surface
    metadata: SurfaceMetadata,
    /// Whether this surface uses DMA-BUF (true) or DRM (false)
    uses_dmabuf: bool,
    /// Guards against double destroy (explicit `destroy` + `Drop`)
    destroyed: bool,
}

impl WaylandSurface {
    /// Create a new Wayland surface backed by a DMA-BUF buffer.
    ///
    /// Requires a live Wayland [`Connection`] (for flush), a
    /// `zwp_linux_dmabuf_v1` global and a [`QueueHandle`] for event dispatch.
    /// The DMA-BUF fd from `android_surface` is used to create a
    /// `zwp_linux_buffer_params_v1`, add the plane, and create a `wl_buffer`.
    ///
    /// The fd is borrowed for the duration of this call; it is not duplicated
    /// and remains owned by `android_surface`.
    pub fn new_dmabuf(
        queue_handle: &QueueHandle<NoWaylandData>,
        connection: &Connection,
        dmabuf_global: &ZwpLinuxDmabufV1,
        surface: WlSurface,
        android_surface: &AndroidSurface,
    ) -> WaylandSurfaceResult<Self> {
        if let Err(error) = validate_surface_inputs(android_surface) {
            // The caller transferred ownership of the wl_surface before the
            // DMA-BUF could be validated. Proxy Drop does not send destroy, so
            // release it explicitly rather than leaking the protocol object.
            surface.destroy();
            let _ = connection.flush();
            return Err(error);
        }

        // Create buffer params object
        let params = dmabuf_global.create_params(queue_handle, NoWaylandData::default());

        // Add the DMA-BUF plane. linux-dmabuf splits the 64-bit modifier into
        // two 32-bit fields.
        let modifier_hi = (android_surface.modifier >> 32) as u32;
        let modifier_lo = (android_surface.modifier & 0xFFFF_FFFF) as u32;

        params.add(
            android_surface.dma_buf_fd(),
            0, // plane_idx
            0, // offset
            android_surface.stride,
            modifier_hi,
            modifier_lo,
        );

        // Create the wl_buffer immediately. Argument order:
        // width, height, format, flags, queue_handle, user_data.
        let release = Arc::new(AtomicBool::new(false));
        let wl_buffer = params.create_immed(
            android_surface.width as i32,
            android_surface.height as i32,
            android_surface.format as u32,
            Flags::empty(),
            queue_handle,
            NoWaylandData::for_buffer(release.clone()),
        );

        // The params object is single-use for create_immed.
        params.destroy();

        // Flush now: the fd-bearing `add`/`create_immed` requests must reach
        // the compositor before the caller's AndroidSurface closes the borrowed
        // DMA-BUF descriptor. If the flush fails, release the protocol objects
        // we just created instead of leaving them in a broken queue.
        if let Err(e) = connection.flush() {
            wl_buffer.destroy();
            surface.destroy();
            let _ = connection.flush();
            return Err(GraphicsBridgeError::WaylandProtocolError(format!(
                "failed to flush DMA-BUF import: {e}"
            )));
        }

        Ok(Self {
            surface,
            wl_buffer: Some(wl_buffer),
            current_release: release,
            retired_buffers: Vec::new(),
            connection: connection.clone(),
            metadata: SurfaceMetadata::from_android(android_surface),
            uses_dmabuf: true,
            destroyed: false,
        })
    }

    /// Submit a new DMA-BUF frame to this surface.
    ///
    /// Creates a fresh `wl_buffer` from the borrowed Android buffer, damages
    /// the full surface, attaches, commits and flushes. The previous
    /// `wl_buffer` is retired and destroyed only after the compositor sends
    /// `wl_buffer.release`; destroying it immediately can leave the compositor
    /// using freed backing storage. Buffer reuse timing remains the
    /// responsibility of the Android producer's fences.
    pub fn submit_dmabuf(
        &mut self,
        queue_handle: &QueueHandle<NoWaylandData>,
        dmabuf_global: &ZwpLinuxDmabufV1,
        android_surface: &AndroidSurface,
    ) -> WaylandSurfaceResult<()> {
        validate_surface_inputs(android_surface)?;
        self.reap_released_buffers();

        let params = dmabuf_global.create_params(queue_handle, NoWaylandData::default());
        params.add(
            android_surface.dma_buf_fd(),
            0,
            0,
            android_surface.stride,
            (android_surface.modifier >> 32) as u32,
            (android_surface.modifier & 0xFFFF_FFFF) as u32,
        );
        let release = Arc::new(AtomicBool::new(false));
        let new_buffer = params.create_immed(
            android_surface.width as i32,
            android_surface.height as i32,
            android_surface.format as u32,
            Flags::empty(),
            queue_handle,
            NoWaylandData::for_buffer(release.clone()),
        );
        params.destroy();

        // Full-surface damage: MAI does not yet composite partial updates from
        // the Android producer, so a conservative full damage is correct.
        self.surface.damage(
            0,
            0,
            android_surface.width as i32,
            android_surface.height as i32,
        );
        self.surface.attach(Some(&new_buffer), 0, 0);
        self.surface.commit();
        if let Err(e) = self.connection.flush() {
            // The new wl_buffer is not stored in `self` yet, so nothing else
            // would destroy it. Release it (and the queued destructor request)
            // before returning; otherwise a failed flush leaks a protocol
            // object for the lifetime of the connection.
            new_buffer.destroy();
            let _ = self.connection.flush();
            return Err(GraphicsBridgeError::WaylandProtocolError(format!(
                "failed to flush Wayland connection after frame commit: {e}"
            )));
        }

        // The commit is on the wire; the old buffer may still be in use until
        // the compositor releases it. Retire it instead of destroying it now.
        let previous_release = std::mem::replace(&mut self.current_release, release);
        if let Some(previous) = self.wl_buffer.replace(new_buffer) {
            self.retired_buffers.push((previous, previous_release));
        }
        self.reap_released_buffers();
        self.metadata = SurfaceMetadata::from_android(android_surface);
        Ok(())
    }

    /// Destroy retired buffers that the compositor has released.
    fn reap_released_buffers(&mut self) {
        let mut index = 0;
        while index < self.retired_buffers.len() {
            if self.retired_buffers[index].1.load(Ordering::Acquire) {
                let (buffer, _) = self.retired_buffers.swap_remove(index);
                buffer.destroy();
            } else {
                index += 1;
            }
        }
    }

    /// Create a new Wayland surface backed by a DRM buffer (wl_drm).
    ///
    /// Fallback for compositors that do not support `zwp_linux_dmabuf_v1`.
    pub fn new_drm(
        _queue_handle: &QueueHandle<NoWaylandData>,
        _drm_global: &(), // Placeholder - wl_drm not yet implemented
        _surface: WlSurface,
        _android_surface: &AndroidSurface,
    ) -> WaylandSurfaceResult<Self> {
        Err(GraphicsBridgeError::ConfigError(
            "wl_drm backend not yet implemented".to_string(),
        ))
    }

    /// Get the underlying Wayland surface.
    pub fn wl_surface(&self) -> &WlSurface {
        &self.surface
    }

    /// Attach the DMA-BUF buffer to the surface and commit.
    ///
    /// Marks the surface ready for display and flushes the connection so the
    /// requests reach the compositor. The buffer must have been created via
    /// [`WaylandSurface::new_dmabuf`].
    pub fn attach_buffer(&self) -> WaylandSurfaceResult<()> {
        let buffer = self.wl_buffer.as_ref().ok_or_else(|| {
            GraphicsBridgeError::ConfigError("No DMA-BUF buffer attached to surface".to_string())
        })?;

        self.surface.attach(Some(buffer), 0, 0);
        self.surface.commit();
        self.connection.flush().map_err(|e| {
            GraphicsBridgeError::WaylandProtocolError(format!(
                "failed to flush Wayland connection after commit: {e}"
            ))
        })?;
        Ok(())
    }

    /// Set a damage region on the surface.
    ///
    /// Damage is double-buffered state; it takes effect on the next commit
    /// performed by [`WaylandSurface::attach_buffer`].
    pub fn set_damage(&self, x: i32, y: i32, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            tracing::warn!(
                x,
                y,
                width,
                height,
                "ignoring non-positive Wayland damage rectangle"
            );
            return;
        }
        self.surface.damage(x, y, width, height);
    }

    /// Android surface ID this Wayland surface was created from.
    pub fn android_surface_id(&self) -> u64 {
        self.metadata.android_surface_id
    }

    /// Buffer dimensions in pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.metadata.width, self.metadata.height)
    }

    /// Buffer DRM format.
    pub fn format(&self) -> DrmFormat {
        self.metadata.format
    }

    /// Buffer stride in bytes.
    pub fn stride(&self) -> u32 {
        self.metadata.stride
    }

    /// Buffer DRM format modifier.
    pub fn modifier(&self) -> u64 {
        self.metadata.modifier
    }

    /// Check if this surface uses DMA-BUF (vs DRM).
    pub fn uses_dmabuf(&self) -> bool {
        self.uses_dmabuf
    }

    /// Explicitly destroy the Wayland resources.
    ///
    /// This is equivalent to dropping the value; it exists for callers that
    /// want the intent to be visible at the teardown site.
    pub fn destroy(mut self) {
        self.destroy_resources();
    }

    fn destroy_resources(&mut self) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;

        // Destroy the surface first so it no longer references any buffer,
        // then release every buffer object we still own. This is safe without
        // waiting for `wl_buffer.release`: the surface that referenced them is
        // gone, and the DMA-BUF fds remain owned and open by the caller until
        // the frame producer drops them.
        self.surface.destroy();
        if let Some(buffer) = self.wl_buffer.take() {
            buffer.destroy();
        }
        for (buffer, _) in self.retired_buffers.drain(..) {
            buffer.destroy();
        }

        if let Err(e) = self.connection.flush() {
            tracing::warn!(%e, "Wayland flush during surface teardown failed");
        }
    }
}

impl Drop for WaylandSurface {
    fn drop(&mut self) {
        self.destroy_resources();
    }
}

/// Create a Wayland surface from an AndroidSurface using the best available
/// DMA-BUF or DRM backend.
///
/// Attempts `zwp_linux_dmabuf_v1` first; `wl_drm` is not implemented.
pub fn create_wayland_surface(
    queue_handle: &QueueHandle<NoWaylandData>,
    connection: &Connection,
    dmabuf_global: Option<&ZwpLinuxDmabufV1>,
    _drm_global: Option<()>, // Placeholder - wl_drm not yet implemented
    surface: WlSurface,
    android_surface: &AndroidSurface,
) -> WaylandSurfaceResult<WaylandSurface> {
    if let Some(dmabuf) = dmabuf_global {
        WaylandSurface::new_dmabuf(queue_handle, connection, dmabuf, surface, android_surface)
    } else {
        Err(GraphicsBridgeError::ConfigError(
            "No Wayland DMA-BUF global available".to_string(),
        ))
    }
}

/// Convert an AndroidSurface to a BufferHandle suitable for GPU consumption.
pub fn android_surface_to_buffer_handle(surface: &AndroidSurface) -> BufferHandle {
    surface.to_buffer_handle()
}

/// Validate the DMA-BUF description before any protocol object is created.
fn validate_surface_inputs(android_surface: &AndroidSurface) -> WaylandSurfaceResult<()> {
    let fd = android_surface.dma_buf_fd();
    if fd < 0 {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "invalid DMA-BUF file descriptor: {fd}"
        )));
    }
    if !is_open_fd(fd) {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "DMA-BUF file descriptor {fd} is not open"
        )));
    }
    if android_surface.width == 0 || android_surface.height == 0 {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "DMA-BUF has zero dimensions ({}x{})",
            android_surface.width, android_surface.height
        )));
    }
    if android_surface.stride == 0 || android_surface.stride < android_surface.width {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "invalid DMA-BUF stride {} for width {}",
            android_surface.stride, android_surface.width
        )));
    }
    if android_surface.modifier == 0 {
        let minimum = android_surface
            .width
            .saturating_mul(android_surface.format.bytes_per_pixel());
        if android_surface.stride < minimum {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "DMA-BUF stride {} is smaller than the minimum {} bytes for {}x{:?}",
                android_surface.stride, minimum, android_surface.width, android_surface.format
            )));
        }
    }
    if !is_valid_drm_format(android_surface.format) {
        return Err(GraphicsBridgeError::FormatNotSupported(format!(
            "unsupported DRM format: {:?}",
            android_surface.format
        )));
    }
    Ok(())
}

/// Returns `true` when `fd` refers to an open file descriptor.
fn is_open_fd(fd: RawFd) -> bool {
    fd >= 0 && unsafe { libc::fcntl(fd, libc::F_GETFD) } != -1
}

/// Validate that a DRM format is one we can reasonably expect to work
/// with DMA-BUF and Wayland compositors.
pub(crate) fn is_valid_drm_format(format: DrmFormat) -> bool {
    matches!(
        format,
        DrmFormat::ARGB8888
            | DrmFormat::XRGB8888
            | DrmFormat::RGB888
            | DrmFormat::RGB565
            | DrmFormat::RGBA8888
            | DrmFormat::BGRA8888
            | DrmFormat::NV12
            | DrmFormat::NV21
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pipe_pair() -> (RawFd, RawFd) {
        let mut fds = [0i32; 2];
        assert_eq!(
            unsafe { libc::pipe(fds.as_mut_ptr()) },
            0,
            "pipe() failed: {}",
            std::io::Error::last_os_error()
        );
        (fds[0], fds[1])
    }

    fn surface_with_fd(fd: RawFd) -> AndroidSurface {
        AndroidSurface::new(
            7,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            fd,
            DrmFormat::XRGB8888,
            640,
            480,
            2560,
            0,
            2000,
        )
    }

    #[test]
    fn test_android_surface_to_buffer_handle_conversion() {
        let surface = AndroidSurface::new(
            7,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            -1,
            DrmFormat::XRGB8888,
            640,
            480,
            2560,
            0,
            2000,
        );

        let handle = android_surface_to_buffer_handle(&surface);
        assert_eq!(handle.id, 7);
        assert_eq!(handle.format, DrmFormat::XRGB8888);
        assert_eq!(handle.size.width, 640);
        assert_eq!(handle.size.height, 480);
        assert_eq!(handle.stride, 2560);
    }

    #[test]
    fn test_is_valid_drm_format() {
        assert!(is_valid_drm_format(DrmFormat::ARGB8888));
        assert!(is_valid_drm_format(DrmFormat::XRGB8888));
        assert!(is_valid_drm_format(DrmFormat::NV12));
        assert!(!is_valid_drm_format(DrmFormat::P010));
        assert!(!is_valid_drm_format(DrmFormat::YUV420));
    }

    #[test]
    fn test_modifier_split() {
        let modifier: u64 = 0x1234_5678_9ABC_DEF0;
        let hi = (modifier >> 32) as u32;
        let lo = (modifier & 0xFFFF_FFFF) as u32;
        assert_eq!(hi, 0x1234_5678);
        assert_eq!(lo, 0x9ABC_DEF0);
        let reconstructed = ((hi as u64) << 32) | (lo as u64);
        assert_eq!(reconstructed, modifier);
    }

    #[test]
    fn validation_rejects_negative_fd() {
        let surface = surface_with_fd(-1);
        let err = validate_surface_inputs(&surface).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));
    }

    #[test]
    fn validation_rejects_closed_fd() {
        let (read_fd, write_fd) = pipe_pair();
        let surface = surface_with_fd(read_fd);
        // Close the descriptor behind AndroidSurface's back to model a stale
        // fd received from another process.
        unsafe {
            libc::close(read_fd);
            libc::close(write_fd);
        }

        let err = validate_surface_inputs(&surface).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));
    }

    #[test]
    fn validation_rejects_bad_geometry() {
        let (read_fd, write_fd) = pipe_pair();
        let surface = AndroidSurface::new(
            1,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            read_fd,
            DrmFormat::XRGB8888,
            0,
            480,
            0,
            0,
            0,
        );
        let err = validate_surface_inputs(&surface).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));
        unsafe {
            libc::close(write_fd);
        }
    }

    #[test]
    fn validation_accepts_valid_description() {
        let (read_fd, write_fd) = pipe_pair();
        let surface = surface_with_fd(read_fd);
        validate_surface_inputs(&surface).expect("valid description must pass");
        unsafe {
            libc::close(write_fd);
        }
    }

    #[test]
    fn validation_rejects_linear_stride_smaller_than_a_pixel() {
        let (read_fd, write_fd) = pipe_pair();
        let surface = AndroidSurface::new(
            1,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            read_fd,
            DrmFormat::XRGB8888,
            640,
            480,
            640, // 1 byte/pixel instead of 4
            0,
            0,
        );
        let err = validate_surface_inputs(&surface).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));
        unsafe {
            libc::close(write_fd);
        }
    }

    #[test]
    fn validation_allows_tiled_modifiers_without_a_linear_stride() {
        let (read_fd, write_fd) = pipe_pair();
        let surface = AndroidSurface::new(
            1,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            read_fd,
            DrmFormat::XRGB8888,
            640,
            480,
            640,
            0x0100_0000_0000_0002,
            0,
        );
        validate_surface_inputs(&surface).expect("tiled modifier is not linear");
        unsafe {
            libc::close(write_fd);
        }
    }

    #[test]
    fn metadata_is_copied_without_owning_the_fd() {
        let (read_fd, write_fd) = pipe_pair();
        let surface = surface_with_fd(read_fd);
        let metadata = SurfaceMetadata::from_android(&surface);
        assert_eq!(metadata.android_surface_id, 7);
        assert_eq!(metadata.width, 640);
        assert_eq!(metadata.height, 480);
        assert_eq!(metadata.stride, 2560);
        assert_eq!(metadata.format, DrmFormat::XRGB8888);

        drop(surface); // closes read_fd

        // Metadata is plain data and remains valid after the fd owner is gone.
        assert_eq!(metadata.width, 640);
        assert_eq!(
            unsafe { libc::fcntl(read_fd, libc::F_GETFD) },
            -1,
            "AndroidSurface must own and close the fd"
        );
        unsafe {
            libc::close(write_fd);
        }
    }

    #[test]
    fn is_open_fd_detects_open_and_closed_descriptors() {
        let (read_fd, write_fd) = pipe_pair();
        assert!(is_open_fd(read_fd));
        assert!(is_open_fd(write_fd));
        unsafe {
            libc::close(read_fd);
        }
        assert!(!is_open_fd(read_fd));
        assert!(!is_open_fd(-1));
        unsafe {
            libc::close(write_fd);
        }
    }
}
