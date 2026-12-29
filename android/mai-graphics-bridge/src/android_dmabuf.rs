//! Android DMA-BUF acquisition boundary
//!
//! # Why this module exists
//!
//! Upstream Waydroid presents Android applications through its own Wayland
//! compositor; it does **not** expose `AHardwareBuffer` file descriptors to the
//! host. MAI therefore cannot read an Android buffer by opening a Waydroid
//! path. The supported boundary is a cooperating in-container agent that owns
//! the `AHardwareBuffer` (or render-node allocation), duplicates its DMA-BUF fd
//! and sends it to the host over a Unix socket using `SCM_RIGHTS`.
//!
//! This module implements the host side of that boundary: a strictly versioned
//! header plus exactly one DMA-BUF fd per datagram. It does not invent an
//! Android API and it never fabricates a descriptor. When no agent is running,
//! [`recv_android_dmabuf`] returns `Ok(None)` on a non-blocking socket or an
//! error, never a synthetic buffer.
//!
//! Wire format (48-byte little-endian header, one fd in `SCM_RIGHTS`):
//!
//! | offset | size | field |
//! |--------|------|-------|
//! | 0  | 4 | magic `0x4D414942` (`"MAIB"`) |
//! | 4  | 2 | version (`1`) |
//! | 6  | 2 | header length (`48`) |
//! | 8  | 4 | DRM fourcc |
//! | 12 | 4 | width |
//! | 16 | 4 | height |
//! | 20 | 4 | stride (bytes) |
//! | 24 | 8 | DRM modifier |
//! | 32 | 8 | timestamp (ns) |
//! | 40 | 8 | Android surface ID |
//!
//! The fd is received with `MSG_CMSG_CLOEXEC`, so it is not inherited across
//! `exec`. Ownership of the received fd is transferred into [`AndroidSurface`],
//! whose `Drop` closes it.

use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::prelude::RawFd;

use crate::android_surface::AndroidSurface;
use crate::{DrmFormat, GraphicsBridgeError};

/// Magic value for the MAI Android buffer datagram.
pub const ANDROID_DMABUF_MAGIC: u32 = 0x4D41_4942;

/// Current wire-format version.
pub const ANDROID_DMABUF_VERSION: u16 = 1;

/// Encoded header length.
pub const ANDROID_DMABUF_HEADER_LEN: usize = 48;

/// Metadata for one Android DMA-BUF frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AndroidDmabufDescriptor {
    /// Android surface ID this frame belongs to
    pub surface_id: u64,
    /// DRM format
    pub format: DrmFormat,
    /// Width in pixels
    pub width: u32,
    /// Height in pixels
    pub height: u32,
    /// Stride in bytes
    pub stride: u32,
    /// DRM format modifier
    pub modifier: u64,
    /// Producer timestamp in nanoseconds
    pub timestamp_ns: u64,
}

