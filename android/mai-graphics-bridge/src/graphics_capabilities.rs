//! Graphics capability detection for MAI Graphics Bridge
//!
//! Detects DRM device capabilities, GBM format support, DMA-BUF support,
//! and Wayland protocol support by querying the real DRM/GBM backend.

use std::os::fd::{AsRawFd, RawFd};

use crate::wayland_connection::{DmabufFormat, GlobalList};
use crate::{DrmFormat, GraphicsBridgeError, backend::DrmDeviceHandle};
use tracing::debug;

/// Graphics capabilities detected from the DRM/GBM backend
#[derive(Debug, Clone, Default)]
pub struct GraphicsCapabilities {
    /// DRM device capabilities
    pub drm: DrmCaps,
    /// GBM buffer format support
    pub gbm_formats: GbmFormatCaps,
    /// DMA-BUF import/export support
    pub dmabuf: DmaBufCaps,
    /// Wayland protocol capabilities
    pub wayland: WaylandCaps,
}

/// DRM device capabilities
#[derive(Debug, Clone, Default)]
pub struct DrmCaps {
    pub has_dumb_buffer: bool,
    pub has_prime: bool,
    pub has_atomic: bool,
    pub has_async_page_flip: bool,
    pub driver_name: String,
    pub driver_version: String,
}

impl DrmCaps {
    /// Returns `true` when the DRM driver identifies as NVIDIA's proprietary
    /// driver (`nvidia-drm`).
    ///
    /// This reports what the kernel actually exposes; it is not used to assume
    /// any DMA-BUF format/modifier support.
    pub fn driver_is_nvidia(&self) -> bool {
        self.driver_name.to_ascii_lowercase().contains("nvidia")
    }
}

/// GBM format capabilities
#[derive(Debug, Clone, Default)]
pub struct GbmFormatCaps {
    pub formats: Vec<DrmFormat>,
    pub modifiers: Vec<u64>,
}

/// DMA-BUF capabilities
#[derive(Debug, Clone, Default)]
pub struct DmaBufCaps {
    pub import: bool,
    pub export: bool,
    pub max_fds: u32,
}

/// Wayland protocol capabilities
///
/// `detected` distinguishes "the compositor was queried" from "no query has
/// happened yet". A detected capability with a `false` flag means the
/// compositor explicitly does not advertise that interface; an undetected
/// capability means it is unknown, not unsupported.
#[derive(Debug, Clone, Default)]
pub struct WaylandCaps {
    /// True only after a successful registry discovery roundtrip
    pub detected: bool,
    /// Legacy `wl_drm` interface advertised (not used by MAI)
    pub has_drm: bool,
    /// `zwp_linux_dmabuf_v1` advertised and bound
    pub has_linux_dmabuf: bool,
    /// Bound `zwp_linux_dmabuf_v1` version (`0` when absent)
    pub dmabuf_version: u32,
    /// `wl_compositor` advertised and bound
    pub has_compositor: bool,
    /// Advertised `wl_compositor` version (`0` when absent)
    pub compositor_version: u32,
    /// `wl_shm` advertised
    pub has_shm: bool,
    /// `wl_subcompositor` advertised
    pub has_subcompositor: bool,
    /// DMA-BUF formats/modifiers advertised by the compositor
    pub dmabuf_formats: Vec<DmabufFormat>,
}

impl WaylandCaps {
    /// Derive capabilities from a completed registry discovery.
    ///
    /// Only call this with data obtained from a live registry roundtrip; it
    /// sets `detected = true`.
    pub fn from_globals(
        globals: &GlobalList,
        formats: &[DmabufFormat],
        dmabuf_version: u32,
    ) -> Self {
        let compositor = globals.find("wl_compositor");
        let dmabuf = globals.find("zwp_linux_dmabuf_v1");

        Self {
            detected: true,
            has_drm: globals.has("wl_drm"),
            has_linux_dmabuf: dmabuf.is_some(),
            dmabuf_version: if dmabuf.is_some() { dmabuf_version } else { 0 },
            has_compositor: compositor.is_some(),
            compositor_version: compositor.map(|g| g.version).unwrap_or(0),
            has_shm: globals.has("wl_shm"),
            has_subcompositor: globals.has("wl_subcompositor"),
            dmabuf_formats: formats.to_vec(),
        }
    }

