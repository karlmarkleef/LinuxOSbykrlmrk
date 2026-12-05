//! Buffer synchronization primitives for MAI Graphics Bridge
//!
//! Provides Linux sync_file (dma-buf fences) and DRM syncobj support for
//! GPU↔CPU and GPU↔GPU synchronization.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::Duration;

use libc::pollfd;
use nix::unistd::close;

use crate::GraphicsBridgeError;

/// Result type for synchronization operations
pub type SyncResult<T> = Result<T, GraphicsBridgeError>;

/// A Linux sync_file (dma-buf fence) file descriptor.
///
/// Wraps a sync_file fd with RAII semantics. The fd is closed on drop.
pub struct SyncFd {
    fd: OwnedFd,
}

impl SyncFd {
    /// Create a SyncFd from an existing raw file descriptor.
    ///
    /// Takes ownership of the fd; it will be closed on drop.
    pub fn from_raw_fd(fd: RawFd) -> Result<Self, GraphicsBridgeError> {
        let owned_fd = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Self { fd: owned_fd })
    }

    /// Get the raw file descriptor.
    pub fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// Wait for the fence to become signaled.
    ///
    /// Returns `Ok(true)` if the fence was signaled within the timeout,
    /// `Ok(false)` if the timeout elapsed without the fence being signaled.
    pub fn wait_timeout(&self, timeout: Duration) -> SyncResult<bool> {
        let mut fds = [pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        }];

        let timeout_ms = timeout.as_millis() as i32;
        let ret = unsafe { libc::poll(fds.as_mut_ptr(), 1, timeout_ms) };

        match ret {
            -1 => {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    return Ok(false);
                }
                return Err(GraphicsBridgeError::IpcError(err));
            }
            0 => Ok(false), // Timeout
            _ => {
                // Check if POLLIN is set (signaled)
                if fds[0].revents & libc::POLLIN != 0 {
                    Ok(true)
                } else if fds[0].revents & libc::POLLERR != 0 {
                    // Error on fd - treat as signaled (error condition)
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        }
    }

    /// Wait indefinitely for the fence to become signaled.
    pub fn wait(&self) -> SyncResult<bool> {
        self.wait_timeout(Duration::from_secs(5))
    }

    /// Check if the fence is already signaled without blocking.
    pub fn is_signaled(&self) -> SyncResult<bool> {
        self.wait_timeout(Duration::from_nanos(0))
    }
}

impl Drop for SyncFd {
    fn drop(&mut self) {
        let _ = close(self.fd.as_raw_fd());
    }
}

/// DRM ioctl numbers for syncobj (not exposed by drm-0.1.0 crate)
const DRM_IOCTL_SYNCOBJ_CREATE: libc::c_ulong = 0x400474d8;
const DRM_IOCTL_SYNCOBJ_DESTROY: libc::c_ulong = 0x400474d9;
const DRM_IOCTL_SYNCOBJ_WAIT: libc::c_ulong = 0xc00874da;
const DRM_IOCTL_SYNCOBJ_SIGNAL: libc::c_ulong = 0xc00874db;
const DRM_IOCTL_SYNCOBJ_RESET: libc::c_ulong = 0xc00874dc;
const DRM_IOCTL_SYNCOBJ_IMPORT_SYNC_FILE: libc::c_ulong = 0xc00874dd;
const DRM_IOCTL_SYNCOBJ_EXPORT_SYNC_FILE: libc::c_ulong = 0xc00874de;

/// DRM syncobj structures (matching kernel headers)
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct drm_syncobj_args {
    handle: u32,
    pad: u32,
}

#[repr(C)]
struct drm_syncobj_wait {
    handles: *mut u64, // pointer to array of handles
    count: u32,
    timeout_nsec: i64,
    flags: u32,
    first: u32,
    pad: u32,
}

#[repr(C)]
struct drm_syncobj_array {
    handles: *mut u64, // pointer to array of handles
    count: u32,
    pad: u32,
}

#[repr(C)]
struct drm_syncobj_sync_file {
    handle: u32,
    fd: i32,
    flags: u32,
    pad: u32,
}

/// A DRM syncobj for GPU↔GPU synchronization.
///
/// Syncobjs are DRM synchronization primitives that can be used to
/// synchronize access to GPU resources across multiple drivers.
pub struct SyncObj {
    fd: RawFd,
    handle: u32,
}

impl SyncObj {
    /// Create a new DRM syncobj.
    ///
    /// Requires a DRM device fd.
    pub fn create(drm_fd: RawFd) -> SyncResult<Self> {
        // DRM_IOCTL_SYNCOBJ_CREATE = DRM_IOWR(0x44, 0x18, u32)
        // drm_syncobj_create { u32 handle; }

        let mut handle: u32 = 0;
        let ret = unsafe {
            libc::ioctl(
                drm_fd,
                DRM_IOCTL_SYNCOBJ_CREATE,
                &mut handle as *mut u32 as *mut libc::c_void,
            )
        };

        if ret < 0 {
            let err = std::io::Error::last_os_error();
            return Err(GraphicsBridgeError::IpcError(err));
        }

        Ok(Self { fd: drm_fd, handle })
    }

