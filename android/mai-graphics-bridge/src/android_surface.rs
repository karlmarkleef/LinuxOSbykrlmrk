//! Android surface integration for MAI Graphics Bridge
//!
//! Provides an abstraction over Android AHardwareBuffer surfaces, converting
//! them to DMA-BUF file descriptors that can be imported into the Linux
//! graphics subsystem (GBM/DRM).
//!
//! On a real Android system, this uses AHardwareBuffer_getNativeHandle()
//! to obtain a DMA-BUF file descriptor from an Android surface buffer.
//! In the WSL2/Linux development environment, this module provides the
//! interface for receiving DMA-BUF fds from the container.

use std::os::fd::RawFd;

use crate::{BufferConfig, BufferHandle, DrmFormat, GraphicsBridgeError};

/// Result type for Android surface operations
pub type AndroidSurfaceResult<T> = Result<T, GraphicsBridgeError>;

/// An Android surface buffer wrapped as a DMA-BUF-capable handle.
///
/// On Android, this wraps an `AHardwareBuffer` and provides the DMA-BUF
/// file descriptor obtained via `AHardwareBuffer_getNativeHandle()`.
/// On Linux (non-Android), this represents a DMA-BUF fd that was received
/// from the Android container.
///
/// The type intentionally does **not** implement `Clone`: it owns a raw file
/// descriptor, and duplicating the owner would allow double-close. Use
/// `to_buffer_handle()` for a non-owning descriptor view.
#[derive(Debug)]
pub struct AndroidSurface {
    /// Android surface identifier (unique within the Android system)
    pub surface_id: u64,
    /// Android package name that owns this surface
    pub package_name: String,
    /// Android activity name that owns this surface
    pub activity_name: String,
    /// DMA-BUF file descriptor for this surface's current buffer
    pub dma_buf_fd: RawFd,
    /// Buffer format
    pub format: DrmFormat,
    /// Buffer dimensions
    pub width: u32,
    pub height: u32,
    /// Buffer stride (bytes per row)
    pub stride: u32,
    /// Buffer modifier (DRM format modifier for tiling/compression)
    pub modifier: u64,
    /// Current buffer timestamp
    pub timestamp: u64,
}

impl AndroidSurface {
    /// Create a new AndroidSurface from a DMA-BUF file descriptor.
    ///
    /// Takes ownership of the fd; it will be closed when the surface is dropped.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        surface_id: u64,
        package_name: String,
        activity_name: String,
        dma_buf_fd: RawFd,
        format: DrmFormat,
        width: u32,
        height: u32,
        stride: u32,
        modifier: u64,
        timestamp: u64,
    ) -> Self {
        Self {
            surface_id,
            package_name,
            activity_name,
            dma_buf_fd,
            format,
            width,
            height,
            stride,
            modifier,
            timestamp,
        }
    }

    /// Get the DMA-BUF file descriptor.
    ///
    /// Returns a borrowed reference to the fd. The fd remains owned by
    /// this AndroidSurface and will be closed when the surface is dropped.
    pub fn dma_buf_fd(&self) -> RawFd {
        self.dma_buf_fd
    }

    /// Get the buffer dimensions.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Get the buffer stride.
    pub fn stride(&self) -> u32 {
        self.stride
    }

    /// Get the buffer modifier.
    pub fn modifier(&self) -> u64 {
        self.modifier
    }

    /// Get the buffer timestamp.
    pub fn timestamp(&self) -> u64 {
        self.timestamp
    }

    /// Convert this AndroidSurface into a BufferConfig suitable for
    /// creating a corresponding GBM buffer on the Linux side.
    pub fn to_buffer_config(&self) -> BufferConfig {
        BufferConfig {
            width: self.width,
            height: self.height,
            format: self.format,
            usage: crate::BufferUsage::SCANOUT | crate::BufferUsage::RENDERING,
            modifier: self.modifier,
            count: 1,
        }
    }

    /// Convert this AndroidSurface into a BufferHandle.
    ///
    /// Wraps the existing DMA-BUF fd as a BufferHandle without creating
    /// a new GBM buffer. The fd remains owned by this AndroidSurface.
    pub fn to_buffer_handle(&self) -> BufferHandle {
        BufferHandle {
            id: self.surface_id,
            fd: self.dma_buf_fd,
            format: self.format,
            size: crate::Size::new(self.width, self.height),
            modifier: self.modifier,
            stride: self.stride,
            offset: 0,
            planes: vec![crate::PlaneInfo {
                fd: self.dma_buf_fd,
                offset: 0,
                stride: self.stride,
            }],
        }
    }
}