    /// Create a mock capabilities struct for testing.
    ///
    /// This returns a fully populated `WaylandCaps` with all capabilities
    /// set to `true` and dummy format lists, suitable for unit tests that
    /// don't have access to a live Wayland compositor.
    pub fn mock() -> Self {
        Self {
            detected: true,
            has_drm: true,
            has_linux_dmabuf: true,
            dmabuf_version: 4,
            has_compositor: true,
            compositor_version: 5,
            has_shm: true,
            has_subcompositor: true,
            dmabuf_formats: vec![
                DmabufFormat {
                    format: DrmFormat::ARGB8888.to_fourcc(),
                    modifier: 0,
                },
                DmabufFormat {
                    format: DrmFormat::XRGB8888.to_fourcc(),
                    modifier: 0,
                },
            ],
        }
    }
}

/// Graphics capability detector
pub struct GraphicsCapabilitiesDetector {
    drm_fd: Option<std::os::fd::OwnedFd>,
    gbm_device: Option<gbm::Device<DrmDeviceHandle>>,
}

impl GraphicsCapabilitiesDetector {
    /// Create a capability detector from an existing DRM/GBM backend.
    pub fn new(drm_fd: std::os::fd::OwnedFd, gbm_device: gbm::Device<DrmDeviceHandle>) -> Self {
        Self {
            drm_fd: Some(drm_fd),
            gbm_device: Some(gbm_device),
        }
    }

    /// Detect all graphics capabilities by querying the DRM device and GBM device.
    pub fn detect(&self) -> Result<GraphicsCapabilities, GraphicsBridgeError> {
        let drm_caps = self.detect_drm_caps()?;
        let gbm_formats = self.detect_gbm_formats()?;
        let dmabuf = self.detect_dmabuf_caps()?;
        let wayland = self.detect_wayland_caps()?;

        Ok(GraphicsCapabilities {
            drm: drm_caps,
            gbm_formats,
            dmabuf,
            wayland,
        })
    }

    /// Detect DRM device capabilities via ioctl queries.
    fn detect_drm_caps(&self) -> Result<DrmCaps, GraphicsBridgeError> {
        let fd = self.drm_fd.as_ref().ok_or_else(|| {
            GraphicsBridgeError::DrmDeviceNotFound("No DRM fd available".to_string())
        })?;

        // Query DRM capabilities using ioctl DRM_IOCTL_GET_CAP
        let has_dumb_buffer = query_drm_capability(fd.as_raw_fd(), 1)?; // DRM_CAP_DUMB_BUFFER = 1
        let has_prime = query_drm_capability(fd.as_raw_fd(), 2)?; // DRM_CAP_PRIME = 2
        let has_atomic = query_drm_capability(fd.as_raw_fd(), 5)?; // DRM_CAP_ATOMIC = 5
        let has_async_page_flip = query_drm_capability(fd.as_raw_fd(), 6)?; // DRM_CAP_ASYNC_PAGE_FLIP = 6

        let (driver_name, driver_version) = query_driver_info(fd.as_raw_fd());

        debug!(
            "DRM capabilities: driver={} version={} dumb={} prime={} atomic={} async_flip={}",
            driver_name,
            driver_version,
            has_dumb_buffer,
            has_prime,
            has_atomic,
            has_async_page_flip
        );

        Ok(DrmCaps {
            has_dumb_buffer,
            has_prime,
            has_atomic,
            has_async_page_flip,
            driver_name,
            driver_version,
        })
    }

    /// Detect GBM buffer format support.
    fn detect_gbm_formats(&self) -> Result<GbmFormatCaps, GraphicsBridgeError> {
        let gbm_device = self.gbm_device.as_ref().ok_or_else(|| {
            GraphicsBridgeError::ConfigError("No GBM device available".to_string())
        })?;

        let mut formats = Vec::new();

        // Check common DRM formats against GBM
        let drm_formats = [
            (crate::DrmFormat::ARGB8888, drm_fourcc::DrmFourcc::Argb8888),
            (crate::DrmFormat::XRGB8888, drm_fourcc::DrmFourcc::Xrgb8888),
            (crate::DrmFormat::RGB888, drm_fourcc::DrmFourcc::Rgb888),
            (crate::DrmFormat::RGB565, drm_fourcc::DrmFourcc::Rgb565),
            (crate::DrmFormat::RGBA8888, drm_fourcc::DrmFourcc::Abgr8888),
            (crate::DrmFormat::BGRA8888, drm_fourcc::DrmFourcc::Bgra8888),
            (crate::DrmFormat::YUYV, drm_fourcc::DrmFourcc::Yuyv),
            (crate::DrmFormat::NV12, drm_fourcc::DrmFourcc::Nv12),
            (crate::DrmFormat::NV21, drm_fourcc::DrmFourcc::Nv21),
            (crate::DrmFormat::P010, drm_fourcc::DrmFourcc::P010),
        ];

        for (mai_format, drm_fourcc) in drm_formats {
            if gbm_device.is_format_supported(
                drm_fourcc,
                gbm::BufferObjectFlags::SCANOUT | gbm::BufferObjectFlags::RENDERING,
            ) {
                formats.push(mai_format);
            }
        }

        // GBM device supports modifier-aware buffer creation via
        // create_buffer_object_with_modifiers; we report modifiers as
        // unsupported until we can query them at runtime.
        let modifiers: Vec<u64> = Vec::new();

        debug!("GBM formats: {:?}, modifiers: {:?}", formats, modifiers);

        Ok(GbmFormatCaps { formats, modifiers })
    }