impl AndroidDmabufDescriptor {
    /// Validate geometry and format without touching an fd.
    pub fn validate(&self) -> Result<(), GraphicsBridgeError> {
        if self.surface_id == 0 {
            return Err(GraphicsBridgeError::DmabufImportFailed(
                "Android DMA-BUF surface ID must be non-zero".to_string(),
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "Android DMA-BUF has zero dimensions ({}x{})",
                self.width, self.height
            )));
        }
        if self.width > i32::MAX as u32 || self.height > i32::MAX as u32 {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "Android DMA-BUF dimensions exceed Wayland's signed range ({}x{})",
                self.width, self.height
            )));
        }
        if self.stride == 0 || self.stride < self.width {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "invalid Android DMA-BUF stride {} for width {}",
                self.stride, self.width
            )));
        }
        // Linear buffers must carry at least one full pixel per row. Tiled and
        // compressed modifiers are exempt: their row pitch is not required to
        // be width * bytes_per_pixel.
        if self.modifier == 0 {
            let minimum = self
                .width
                .checked_mul(self.format.bytes_per_pixel())
                .ok_or_else(|| {
                    GraphicsBridgeError::DmabufImportFailed(format!(
                        "Android DMA-BUF row size overflows for width {} and format {:?}",
                        self.width, self.format
                    ))
                })?;
            if self.stride < minimum {
                return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                    "Android DMA-BUF stride {} is smaller than the minimum {} bytes for {}x{:?}",
                    self.stride, minimum, self.width, self.format
                )));
            }
        }
        Ok(())
    }

    /// Wrap an owned DMA-BUF fd and this metadata in an [`AndroidSurface`].
    ///
    /// Ownership of `fd` transfers to the returned surface, whose `Drop`
    /// closes it. `package_name`/`activity_name` are diagnostic metadata; they
    /// do not affect the wire format.
    pub fn into_android_surface_with_fd(
        self,
        fd: OwnedFd,
        package_name: String,
        activity_name: String,
    ) -> AndroidSurface {
        AndroidSurface::new(
            self.surface_id,
            package_name,
            activity_name,
            fd.into_raw_fd(),
            self.format,
            self.width,
            self.height,
            self.stride,
            self.modifier,
            self.timestamp_ns,
        )
    }

    /// Encode the fixed-size little-endian header.
    pub fn encode(&self) -> [u8; ANDROID_DMABUF_HEADER_LEN] {
        let mut out = [0u8; ANDROID_DMABUF_HEADER_LEN];
        out[0..4].copy_from_slice(&ANDROID_DMABUF_MAGIC.to_le_bytes());
        out[4..6].copy_from_slice(&ANDROID_DMABUF_VERSION.to_le_bytes());
        out[6..8].copy_from_slice(&(ANDROID_DMABUF_HEADER_LEN as u16).to_le_bytes());
        out[8..12].copy_from_slice(&self.format.to_fourcc().to_le_bytes());
        out[12..16].copy_from_slice(&self.width.to_le_bytes());
        out[16..20].copy_from_slice(&self.height.to_le_bytes());
        out[20..24].copy_from_slice(&self.stride.to_le_bytes());
        out[24..32].copy_from_slice(&self.modifier.to_le_bytes());
        out[32..40].copy_from_slice(&self.timestamp_ns.to_le_bytes());
        out[40..48].copy_from_slice(&self.surface_id.to_le_bytes());
        out
    }

    /// Parse and validate a header.
    pub fn parse(bytes: &[u8]) -> Result<Self, GraphicsBridgeError> {
        if bytes.len() != ANDROID_DMABUF_HEADER_LEN {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "Android DMA-BUF header must be exactly {} bytes, got {}",
                ANDROID_DMABUF_HEADER_LEN,
                bytes.len()
            )));
        }

        let read_u32 = |range: std::ops::Range<usize>| -> u32 {
            u32::from_le_bytes(bytes[range].try_into().expect("fixed range"))
        };
        let read_u64 = |range: std::ops::Range<usize>| -> u64 {
            u64::from_le_bytes(bytes[range].try_into().expect("fixed range"))
        };

        let magic = read_u32(0..4);
        if magic != ANDROID_DMABUF_MAGIC {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "bad Android DMA-BUF magic: 0x{magic:08x}"
            )));
        }

        let version = u16::from_le_bytes(bytes[4..6].try_into().expect("fixed range"));
        if version != ANDROID_DMABUF_VERSION {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "unsupported Android DMA-BUF protocol version {version}"
            )));
        }

        let header_len = u16::from_le_bytes(bytes[6..8].try_into().expect("fixed range"));
        if header_len as usize != ANDROID_DMABUF_HEADER_LEN {
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "unexpected Android DMA-BUF header length {header_len}"
            )));
        }

        let fourcc = read_u32(8..12);
        let format = DrmFormat::from_fourcc(fourcc).ok_or_else(|| {
            GraphicsBridgeError::FormatNotSupported(format!(
                "unsupported Android DMA-BUF fourcc 0x{fourcc:08x}"
            ))
        })?;

        let descriptor = Self {
            surface_id: read_u64(40..48),
            format,
            width: read_u32(12..16),
            height: read_u32(16..20),
            stride: read_u32(20..24),
            modifier: read_u64(24..32),
            timestamp_ns: read_u64(32..40),
        };
        descriptor.validate()?;
        Ok(descriptor)
    }
}

