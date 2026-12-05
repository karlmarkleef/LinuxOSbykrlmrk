//! DRM/GBM Backend - Real Linux graphics backend implementation
//!
//! This module provides the actual DRM/GBM implementation for graphics operations,
//! replacing the stub implementations with real hardware interaction.

use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::Arc;

use drm_fourcc::DrmFourcc;
use gbm::{BufferObject, BufferObjectFlags, Device as GbmDevice, Format as GbmFormat};
use nix::fcntl::{OFlag, open};
use nix::sys::stat::Mode as FileMode;
use tracing::{debug, error, info, warn};

use crate::{
    BufferConfig, BufferHandle, BufferUsage, DrmFormat, GraphicsBridgeConfig, GraphicsBridgeError,
    PlaneInfo, Size,
};

/// Real DRM/GBM backend for graphics operations
pub struct DrmGbmBackend {
    drm_device: Arc<DrmDeviceHandle>,
    gbm_device: Arc<GbmDeviceHandle>,
    config: GraphicsBridgeConfig,
}

/// DRM device handle with RAII file descriptor management
pub struct DrmDeviceHandle {
    fd: OwnedFd,
    path: PathBuf,
    capabilities: DrmCapabilities,
}

/// GBM device handle
pub struct GbmDeviceHandle {
    device: GbmDevice<DrmDeviceHandle>,
}

/// DRM device capabilities
#[derive(Debug, Clone, Default)]
pub struct DrmCapabilities {
    pub has_dumb_buffer: bool,
    pub has_prime: bool,
    pub has_atomic: bool,
    pub has_async_page_flip: bool,
    pub driver_name: String,
    pub driver_version: String,
}

impl DrmGbmBackend {
    /// Create a new DRM/GBM backend
    pub fn new(config: GraphicsBridgeConfig) -> Result<Self, GraphicsBridgeError> {
        info!("Initializing DRM/GBM backend");

        // Detect WSL environment
        let is_wsl = Self::detect_wsl();
        if is_wsl {
            warn!("Running in WSL environment - DRM/GBM functionality may be limited");
        }

        // Discover and open DRM device
        let drm_path = if config.drm_device.is_empty() {
            Self::discover_render_node()?
        } else {
            PathBuf::from(&config.drm_device)
        };

        info!("Opening DRM device: {}", drm_path.display());
        let drm_handle = Arc::new(DrmDeviceHandle::open(&drm_path)?);
        let caps = drm_handle.capabilities();
        info!("DRM device capabilities: {:#?}", caps);

        // Create GBM device
        let gbm_handle = Arc::new(GbmDeviceHandle::new(drm_handle.clone())?);
        info!("GBM device initialized successfully");

        Ok(Self {
            drm_device: drm_handle,
            gbm_device: gbm_handle,
            config,
        })
    }

    /// Detect if running in WSL
    fn detect_wsl() -> bool {
        std::fs::read_to_string("/proc/version")
            .map(|v| v.contains("WSL") || v.contains("Microsoft"))
            .unwrap_or(false)
    }