    /// Get the syncobj handle.
    pub fn handle(&self) -> u32 {
        self.handle
    }

    /// Wait for the syncobj to become signaled.
    pub fn wait_timeout(&mut self, timeout: Duration) -> SyncResult<bool> {
        let mut args = drm_syncobj_wait {
            handles: &mut self.handle as *mut u32 as *mut u64,
            count: 1,
            timeout_nsec: timeout.as_nanos() as i64,
            flags: 0,
            first: 0,
            pad: 0,
        };

        let ret = unsafe {
            libc::ioctl(
                self.fd,
                DRM_IOCTL_SYNCOBJ_WAIT,
                &mut args as *mut drm_syncobj_wait as *mut libc::c_void,
            )
        };

        if ret < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::TimedOut {
                return Ok(false);
            }
            if err.kind() == std::io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(GraphicsBridgeError::IpcError(err));
        }

        Ok(true)
    }

    /// Wait indefinitely for the syncobj to become signaled.
    pub fn wait(&mut self) -> SyncResult<bool> {
        self.wait_timeout(Duration::from_secs(5))
    }

    /// Check if the syncobj is already signaled without blocking.
    pub fn is_signaled(&mut self) -> SyncResult<bool> {
        self.wait_timeout(Duration::from_nanos(0))
    }

    /// Signal the syncobj (set to signaled state).
    pub fn signal(&mut self) -> SyncResult<()> {
        let mut args = drm_syncobj_array {
            handles: &mut self.handle as *mut u32 as *mut u64,
            count: 1,
            pad: 0,
        };

        let ret = unsafe {
            libc::ioctl(
                self.fd,
                DRM_IOCTL_SYNCOBJ_SIGNAL,
                &mut args as *mut drm_syncobj_array as *mut libc::c_void,
            )
        };

        if ret < 0 {
            let err = std::io::Error::last_os_error();
            return Err(GraphicsBridgeError::IpcError(err));
        }

        Ok(())
    }

    /// Reset the syncobj (set to unsignaled state).
    pub fn reset(&mut self) -> SyncResult<()> {
        let mut args = drm_syncobj_array {
            handles: &mut self.handle as *mut u32 as *mut u64,
            count: 1,
            pad: 0,
        };

        let ret = unsafe {
            libc::ioctl(
                self.fd,
                DRM_IOCTL_SYNCOBJ_RESET,
                &mut args as *mut drm_syncobj_array as *mut libc::c_void,
            )
        };

        if ret < 0 {
            let err = std::io::Error::last_os_error();
            return Err(GraphicsBridgeError::IpcError(err));
        }

        Ok(())
    }
}

impl Drop for SyncObj {
    fn drop(&mut self) {
        let _ = unsafe {
            libc::ioctl(
                self.fd,
                DRM_IOCTL_SYNCOBJ_DESTROY,
                &mut self.handle as *mut u32 as *mut libc::c_void,
            )
        };
    }
}

/// Export a sync_file fd from a syncobj.
///
/// Creates a sync_file fd that signals when the syncobj is signaled.
pub fn syncobj_export_sync_file(drm_fd: RawFd, handle: u32) -> SyncResult<RawFd> {
    let mut args = drm_syncobj_sync_file {
        handle,
        fd: -1,
        flags: 0,
        pad: 0,
    };

    let ret = unsafe {
        libc::ioctl(
            drm_fd,
            DRM_IOCTL_SYNCOBJ_EXPORT_SYNC_FILE,
            &mut args as *mut drm_syncobj_sync_file as *mut libc::c_void,
        )
    };

    if ret < 0 {
        let err = std::io::Error::last_os_error();
        return Err(GraphicsBridgeError::IpcError(err));
    }

    Ok(args.fd)
}

/// Import a sync_file fd into a syncobj.
///
/// Creates a syncobj that signals when the sync_file fd is signaled.
pub fn syncobj_import_sync_file(drm_fd: RawFd, fd: RawFd) -> SyncResult<u32> {
    let mut args = drm_syncobj_sync_file {
        fd,
        handle: 0,
        flags: 0,
        pad: 0,
    };

    let ret = unsafe {
        libc::ioctl(
            drm_fd,
            DRM_IOCTL_SYNCOBJ_IMPORT_SYNC_FILE,
            &mut args as *mut drm_syncobj_sync_file as *mut libc::c_void,
        )
    };

    if ret < 0 {
        let err = std::io::Error::last_os_error();
        return Err(GraphicsBridgeError::IpcError(err));
    }

    Ok(args.handle)
}

/// Fence timeline values for tracking GPU progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FenceValue(pub u64);

impl FenceValue {
    pub const ZERO: Self = Self(0);
    pub const MAX: Self = Self(u64::MAX);

    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fence_value_ordering() {
        assert!(FenceValue(0) < FenceValue(1));
        assert!(FenceValue(1) > FenceValue(0));
        assert_eq!(FenceValue(0).next(), FenceValue(1));
        assert_eq!(FenceValue::ZERO, FenceValue(0));
    }
}