impl Drop for AndroidSurface {
    fn drop(&mut self) {
        // Only close descriptors that were actually provided. Negative values
        // are the documented "no buffer" sentinel used by test doubles and by
        // callers that have not received a buffer yet; calling `close(-1)`
        // would clobber `errno` and is never correct.
        if self.dma_buf_fd < 0 {
            return;
        }

        let fd = self.dma_buf_fd;
        if unsafe { libc::close(fd) } != 0 {
            let error = std::io::Error::last_os_error();
            tracing::warn!(fd, %error, "failed to close AndroidSurface DMA-BUF fd");
        }
    }
}

/// Convert an Android surface into a BufferHandle.
///
/// This is the primary entry point for receiving Android frame buffers
/// into the Linux graphics stack. The DMA-BUF fd from the Android surface
/// is wrapped in a BufferHandle that can be used with GBM/DRM operations.
pub fn android_surface_to_buffer_handle(surface: &AndroidSurface) -> BufferHandle {
    surface.to_buffer_handle()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_android_surface_creation() {
        // Create a synthetic surface with a dummy fd (-1 won't actually work
        // for real IO but is fine for testing the wrapper)
        let surface = AndroidSurface::new(
            1,
            "com.example.app".to_string(),
            "MainActivity".to_string(),
            -1, // dummy fd
            DrmFormat::RGBA8888,
            1920,
            1080,
            1920 * 4,
            0,
            0,
        );

        assert_eq!(surface.surface_id, 1);
        assert_eq!(surface.package_name, "com.example.app");
        assert_eq!(surface.activity_name, "MainActivity");
        assert_eq!(surface.format, DrmFormat::RGBA8888);
        assert_eq!(surface.width, 1920);
        assert_eq!(surface.height, 1080);
        assert_eq!(surface.stride, 1920 * 4);
        assert_eq!(surface.modifier, 0);
        assert_eq!(surface.timestamp, 0);
    }

    #[test]
    fn test_android_surface_to_buffer_handle() {
        let surface = AndroidSurface::new(
            42,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            -1,
            DrmFormat::ARGB8888,
            800,
            600,
            3200,
            0,
            1000,
        );

        let handle = surface.to_buffer_handle();
        assert_eq!(handle.id, 42);
        assert_eq!(handle.format, DrmFormat::ARGB8888);
        assert_eq!(handle.size.width, 800);
        assert_eq!(handle.size.height, 600);
        assert_eq!(handle.stride, 3200);
        assert_eq!(handle.modifier, 0);
    }

    #[test]
    fn test_android_surface_to_buffer_config() {
        let surface = AndroidSurface::new(
            1,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            -1,
            DrmFormat::RGBA8888,
            1280,
            720,
            5120,
            0,
            500,
        );

        let config = surface.to_buffer_config();
        assert_eq!(config.width, 1280);
        assert_eq!(config.height, 720);
        assert_eq!(config.format, DrmFormat::RGBA8888);
        assert!(config.usage.contains(crate::BufferUsage::SCANOUT));
        assert!(config.usage.contains(crate::BufferUsage::RENDERING));
        assert_eq!(config.modifier, 0);
        assert_eq!(config.count, 1);
    }

    #[test]
    fn drop_closes_owned_dma_buf_fd() {
        let mut fds = [0i32; 2];
        assert_eq!(
            unsafe { libc::pipe(fds.as_mut_ptr()) },
            0,
            "pipe() failed: {}",
            std::io::Error::last_os_error()
        );

        // Use the read end as a stand-in for a DMA-BUF descriptor. Drop must
        // close exactly this descriptor.
        let surface = AndroidSurface::new(
            9,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            fds[0],
            DrmFormat::ARGB8888,
            64,
            64,
            256,
            0,
            0,
        );
        drop(surface);

        let ret = unsafe { libc::fcntl(fds[0], libc::F_GETFD) };
        assert_eq!(ret, -1, "fd {0} should have been closed", fds[0]);
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::EBADF)
        );

        // The write end is not owned by AndroidSurface and must still be open.
        assert_ne!(unsafe { libc::fcntl(fds[1], libc::F_GETFD) }, -1);
        unsafe {
            libc::close(fds[1]);
        }
    }

    #[test]
    fn negative_fd_drop_is_a_no_op() {
        // Dropping the sentinel must not attempt close(-1) and must not panic.
        let surface = AndroidSurface::new(
            1,
            "com.test.app".to_string(),
            "MainActivity".to_string(),
            -1,
            DrmFormat::ARGB8888,
            16,
            16,
            64,
            0,
            0,
        );
        drop(surface);
    }
}