/// Credentials of the process at the other end of a connected Unix socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCredentials {
    /// Process ID as seen by the host kernel
    pub pid: i32,
    /// Effective user ID
    pub uid: u32,
    /// Effective group ID
    pub gid: u32,
}

/// Query `SO_PEERCRED` for a connected Unix socket.
///
/// Callers should verify [`PeerCredentials::uid`] before trusting any fd. The
/// kernel-provided credentials are not forgeable by the peer.
pub fn peer_credentials(socket_fd: RawFd) -> Result<PeerCredentials, GraphicsBridgeError> {
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            socket_fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut credentials as *mut libc::ucred as *mut libc::c_void,
            &mut length,
        )
    };
    if result != 0 {
        return Err(GraphicsBridgeError::IpcError(
            std::io::Error::last_os_error(),
        ));
    }
    if length as usize != std::mem::size_of::<libc::ucred>() {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "unexpected SO_PEERCRED length {length}"
        )));
    }

    Ok(PeerCredentials {
        pid: credentials.pid,
        uid: credentials.uid,
        gid: credentials.gid,
    })
}

/// A validated descriptor plus its owned DMA-BUF file descriptor.
#[derive(Debug)]
pub struct ReceivedAndroidDmabuf {
    /// Parsed frame metadata
    pub descriptor: AndroidDmabufDescriptor,
    /// Owned DMA-BUF fd (closed on drop)
    pub fd: OwnedFd,
}

impl ReceivedAndroidDmabuf {
    /// Transfer the fd into an [`AndroidSurface`] that owns it.
    pub fn into_android_surface(
        self,
        package_name: String,
        activity_name: String,
    ) -> AndroidSurface {
        let descriptor = self.descriptor;
        AndroidSurface::new(
            descriptor.surface_id,
            package_name,
            activity_name,
            self.fd.into_raw_fd(),
            descriptor.format,
            descriptor.width,
            descriptor.height,
            descriptor.stride,
            descriptor.modifier,
            descriptor.timestamp_ns,
        )
    }
}

/// Outcome of one non-blocking receive attempt.
#[derive(Debug)]
pub enum AndroidDmabufReceive {
    /// A complete, validated frame with its owned DMA-BUF fd.
    Frame(ReceivedAndroidDmabuf),
    /// No datagram is currently pending.
    Idle,
    /// The peer closed its end of the socket.
    PeerClosed,
}

/// Receive one Android DMA-BUF datagram after verifying the peer UID.
///
/// Returns `Ok(None)` when the socket has no datagram pending (non-blocking) or
/// the peer closed (`ECONNRESET` on `SOCK_SEQPACKET`). Any malformed header,
/// missing fd, truncated control data or extra fds is an error; extra fds are
/// closed before returning.
///
/// The listener should prefer [`recv_android_dmabuf_from_peer_checked`], which
/// preserves the distinction between "no frame yet" and "agent disconnected".
pub fn recv_android_dmabuf_from_peer(
    socket_fd: RawFd,
    expected_uid: u32,
) -> Result<Option<ReceivedAndroidDmabuf>, GraphicsBridgeError> {
    match recv_android_dmabuf_from_peer_checked(socket_fd, expected_uid)? {
        AndroidDmabufReceive::Frame(frame) => Ok(Some(frame)),
        AndroidDmabufReceive::Idle | AndroidDmabufReceive::PeerClosed => Ok(None),
    }
}

/// Receive one Android DMA-BUF datagram after verifying the peer credentials.
///
/// The kernel-provided `SO_PEERCRED` values are checked before any control
/// message is processed, so an unauthorised peer cannot deliver an fd.
pub fn recv_android_dmabuf_from_peer_checked(
    socket_fd: RawFd,
    expected_uid: u32,
) -> Result<AndroidDmabufReceive, GraphicsBridgeError> {
    let credentials = peer_credentials(socket_fd)?;
    if credentials.uid != expected_uid {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "Android DMA-BUF sender uid {} does not match expected uid {expected_uid}",
            credentials.uid
        )));
    }
    recv_android_dmabuf_checked(socket_fd)
}