    /// Detect DMA-BUF import/export capabilities.
    fn detect_dmabuf_caps(&self) -> Result<DmaBufCaps, GraphicsBridgeError> {
        // DMA-BUF import/export is available if we have a GBM device
        let has_import = self.gbm_device.is_some();
        let has_export = self.gbm_device.is_some();

        Ok(DmaBufCaps {
            import: has_import,
            export: has_export,
            max_fds: 4, // Typical DMA-BUF multi-plane limit
        })
    }

    /// Detect Wayland DRM/DMABUF protocol support.
    ///
    /// Registry discovery requires a live compositor connection and is
    /// performed by [`crate::wayland_connection::WaylandConnection`], not by
    /// this DRM/GBM-only detector. Returning default values keeps
    /// `detected = false`, which callers must interpret as "unknown" rather
    /// than "unsupported". Use
    /// [`crate::GraphicsBridge::wayland_capabilities`] for real results.
    fn detect_wayland_caps(&self) -> Result<WaylandCaps, GraphicsBridgeError> {
        Ok(WaylandCaps::default())
    }
}

/// Query the DRM driver name and version via `DRM_IOCTL_VERSION`.
///
/// Returns `("unknown", "0.0")` when the ioctl is unavailable (for example on
/// the WSL2 paravirtualized render node); callers must treat that as unknown,
/// not as a specific driver.
fn query_driver_info(fd: RawFd) -> (String, String) {
    const DRM_IOCTL_VERSION: libc::c_ulong = 0xc040_6400;

    #[repr(C)]
    struct DrmVersion {
        version_major: libc::c_int,
        version_minor: libc::c_int,
        version_patchlevel: libc::c_int,
        name_len: libc::size_t,
        name: *mut libc::c_char,
        date_len: libc::size_t,
        date: *mut libc::c_char,
        desc_len: libc::size_t,
        desc: *mut libc::c_char,
    }

    fn call(fd: RawFd, version: &mut DrmVersion) -> Result<(), GraphicsBridgeError> {
        let ret = unsafe {
            libc::ioctl(
                fd,
                DRM_IOCTL_VERSION,
                version as *mut DrmVersion as *mut libc::c_void,
            )
        };
        if ret < 0 {
            return Err(GraphicsBridgeError::IpcError(
                std::io::Error::last_os_error(),
            ));
        }
        Ok(())
    }

    // First pass: query required buffer lengths.
    let mut probe = DrmVersion {
        version_major: 0,
        version_minor: 0,
        version_patchlevel: 0,
        name_len: 0,
        name: std::ptr::null_mut(),
        date_len: 0,
        date: std::ptr::null_mut(),
        desc_len: 0,
        desc: std::ptr::null_mut(),
    };
    if let Err(e) = call(fd, &mut probe) {
        debug!(%e, "DRM_IOCTL_VERSION probe failed; driver identity unknown");
        return ("unknown".to_string(), "0.0".to_string());
    }

    let mut name = vec![0u8; probe.name_len.max(1)];
    let mut date = vec![0u8; probe.date_len.max(1)];
    let mut desc = vec![0u8; probe.desc_len.max(1)];
    let mut version = DrmVersion {
        version_major: 0,
        version_minor: 0,
        version_patchlevel: 0,
        name_len: name.len(),
        name: name.as_mut_ptr() as *mut libc::c_char,
        date_len: date.len(),
        date: date.as_mut_ptr() as *mut libc::c_char,
        desc_len: desc.len(),
        desc: desc.as_mut_ptr() as *mut libc::c_char,
    };
    if let Err(e) = call(fd, &mut version) {
        debug!(%e, "DRM_IOCTL_VERSION query failed; driver identity unknown");
        return ("unknown".to_string(), "0.0".to_string());
    }

    let c_string = |buf: &[u8]| -> String {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).into_owned()
    };

    (
        c_string(&name),
        format!(
            "{}.{}.{}",
            version.version_major, version.version_minor, version.version_patchlevel
        ),
    )
}