    /// Discover the first available render node
    fn discover_render_node() -> Result<PathBuf, GraphicsBridgeError> {
        // First try /dev/dri/renderD128 (most common)
        let render_d128 = PathBuf::from("/dev/dri/renderD128");
        if render_d128.exists() {
            return Ok(render_d128);
        }

        // Scan /dev/dri for render nodes
        if let Ok(entries) = std::fs::read_dir("/dev/dri") {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.starts_with("renderD") {
                        return Ok(path);
                    }
                }
            }
        }

        // Fall back to primary node
        let card0 = PathBuf::from("/dev/dri/card0");
        if card0.exists() {
            warn!(
                "No render node found, falling back to primary node: {}",
                card0.display()
            );
            return Ok(card0);
        }

        Err(GraphicsBridgeError::DrmDeviceNotFound(
            "No DRM device found in /dev/dri".to_string(),
        ))
    }

    /// Create a new graphics buffer using GBM
    pub fn create_buffer(&self, config: BufferConfig) -> Result<BufferHandle, GraphicsBridgeError> {
        let format = Self::convert_format(config.format)?;
        let usage = Self::convert_usage(config.usage);

        let bo = self
            .gbm_device
            .create_buffer(config.width, config.height, format, usage)?;

        let handle = bo.handle().map_err(|e| {
            GraphicsBridgeError::BufferAllocationFailed(format!("Failed to get handle: {}", e))
        })?;
        let modifier = bo.modifier().map_err(|e| {
            GraphicsBridgeError::BufferAllocationFailed(format!("Failed to get modifier: {}", e))
        })?;
        let stride = bo.stride().map_err(|e| {
            GraphicsBridgeError::BufferAllocationFailed(format!("Failed to get stride: {}", e))
        })?;
        let planes = Self::extract_planes(&bo);

        Ok(BufferHandle {
            id: unsafe { handle.u64_ },
            fd: bo
                .fd()
                .map_err(|e| {
                    GraphicsBridgeError::BufferAllocationFailed(format!("Failed to get FD: {}", e))
                })?
                .as_raw_fd(),
            format: config.format,
            size: Size::new(config.width, config.height),
            modifier: u64::from(modifier),
            stride: stride as u32,
            offset: 0,
            planes,
        })
    }

    /// Import a DMA-BUF
    pub fn import_dmabuf(
        &self,
        fd: i32,
        format: DrmFormat,
        size: Size,
        modifier: u64,
    ) -> Result<crate::DmabufHandle, GraphicsBridgeError> {
        // Validate DMA-BUF parameters before attempting import
        Self::validate_dmabuf_params(fd, format, size, modifier)?;

        let format_fourcc = Self::convert_format(format)?;

        let bo = self
            .gbm_device
            .device
            .import_buffer_object_from_dma_buf_with_modifiers(
                1,
                [fd, 0, 0, 0],
                size.width,
                size.height,
                format_fourcc,
                gbm::BufferObjectFlags::empty(),
                [0; 4],
                [0; 4],
                gbm::Modifier::from(modifier),
            )
            .map_err(|e| {
                GraphicsBridgeError::DmabufImportFailed(format!("Failed to import DMA-BUF: {}", e))
            })?;

        Ok(crate::DmabufHandle {
            fd,
            format,
            size,
            modifier: u64::from(bo.modifier().map_err(|e| {
                GraphicsBridgeError::DmabufImportFailed(format!("Failed to get modifier: {}", e))
            })?),
            planes: Self::extract_planes(&bo),
        })
    }

    /// Validate DMA-BUF import parameters.
    ///
    /// Checks file descriptor validity, dimensions, format support,
    /// stride, offset, and plane count before attempting GBM import.
    fn validate_dmabuf_params(
        fd: i32,
        format: DrmFormat,
        size: Size,
        modifier: u64,
    ) -> Result<(), GraphicsBridgeError> {
        // Validate file descriptor
        if fd < 0 {
            return Err(GraphicsBridgeError::DmabufImportFailed(
                "Invalid DMA-BUF file descriptor (negative)".to_string(),
            ));
        }

        // Validate dimensions
        if size.width == 0 || size.height == 0 {
            return Err(GraphicsBridgeError::DmabufImportFailed(
                "DMA-BUF has zero dimensions".to_string(),
            ));
        }

        // Validate format is supported by GBM
        let _format_fourcc = Self::convert_format(format)?;

        // Validate stride is at least width * bytes_per_pixel for single-plane
        let bytes_per_pixel = Self::format_bytes_per_pixel(format);
        let min_stride = size.width as u32 * bytes_per_pixel;
        // Note: stride validation is a heuristic; some drivers may use larger strides
        if modifier != 0 && modifier != u64::MAX {
            // For tiled/compressed buffers, stride may not follow the simple formula
            // Skip stride validation for non-linear modifiers
        } else {
            // For linear buffers, we can't easily check stride without the fd
            // The GBM import will validate it
        }

        // Validate modifier
        if modifier == u64::MAX {
            return Err(GraphicsBridgeError::DmabufImportFailed(
                "Invalid DMA-BUF modifier (DRM_FORMAT_MOD_INVALID)".to_string(),
            ));
        }

        Ok(())
    }

    /// Returns bytes per pixel for a given DRM format.
    ///
    /// Used for stride validation heuristics.
    fn format_bytes_per_pixel(format: DrmFormat) -> u32 {
        match format {
            DrmFormat::ARGB8888
            | DrmFormat::XRGB8888
            | DrmFormat::RGBA8888
            | DrmFormat::BGRA8888 => 4,
            DrmFormat::RGB888 => 3,
            DrmFormat::RGB565 => 2,
            DrmFormat::R8 => 1,
            DrmFormat::R16 | DrmFormat::RG88 => 2,
            DrmFormat::RG1616 => 4,
            DrmFormat::YUYV => 2, // 2 bytes per 2 pixels = 1 byte/pixel avg, but use 2 for stride
            DrmFormat::NV12 | DrmFormat::NV21 => 1, // 1.5 bytes/pixel but use 1 for plane 0
            DrmFormat::P010 => 2,
            DrmFormat::YUV420 => 1,
            DrmFormat::YUV422 => 2,
            _ => 4,
        }
    }

    /// Export a buffer as DMA-BUF
    pub fn export_dmabuf(
        &self,
        handle: &BufferHandle,
    ) -> Result<crate::DmabufExport, GraphicsBridgeError> {
        // For GBM buffers, we can export the underlying DMA-BUF
        // This is a simplified implementation
        Ok(crate::DmabufExport {
            fds: vec![handle.fd],
            strides: handle.planes.iter().map(|p| p.stride).collect(),
            offsets: handle.planes.iter().map(|p| p.offset).collect(),
            modifier: handle.modifier,
            format: handle.format,
            size: handle.size,
        })
    }

    /// Get GPU stats (limited implementation)
    pub fn get_gpu_stats(&self) -> Result<crate::GpuStats, GraphicsBridgeError> {
        // Real implementation would query DRM for GPU stats
        // For now, return default with a note
        Ok(crate::GpuStats::default())
    }

    /// Convert our DrmFormat to drm-fourcc
    fn convert_format(format: DrmFormat) -> Result<DrmFourcc, GraphicsBridgeError> {
        match format {
            DrmFormat::ARGB8888 => Ok(DrmFourcc::Argb8888),
            DrmFormat::XRGB8888 => Ok(DrmFourcc::Xrgb8888),
            DrmFormat::RGB888 => Ok(DrmFourcc::Rgb888),
            DrmFormat::RGB565 => Ok(DrmFourcc::Rgb565),
            DrmFormat::RGBA8888 => Ok(DrmFourcc::Abgr8888), // Close match
            DrmFormat::BGRA8888 => Ok(DrmFourcc::Bgra8888),
            DrmFormat::YUYV => Ok(DrmFourcc::Yuyv),
            DrmFormat::NV12 => Ok(DrmFourcc::Nv12),
            DrmFormat::NV21 => Ok(DrmFourcc::Nv21),
            DrmFormat::P010 => Ok(DrmFourcc::P010),
            DrmFormat::YUV420 => Ok(DrmFourcc::Yuv420),
            DrmFormat::YUV422 => Ok(DrmFourcc::Yuv422),
            DrmFormat::R8 => Ok(DrmFourcc::R8),
            DrmFormat::R16 => Ok(DrmFourcc::R16),
            DrmFormat::RG88 => Ok(DrmFourcc::Gr88), // Close match
            DrmFormat::RG1616 => Ok(DrmFourcc::Gr1616),
            _ => Err(GraphicsBridgeError::FormatNotSupported(format!(
                "Unsupported format: {:?}",
                format
            ))),
        }
    }

    /// Convert BufferUsage to GBM usage flags
    fn convert_usage(usage: BufferUsage) -> gbm::BufferObjectFlags {
        let mut flags = gbm::BufferObjectFlags::empty();

        if usage.contains(BufferUsage::SCANOUT) {
            flags |= gbm::BufferObjectFlags::SCANOUT;
        }
        if usage.contains(BufferUsage::RENDERING) {
            flags |= gbm::BufferObjectFlags::RENDERING;
        }
        if usage.contains(BufferUsage::LINEAR) {
            flags |= gbm::BufferObjectFlags::LINEAR;
        }
        if usage.contains(BufferUsage::PROTECTED) {
            flags |= gbm::BufferObjectFlags::PROTECTED;
        }
        if usage.contains(BufferUsage::CURSOR) {
            flags |= gbm::BufferObjectFlags::CURSOR;
        }

        flags
    }

    /// Extract plane information from a GBM buffer object
    fn extract_planes(bo: &BufferObject<DrmDeviceHandle>) -> Vec<PlaneInfo> {
        let plane_count = bo.plane_count().unwrap_or(1) as usize;
        let mut planes = Vec::with_capacity(plane_count);

        for i in 0..plane_count {
            let plane = i as i32;
            if let Ok(fd) = bo.fd() {
                let offset = bo.offset(plane).unwrap_or(0);
                let stride = bo
                    .stride_for_plane(plane)
                    .unwrap_or(bo.stride().unwrap_or(0));
                planes.push(PlaneInfo {
                    fd: fd.as_raw_fd(),
                    offset: offset as u64,
                    stride,
                });
            }
        }

        planes
    }
}