/// Receive one Android DMA-BUF datagram from a Unix socket.
///
/// Prefer [`recv_android_dmabuf_from_peer`] on a listening/accepted socket so
/// the sender's credentials are checked. This lower-level function performs
/// framing and fd validation only.
pub fn recv_android_dmabuf(
    socket_fd: RawFd,
) -> Result<Option<ReceivedAndroidDmabuf>, GraphicsBridgeError> {
    match recv_android_dmabuf_checked(socket_fd)? {
        AndroidDmabufReceive::Frame(frame) => Ok(Some(frame)),
        AndroidDmabufReceive::Idle | AndroidDmabufReceive::PeerClosed => Ok(None),
    }
}

/// Non-blocking receive that distinguishes idle sockets from peer closure.
///
/// Every fd delivered by `SCM_RIGHTS` is wrapped in [`OwnedFd`] immediately, so
/// all error paths (truncated control data, malformed header, extra fds) close
/// the descriptors instead of leaking them.
pub fn recv_android_dmabuf_checked(
    socket_fd: RawFd,
) -> Result<AndroidDmabufReceive, GraphicsBridgeError> {
    let mut payload = [0u8; 64];
    // Enough room to detect more than the single fd allowed by the wire
    // contract; truncation is reported explicitly instead of guessed at.
    let mut control = [0u8; 128];

    let mut iov = libc::iovec {
        iov_base: payload.as_mut_ptr() as *mut libc::c_void,
        iov_len: payload.len(),
    };
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
    msg.msg_controllen = control.len();

    let received = loop {
        let result = unsafe { libc::recvmsg(socket_fd, &mut msg, libc::MSG_CMSG_CLOEXEC) };
        if result >= 0 {
            break result;
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return match error.raw_os_error() {
            Some(code) if code == libc::EAGAIN || code == libc::EWOULDBLOCK => {
                Ok(AndroidDmabufReceive::Idle)
            }
            Some(code) if code == libc::ECONNRESET || code == libc::ENOTCONN => {
                Ok(AndroidDmabufReceive::PeerClosed)
            }
            _ => Err(GraphicsBridgeError::IpcError(error)),
        };
    };

    // Parse control messages before checking the payload: the kernel may have
    // installed descriptors even when the payload is empty or truncated, and
    // every installed descriptor must be closed on every path.
    let mut fds: Vec<OwnedFd> = Vec::new();
    let mut malformed_control = false;
    let mut cmsg = unsafe { libc::CMSG_FIRSTHDR(&msg) };
    while !cmsg.is_null() {
        let header = unsafe { &*cmsg };
        if header.cmsg_level == libc::SOL_SOCKET && header.cmsg_type == libc::SCM_RIGHTS {
            let header_len = unsafe { libc::CMSG_LEN(0) } as usize;
            if (header.cmsg_len as usize) < header_len {
                malformed_control = true;
            } else {
                let data_len = header.cmsg_len as usize - header_len;
                let count = data_len / std::mem::size_of::<libc::c_int>();
                let data = unsafe { libc::CMSG_DATA(cmsg) } as *const libc::c_int;
                for index in 0..count {
                    let fd = unsafe { *data.add(index) };
                    if fd >= 0 {
                        fds.push(unsafe { OwnedFd::from_raw_fd(fd) });
                    }
                }
            }
        }
        cmsg = unsafe { libc::CMSG_NXTHDR(&msg, cmsg) };
    }

    if msg.msg_flags & libc::MSG_CTRUNC != 0 {
        // The `fds` vector drops (and closes) everything the kernel installed
        // before the control buffer overflowed.
        return Err(GraphicsBridgeError::DmabufImportFailed(
            "Android DMA-BUF control data was truncated".to_string(),
        ));
    }
    if malformed_control {
        return Err(GraphicsBridgeError::DmabufImportFailed(
            "Android DMA-BUF control message was malformed".to_string(),
        ));
    }

    if received == 0 {
        if !fds.is_empty() {
            return Err(GraphicsBridgeError::DmabufImportFailed(
                "Android DMA-BUF datagram had a file descriptor but no header".to_string(),
            ));
        }
        return Ok(AndroidDmabufReceive::PeerClosed);
    }
    if msg.msg_flags & libc::MSG_TRUNC != 0 {
        return Err(GraphicsBridgeError::DmabufImportFailed(
            "Android DMA-BUF header was truncated".to_string(),
        ));
    }
    if received as usize != ANDROID_DMABUF_HEADER_LEN {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "Android DMA-BUF datagram length {} does not match the fixed header length {}",
            received, ANDROID_DMABUF_HEADER_LEN
        )));
    }
    if fds.is_empty() {
        return Err(GraphicsBridgeError::DmabufImportFailed(
            "Android DMA-BUF datagram contained no SCM_RIGHTS fd".to_string(),
        ));
    }
    if fds.len() != 1 {
        return Err(GraphicsBridgeError::DmabufImportFailed(format!(
            "Android DMA-BUF datagram must contain exactly one fd, got {}",
            fds.len()
        )));
    }

    let descriptor = AndroidDmabufDescriptor::parse(&payload[..received as usize])?;
    Ok(AndroidDmabufReceive::Frame(ReceivedAndroidDmabuf {
        descriptor,
        fd: fds.pop().expect("length checked above"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsRawFd;

    fn descriptor() -> AndroidDmabufDescriptor {
        AndroidDmabufDescriptor {
            surface_id: 42,
            format: DrmFormat::ARGB8888,
            width: 640,
            height: 480,
            stride: 2560,
            modifier: 0x0100_0000_0000_0002,
            timestamp_ns: 123_456_789,
        }
    }

    fn socket_pair() -> (RawFd, RawFd) {
        // SOCK_SEQPACKET so that closing one end delivers ECONNRESET to the
        // other end, allowing tests to distinguish peer close from idle.
        let mut fds = [0i32; 2];
        assert_eq!(
            unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET, 0, fds.as_mut_ptr()) },
            0,
            "socketpair failed: {}",
            std::io::Error::last_os_error()
        );
        (fds[0], fds[1])
    }

    fn pipe_pair() -> (RawFd, RawFd) {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        (fds[0], fds[1])
    }

    fn send_fd(socket: RawFd, fd: RawFd, payload: &[u8]) {
        send_fds(socket, &[fd], payload);
    }

    fn send_fds(socket: RawFd, fds: &[RawFd], payload: &[u8]) {
        let mut iov = libc::iovec {
            iov_base: payload.as_ptr() as *mut libc::c_void,
            iov_len: payload.len(),
        };
        let mut control = [0u8; 128];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen =
            unsafe { libc::CMSG_SPACE(std::mem::size_of_val(fds) as u32) } as usize;

        let cmsg = unsafe { libc::CMSG_FIRSTHDR(&msg) };
        assert!(!cmsg.is_null());
        unsafe {
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of_val(fds) as u32) as usize;
            let data = libc::CMSG_DATA(cmsg) as *mut libc::c_int;
            for (index, fd) in fds.iter().enumerate() {
                std::ptr::write(data.add(index), *fd);
            }
        }

        let sent = unsafe { libc::sendmsg(socket, &msg, 0) };
        assert_eq!(
            sent,
            payload.len() as isize,
            "sendmsg failed: {}",
            std::io::Error::last_os_error()
        );
    }

    #[test]
    fn descriptor_roundtrip_is_lossless() {
        let original = descriptor();
        let encoded = original.encode();
        assert_eq!(AndroidDmabufDescriptor::parse(&encoded).unwrap(), original);
    }

    #[test]
    fn parser_rejects_wrong_magic_and_version() {
        let mut encoded = descriptor().encode();
        encoded[0] ^= 0xFF;
        assert!(matches!(
            AndroidDmabufDescriptor::parse(&encoded),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));

        let mut encoded = descriptor().encode();
        encoded[4] = 9;
        assert!(matches!(
            AndroidDmabufDescriptor::parse(&encoded),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));
    }

    #[test]
    fn parser_rejects_bad_geometry_and_format() {
        let mut encoded = descriptor().encode();
        encoded[12..16].copy_from_slice(&0u32.to_le_bytes()); // width = 0
        assert!(matches!(
            AndroidDmabufDescriptor::parse(&encoded),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));

        let mut encoded = descriptor().encode();
        encoded[8..12].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        assert!(matches!(
            AndroidDmabufDescriptor::parse(&encoded),
            Err(GraphicsBridgeError::FormatNotSupported(_))
        ));
    }

    #[test]
    fn receives_single_fd_and_metadata() {
        let (socket_read, socket_write) = socket_pair();
        let (pipe_read, pipe_write) = pipe_pair();
        let expected = descriptor();
        send_fd(socket_write, pipe_read, &expected.encode());

        let received = recv_android_dmabuf(socket_read)
            .expect("recvmsg failed")
            .expect("expected a datagram");
        assert_eq!(received.descriptor, expected);
        assert!(received.fd.as_raw_fd() >= 0);

        // The received fd must be a distinct descriptor from the sent one.
        assert_ne!(received.fd.as_raw_fd(), pipe_read);

        let surface = received
            .into_android_surface("com.example.app".to_string(), "MainActivity".to_string());
        assert_eq!(surface.surface_id, 42);
        assert_eq!(surface.width, 640);
        assert_eq!(surface.format, DrmFormat::ARGB8888);

        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
            libc::close(pipe_read);
            libc::close(pipe_write);
        }
    }

    #[test]
    fn empty_nonblocking_socket_returns_none() {
        let (socket_read, socket_write) = socket_pair();
        let flags = unsafe { libc::fcntl(socket_read, libc::F_GETFL) };
        assert!(flags >= 0);
        assert_eq!(
            unsafe { libc::fcntl(socket_read, libc::F_SETFL, flags | libc::O_NONBLOCK) },
            0
        );

        assert!(recv_android_dmabuf(socket_read).unwrap().is_none());
        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
        }
    }

    #[test]
    fn peer_credentials_report_the_expected_uid() {
        let (socket_read, socket_write) = socket_pair();
        let credentials = peer_credentials(socket_read).expect("SO_PEERCRED query failed");
        assert_eq!(credentials.uid, unsafe { libc::geteuid() });
        assert_eq!(credentials.gid, unsafe { libc::getegid() });
        assert!(credentials.pid > 0);

        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
        }
    }

    #[test]
    fn peer_uid_mismatch_is_rejected_before_receiving() {
        let (socket_read, socket_write) = socket_pair();
        let (pipe_read, pipe_write) = pipe_pair();
        send_fd(socket_write, pipe_read, &descriptor().encode());

        let expected = unsafe { libc::geteuid() };
        let wrong_uid = expected.wrapping_add(1);
        let error =
            recv_android_dmabuf_from_peer(socket_read, wrong_uid).expect_err("uid must be checked");
        assert!(matches!(error, GraphicsBridgeError::DmabufImportFailed(_)));

        // The datagram is still queued and can be received by the trusted path.
        let received = recv_android_dmabuf_from_peer(socket_read, expected)
            .expect("trusted receive failed")
            .expect("datagram should still be queued");
        assert_eq!(received.descriptor, descriptor());

        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
            libc::close(pipe_read);
            libc::close(pipe_write);
        }
    }

    #[test]
    fn datagram_without_fd_is_rejected() {
        let (socket_read, socket_write) = socket_pair();
        let payload = descriptor().encode();
        let sent = unsafe {
            libc::send(
                socket_write,
                payload.as_ptr() as *const libc::c_void,
                payload.len(),
                0,
            )
        };
        assert_eq!(sent, payload.len() as isize);

        let err = recv_android_dmabuf(socket_read).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));
        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
        }
    }

    #[test]
    fn exact_header_length_is_required() {
        let (socket_read, socket_write) = socket_pair();
        let (pipe_read, pipe_write) = pipe_pair();
        let mut payload = descriptor().encode().to_vec();
        payload.push(0xAA);
        send_fd(socket_write, pipe_read, &payload);

        let err = recv_android_dmabuf(socket_read).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));

        // The receiver consumed the datagram but must have closed its copy of
        // the fd; the original descriptor stays open and owned by the sender.
        assert_ne!(unsafe { libc::fcntl(pipe_read, libc::F_GETFD) }, -1);

        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
            libc::close(pipe_read);
            libc::close(pipe_write);
        }
    }

    #[test]
    fn zero_length_datagram_with_fd_is_rejected() {
        let (socket_read, socket_write) = socket_pair();
        let (pipe_read, pipe_write) = pipe_pair();
        send_fd(socket_write, pipe_read, &[]);

        let err = recv_android_dmabuf(socket_read).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));

        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
            libc::close(pipe_read);
            libc::close(pipe_write);
        }
    }

    #[test]
    fn multiple_fds_are_rejected() {
        let (socket_read, socket_write) = socket_pair();
        let (pipe_a_read, pipe_a_write) = pipe_pair();
        let (pipe_b_read, pipe_b_write) = pipe_pair();
        send_fds(
            socket_write,
            &[pipe_a_read, pipe_b_read],
            &descriptor().encode(),
        );

        let err = recv_android_dmabuf(socket_read).unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::DmabufImportFailed(_)));

        unsafe {
            libc::close(socket_read);
            libc::close(socket_write);
            libc::close(pipe_a_read);
            libc::close(pipe_a_write);
            libc::close(pipe_b_read);
            libc::close(pipe_b_write);
        }
    }

    #[test]
    fn peer_close_is_reported_separately_from_idle() {
        let (socket_read, socket_write) = socket_pair();
        unsafe {
            libc::close(socket_write);
        }

        match recv_android_dmabuf_checked(socket_read).expect("recvmsg must not fail") {
            AndroidDmabufReceive::PeerClosed => {}
            other => panic!("expected PeerClosed, got {other:?}"),
        }

        unsafe {
            libc::close(socket_read);
        }
    }

    #[test]
    fn linear_stride_must_cover_a_full_pixel() {
        let mut bad = descriptor();
        bad.width = 64;
        bad.height = 64;
        bad.stride = 64; // only 1 byte per pixel for a 4-byte format
        bad.modifier = 0;
        let encoded = bad.encode();
        assert!(matches!(
            AndroidDmabufDescriptor::parse(&encoded),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));

        // A tiled/compressed modifier is exempt from the linear minimum.
        bad.modifier = 0x0100_0000_0000_0002;
        assert!(AndroidDmabufDescriptor::parse(&bad.encode()).is_ok());
    }

    #[test]
    fn descriptor_rejects_zero_surface_id_and_wayland_dimension_overflow() {
        let mut bad = descriptor();
        bad.surface_id = 0;
        assert!(matches!(
            bad.validate(),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));

        let mut bad = descriptor();
        bad.width = i32::MAX as u32 + 1;
        assert!(matches!(
            bad.validate(),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));
    }

    #[test]
    fn descriptor_rejects_linear_row_size_overflow() {
        let mut bad = descriptor();
        bad.width = i32::MAX as u32;
        bad.stride = u32::MAX;
        bad.modifier = 0;
        assert!(matches!(
            bad.validate(),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));
    }

    #[test]
    fn descriptor_parser_rejects_trailing_bytes() {
        let mut bytes = descriptor().encode().to_vec();
        bytes.push(0);
        assert!(matches!(
            AndroidDmabufDescriptor::parse(&bytes),
            Err(GraphicsBridgeError::DmabufImportFailed(_))
        ));
    }
}