/// Query a DRM capability using the GET_CAP ioctl.
fn query_drm_capability(fd: RawFd, capability: u32) -> Result<bool, GraphicsBridgeError> {
    // struct drm_get_cap { __u64 capability; __u64 value; }
    #[repr(C)]
    struct DrmGetCap {
        capability: u64,
        value: u64,
    }

    const DRM_IOCTL_GET_CAP: libc::c_ulong = 0xc010_641c;

    let mut cap = DrmGetCap {
        capability: capability as u64,
        value: 0,
    };
    let ret = unsafe {
        libc::ioctl(
            fd,
            DRM_IOCTL_GET_CAP,
            &mut cap as *mut DrmGetCap as *mut libc::c_void,
        )
    };

    if ret < 0 {
        let err = std::io::Error::last_os_error();
        return Err(GraphicsBridgeError::IpcError(err));
    }

    Ok(cap.value != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_graphics_capabilities_default() {
        let caps = GraphicsCapabilities::default();
        assert!(!caps.drm.has_dumb_buffer);
        assert!(!caps.drm.has_prime);
        assert!(!caps.drm.has_atomic);
        assert!(!caps.drm.has_async_page_flip);
        assert_eq!(caps.drm.driver_name, "");
        assert_eq!(caps.drm.driver_version, "");
        assert!(caps.gbm_formats.formats.is_empty());
        assert!(caps.gbm_formats.modifiers.is_empty());
        assert!(!caps.dmabuf.import);
        assert!(!caps.dmabuf.export);
        assert_eq!(caps.dmabuf.max_fds, 0);
        assert!(!caps.wayland.has_drm);
        assert!(!caps.wayland.has_linux_dmabuf);
        assert_eq!(caps.wayland.dmabuf_version, 0);
        assert!(!caps.wayland.detected);
        assert!(!caps.wayland.has_compositor);
        assert_eq!(caps.wayland.compositor_version, 0);
        assert!(!caps.wayland.has_shm);
        assert!(!caps.wayland.has_subcompositor);
        assert!(caps.wayland.dmabuf_formats.is_empty());
    }

    #[test]
    fn wayland_caps_from_globals_reports_detected_capabilities() {
        let mut globals = GlobalList::default();
        globals.insert(crate::wayland_connection::GlobalInfo {
            name: 1,
            interface: "wl_compositor".to_string(),
            version: 6,
        });
        globals.insert(crate::wayland_connection::GlobalInfo {
            name: 2,
            interface: "wl_shm".to_string(),
            version: 1,
        });
        globals.insert(crate::wayland_connection::GlobalInfo {
            name: 3,
            interface: "zwp_linux_dmabuf_v1".to_string(),
            version: 3,
        });

        let formats = [
            DmabufFormat {
                format: 0x3432_5241, // ARGB8888
                modifier: 0,
            },
            DmabufFormat {
                format: 0x3432_5241,
                modifier: 0x0100_0000_0000_0002,
            },
        ];

        let caps = WaylandCaps::from_globals(&globals, &formats, 3);
        assert!(caps.detected);
        assert!(caps.has_compositor);
        assert_eq!(caps.compositor_version, 6);
        assert!(caps.has_linux_dmabuf);
        assert_eq!(caps.dmabuf_version, 3);
        assert!(caps.has_shm);
        assert!(!caps.has_subcompositor);
        assert!(!caps.has_drm);
        assert_eq!(caps.dmabuf_formats.len(), 2);
    }

    #[test]
    fn wayland_caps_from_empty_globals_is_detected_but_unsupported() {
        let caps = WaylandCaps::from_globals(&GlobalList::default(), &[], 0);
        assert!(caps.detected);
        assert!(!caps.has_compositor);
        assert!(!caps.has_linux_dmabuf);
        assert!(!caps.has_shm);
        assert_eq!(caps.dmabuf_version, 0);
    }

    #[test]
    fn drm_caps_detects_nvidia_driver_name() {
        let nvidia = DrmCaps {
            driver_name: "nvidia-drm".to_string(),
            ..DrmCaps::default()
        };
        assert!(nvidia.driver_is_nvidia());

        let amdgpu = DrmCaps {
            driver_name: "amdgpu".to_string(),
            ..DrmCaps::default()
        };
        assert!(!amdgpu.driver_is_nvidia());

        let unknown = DrmCaps::default();
        assert!(!unknown.driver_is_nvidia());
    }

    #[test]
    fn test_graphics_capabilities_debug() {
        let caps = GraphicsCapabilities::default();
        let debug_str = format!("{:?}", caps);
        assert!(debug_str.contains("GraphicsCapabilities"));
        assert!(debug_str.contains("DrmCaps"));
        assert!(debug_str.contains("GbmFormatCaps"));
        assert!(debug_str.contains("DmaBufCaps"));
        assert!(debug_str.contains("WaylandCaps"));
    }
}