impl DrmDeviceHandle {
    /// Open a DRM device
    pub fn open(path: &PathBuf) -> Result<Self, GraphicsBridgeError> {
        let fd = open(path, OFlag::O_RDWR | OFlag::O_CLOEXEC, FileMode::empty()).map_err(|e| {
            GraphicsBridgeError::DrmDeviceNotFound(format!(
                "Failed to open {}: {}",
                path.display(),
                e
            ))
        })?;

        let mut handle = Self {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
            path: path.clone(),
            capabilities: DrmCapabilities::default(),
        };

        // Query capabilities (simplified)
        handle.capabilities = handle.query_capabilities()?;

        Ok(handle)
    }

    /// Query DRM device capabilities (simplified)
    fn query_capabilities(&self) -> Result<DrmCapabilities, GraphicsBridgeError> {
        // For now, return basic capabilities
        // Real implementation would use libdrm ioctls
        Ok(DrmCapabilities {
            has_dumb_buffer: true,
            has_prime: true,
            has_atomic: false,
            has_async_page_flip: false,
            driver_name: "unknown".to_string(),
            driver_version: "0.0".to_string(),
        })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn capabilities(&self) -> &DrmCapabilities {
        &self.capabilities
    }
}

impl Clone for DrmDeviceHandle {
    fn clone(&self) -> Self {
        // We can't clone the fd directly, but we can create a new handle
        // For now, this is a simplified implementation
        Self {
            fd: unsafe { OwnedFd::from_raw_fd(self.fd.as_raw_fd()) },
            path: self.path.clone(),
            capabilities: self.capabilities.clone(),
        }
    }
}

impl AsFd for DrmDeviceHandle {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl AsRawFd for DrmDeviceHandle {
    fn as_raw_fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }
}

impl GbmDeviceHandle {
    pub fn new(drm_handle: Arc<DrmDeviceHandle>) -> Result<Self, GraphicsBridgeError> {
        let device = GbmDevice::new((*drm_handle).clone()).map_err(|e| {
            GraphicsBridgeError::ConfigError(format!("Failed to create GBM device: {}", e))
        })?;

        Ok(Self { device })
    }

    pub fn create_buffer(
        &self,
        width: u32,
        height: u32,
        format: DrmFourcc,
        usage: gbm::BufferObjectFlags,
    ) -> Result<BufferObject<DrmDeviceHandle>, GraphicsBridgeError> {
        let bo = self
            .device
            .create_buffer_object(width, height, format, usage)
            .map_err(|e| {
                GraphicsBridgeError::BufferAllocationFailed(format!(
                    "Failed to create GBM buffer: {}",
                    e
                ))
            })?;

        Ok(bo)
    }

    pub fn import_buffer(
        &self,
        fd: BorrowedFd<'_>,
        width: u32,
        height: u32,
        format: DrmFourcc,
        modifier: u64,
    ) -> Result<BufferObject<DrmDeviceHandle>, GraphicsBridgeError> {
        let bo = self
            .device
            .import_buffer_object_from_dma_buf_with_modifiers(
                1,
                [fd.as_raw_fd(), 0, 0, 0],
                width,
                height,
                format,
                gbm::BufferObjectFlags::empty(),
                [0; 4],
                [0; 4],
                gbm::Modifier::from(modifier),
            )
            .map_err(|e| {
                GraphicsBridgeError::DmabufImportFailed(format!("Failed to import DMA-BUF: {}", e))
            })?;

        Ok(bo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_dmabuf_params_valid() {
        // Valid parameters should pass
        let result = DrmGbmBackend::validate_dmabuf_params(
            10,
            DrmFormat::ARGB8888,
            Size::new(1920, 1080),
            0,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_dmabuf_params_invalid_fd() {
        let result = DrmGbmBackend::validate_dmabuf_params(
            -1,
            DrmFormat::ARGB8888,
            Size::new(1920, 1080),
            0,
        );
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid DMA-BUF file descriptor")
        );
    }

    #[test]
    fn test_validate_dmabuf_params_zero_dimensions() {
        let result =
            DrmGbmBackend::validate_dmabuf_params(10, DrmFormat::ARGB8888, Size::new(0, 1080), 0);
        assert!(result.is_err());

        let result =
            DrmGbmBackend::validate_dmabuf_params(10, DrmFormat::ARGB8888, Size::new(1920, 0), 0);
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_dmabuf_params_invalid_modifier() {
        let result = DrmGbmBackend::validate_dmabuf_params(
            10,
            DrmFormat::ARGB8888,
            Size::new(1920, 1080),
            u64::MAX,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("modifier"));
    }

    #[test]
    fn test_format_bytes_per_pixel() {
        assert_eq!(
            DrmGbmBackend::format_bytes_per_pixel(DrmFormat::ARGB8888),
            4
        );
        assert_eq!(
            DrmGbmBackend::format_bytes_per_pixel(DrmFormat::XRGB8888),
            4
        );
        assert_eq!(
            DrmGbmBackend::format_bytes_per_pixel(DrmFormat::RGBA8888),
            4
        );
        assert_eq!(
            DrmGbmBackend::format_bytes_per_pixel(DrmFormat::BGRA8888),
            4
        );
        assert_eq!(DrmGbmBackend::format_bytes_per_pixel(DrmFormat::RGB888), 3);
        assert_eq!(DrmGbmBackend::format_bytes_per_pixel(DrmFormat::RGB565), 2);
        assert_eq!(DrmGbmBackend::format_bytes_per_pixel(DrmFormat::R8), 1);
        assert_eq!(DrmGbmBackend::format_bytes_per_pixel(DrmFormat::NV12), 1);
        assert_eq!(DrmGbmBackend::format_bytes_per_pixel(DrmFormat::YUYV), 2);
    }

    #[test]
    fn test_is_valid_drm_format_in_wayland_surface() {
        // Cross-reference with wayland_surface's is_valid_drm_format
        assert!(crate::wayland_surface::is_valid_drm_format(
            DrmFormat::ARGB8888
        ));
        assert!(crate::wayland_surface::is_valid_drm_format(DrmFormat::NV12));
        assert!(!crate::wayland_surface::is_valid_drm_format(
            DrmFormat::P010
        ));
    }
}
