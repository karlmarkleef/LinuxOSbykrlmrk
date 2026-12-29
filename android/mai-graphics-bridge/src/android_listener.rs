//! Host-side Android DMA-BUF acquisition listener
//!
//! The Android agent connects to a Unix `SOCK_SEQPACKET` socket owned by MAI
//! and sends one 48-byte header plus exactly one `SCM_RIGHTS` fd per frame.
//! This module binds that socket, verifies `SO_PEERCRED` before accepting data,
//! and forwards validated frames to a [`AndroidFrameConsumer`] on a dedicated
//! dispatcher thread.
//!
//! The listener never runs on the graphics service thread and never blocks it:
//! received frames are queued through a bounded channel, and the dispatcher
//! calls the consumer with a bounded timeout.
//!
//! # Security
//!
//! * The socket is created with mode `0600` by default.
//! * `SO_PEERCRED` UID (and optionally GID) is checked at accept time and again
//!   before every receive.
//! * Malformed datagrams, truncated control data, missing fds and extra fds are
//!   rejected; every installed descriptor is closed on every error path.
//!
//! # Shutdown
//!
//! [`AndroidDmabufListener::shutdown`] only signals the threads. [`wait`]
//! joins them and is the blocking graceful-shutdown primitive; `Drop` calls it
//! as a last resort so the socket file and fds are not leaked.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tracing::{debug, info, warn};

use crate::GraphicsBridgeError;
use crate::android_dmabuf::{
    AndroidDmabufReceive, ReceivedAndroidDmabuf, peer_credentials,
    recv_android_dmabuf_from_peer_checked,
};
use crate::service::GraphicsServiceHandle;

/// Environment variable that overrides the listener socket path.
pub const ANDROID_DMABUF_SOCKET_ENV: &str = "MAI_ANDROID_DMABUF_SOCKET";

/// Default socket path: `$MAI_ANDROID_DMABUF_SOCKET`, then
/// `$XDG_RUNTIME_DIR/mai-android-dmabuf.sock`, then
/// `/tmp/mai-android-dmabuf.sock`.
pub fn default_android_dmabuf_socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os(ANDROID_DMABUF_SOCKET_ENV) {
        return PathBuf::from(path);
    }
    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(runtime_dir).join("mai-android-dmabuf.sock");
    }
    PathBuf::from("/tmp/mai-android-dmabuf.sock")
}

/// Configuration for the host-side Android DMA-BUF listener.
#[derive(Debug, Clone)]
pub struct AndroidDmabufListenerConfig {
    /// Unix socket path to bind.
    pub socket_path: PathBuf,
    /// UID that the Android agent must run as (kernel `SO_PEERCRED`).
    pub expected_uid: u32,
    /// Optional GID check in addition to the UID check.
    pub expected_gid: Option<u32>,
    /// Permission bits applied to the socket file (default `0600`).
    pub socket_mode: u32,
    /// Maximum time `poll(2)` waits before checking shutdown/idle state.
    pub poll_interval: Duration,
    /// Close an agent connection after this much inactivity.
    pub idle_timeout: Duration,
    /// Maximum time the dispatcher waits for the graphics service to present a
    /// frame before reporting a timeout.
    pub dispatch_timeout: Duration,
    /// Bounded frame queue capacity between the listener and dispatcher.
    pub queue_capacity: usize,
    /// Diagnostic package name passed to the graphics service.
    pub package_name: String,
    /// Diagnostic activity name passed to the graphics service.
    pub activity_name: String,
    /// Remove a stale (not listening) socket file before binding.
    pub remove_stale_socket: bool,
}

impl Default for AndroidDmabufListenerConfig {
    fn default() -> Self {
        Self {
            socket_path: default_android_dmabuf_socket_path(),
            expected_uid: unsafe { libc::geteuid() },
            expected_gid: None,
            socket_mode: 0o600,
            poll_interval: Duration::from_millis(50),
            idle_timeout: Duration::from_secs(10),
            dispatch_timeout: Duration::from_secs(5),
            queue_capacity: 4,
            package_name: "android.agent".to_string(),
            activity_name: "MainActivity".to_string(),
            remove_stale_socket: true,
        }
    }
}

impl AndroidDmabufListenerConfig {
    /// Validate values that would otherwise fail at bind time or silently
    /// weaken the security properties.
    pub fn validate(&self) -> Result<(), GraphicsBridgeError> {
        if self.socket_path.as_os_str().is_empty() {
            return Err(GraphicsBridgeError::ConfigError(
                "Android DMA-BUF socket path is empty".to_string(),
            ));
        }
        if self.queue_capacity == 0 {
            return Err(GraphicsBridgeError::ConfigError(
                "Android DMA-BUF queue capacity must be greater than zero".to_string(),
            ));
        }
        if self.poll_interval.is_zero() {
            return Err(GraphicsBridgeError::ConfigError(
                "Android DMA-BUF poll interval must be greater than zero".to_string(),
            ));
        }
        if self.idle_timeout.is_zero() {
            return Err(GraphicsBridgeError::ConfigError(
                "Android DMA-BUF idle timeout must be greater than zero".to_string(),
            ));
        }
        if self.dispatch_timeout.is_zero() {
            return Err(GraphicsBridgeError::ConfigError(
                "Android DMA-BUF dispatch timeout must be greater than zero".to_string(),
            ));
        }
        if self.socket_mode & !0o777 != 0 {
            return Err(GraphicsBridgeError::ConfigError(format!(
                "Android DMA-BUF socket mode 0o{:o} contains non-permission bits",
                self.socket_mode
            )));
        }
        if self.socket_mode & 0o700 != 0o600 || self.socket_mode & 0o007 != 0 {
            return Err(GraphicsBridgeError::ConfigError(format!(
                "Android DMA-BUF socket mode 0o{:o} must grant owner read/write and no world access",
                self.socket_mode
            )));
        }
        // sun_path is 108 bytes on Linux including the terminating NUL.
        let max_path =
            std::mem::size_of::<libc::sockaddr_un>() - std::mem::size_of::<libc::sa_family_t>() - 1;
        if self.socket_path.as_os_str().as_bytes().len() > max_path {
            return Err(GraphicsBridgeError::ConfigError(format!(
                "Android DMA-BUF socket path is too long ({} bytes, max {max_path})",
                self.socket_path.as_os_str().as_bytes().len()
            )));
        }
        Ok(())
    }
}

/// Cumulative listener counters.
///
/// All timings are CPU-side. Acquisition latency is
/// `CLOCK_MONOTONIC - producer timestamp` and is only recorded when the
/// producer timestamp is in the same monotonic clock domain and within the
/// acceptance window; anomalies are counted separately. None of these numbers
/// prove GPU or display latency.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AndroidListenerMetrics {
    /// Agent connections that passed peer verification.
    pub connections_accepted: u64,
    /// Agent connections rejected (UID/GID mismatch, busy listener).
    pub connections_rejected: u64,
    /// Agent connections closed (peer close, idle timeout, protocol error).
    pub connections_closed: u64,
    /// Well-formed datagrams received from the verified peer.
    pub frames_received: u64,
    /// Datagrams rejected before queueing (bad header/fd/length).
    pub frames_rejected: u64,
    /// Frames dropped because the bounded dispatcher queue was full or closed.
    pub frames_dropped: u64,
    /// Frames successfully consumed by the sink.
    pub frames_dispatched: u64,
    /// Frames for which the sink returned an error or timed out.
    pub frames_dispatch_failed: u64,
    /// Producer timestamps that were zero, in the future, or implausibly old.
    pub frame_timestamp_anomalies: u64,
    /// Sum of measured producer-to-listener latencies, in nanoseconds.
    pub total_acquisition_ns: u64,
    /// Longest measured producer-to-listener latency, in nanoseconds.
    pub max_acquisition_ns: u64,
    /// Most recent measured producer-to-listener latency, in nanoseconds.
    pub last_acquisition_ns: u64,
    /// Sum of queue wait plus consumer dispatch time, in nanoseconds.
    pub total_dispatch_ns: u64,
    /// Longest queue wait plus consumer dispatch time, in nanoseconds.
    pub max_dispatch_ns: u64,
    /// Most recent queue wait plus consumer dispatch time, in nanoseconds.
    pub last_dispatch_ns: u64,
    /// Listener uptime at snapshot time, in nanoseconds.
    pub uptime_ns: u64,
}

impl AndroidListenerMetrics {
    /// Frames received per second over `duration`, or `None` for a zero
    /// duration. This is an acquisition rate, not a presentation FPS.
    pub fn acquisition_rate(&self, duration: Duration) -> Option<f64> {
        let seconds = duration.as_secs_f64();
        if seconds <= 0.0 {
            return None;
        }
        Some(self.frames_received as f64 / seconds)
    }
}

struct MetricsInner {
    started: Instant,
    connections_accepted: AtomicU64,
    connections_rejected: AtomicU64,
    connections_closed: AtomicU64,
    frames_received: AtomicU64,
    frames_rejected: AtomicU64,
    frames_dropped: AtomicU64,
    frames_dispatched: AtomicU64,
    frames_dispatch_failed: AtomicU64,
    frame_timestamp_anomalies: AtomicU64,
    total_acquisition_ns: AtomicU64,
    max_acquisition_ns: AtomicU64,
    last_acquisition_ns: AtomicU64,
    total_dispatch_ns: AtomicU64,
    max_dispatch_ns: AtomicU64,
    last_dispatch_ns: AtomicU64,
}

impl Default for MetricsInner {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            connections_accepted: AtomicU64::new(0),
            connections_rejected: AtomicU64::new(0),
            connections_closed: AtomicU64::new(0),
            frames_received: AtomicU64::new(0),
            frames_rejected: AtomicU64::new(0),
            frames_dropped: AtomicU64::new(0),
            frames_dispatched: AtomicU64::new(0),
            frames_dispatch_failed: AtomicU64::new(0),
            frame_timestamp_anomalies: AtomicU64::new(0),
            total_acquisition_ns: AtomicU64::new(0),
            max_acquisition_ns: AtomicU64::new(0),
            last_acquisition_ns: AtomicU64::new(0),
            total_dispatch_ns: AtomicU64::new(0),
            max_dispatch_ns: AtomicU64::new(0),
            last_dispatch_ns: AtomicU64::new(0),
        }
    }
}

impl MetricsInner {
    fn snapshot(&self) -> AndroidListenerMetrics {
        AndroidListenerMetrics {
            connections_accepted: self.connections_accepted.load(Ordering::Relaxed),
            connections_rejected: self.connections_rejected.load(Ordering::Relaxed),
            connections_closed: self.connections_closed.load(Ordering::Relaxed),
            frames_received: self.frames_received.load(Ordering::Relaxed),
            frames_rejected: self.frames_rejected.load(Ordering::Relaxed),
            frames_dropped: self.frames_dropped.load(Ordering::Relaxed),
            frames_dispatched: self.frames_dispatched.load(Ordering::Relaxed),
            frames_dispatch_failed: self.frames_dispatch_failed.load(Ordering::Relaxed),
            frame_timestamp_anomalies: self.frame_timestamp_anomalies.load(Ordering::Relaxed),
            total_acquisition_ns: self.total_acquisition_ns.load(Ordering::Relaxed),
            max_acquisition_ns: self.max_acquisition_ns.load(Ordering::Relaxed),
            last_acquisition_ns: self.last_acquisition_ns.load(Ordering::Relaxed),
            total_dispatch_ns: self.total_dispatch_ns.load(Ordering::Relaxed),
            max_dispatch_ns: self.max_dispatch_ns.load(Ordering::Relaxed),
            last_dispatch_ns: self.last_dispatch_ns.load(Ordering::Relaxed),
            uptime_ns: self.started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
        }
    }

    fn record_acquisition(&self, age_ns: Option<u64>) {
        self.frames_received.fetch_add(1, Ordering::Relaxed);
        match age_ns {
            Some(age) => {
                self.total_acquisition_ns.fetch_add(age, Ordering::Relaxed);
                self.max_acquisition_ns.fetch_max(age, Ordering::Relaxed);
                self.last_acquisition_ns.store(age, Ordering::Relaxed);
            }
            None => {
                self.frame_timestamp_anomalies
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn record_dispatch(&self, elapsed_ns: u64) {
        self.frames_dispatched.fetch_add(1, Ordering::Relaxed);
        self.total_dispatch_ns
            .fetch_add(elapsed_ns, Ordering::Relaxed);
        self.max_dispatch_ns
            .fetch_max(elapsed_ns, Ordering::Relaxed);
        self.last_dispatch_ns.store(elapsed_ns, Ordering::Relaxed);
    }

    fn record_dispatch_failure(&self, elapsed_ns: u64) {
        self.frames_dispatch_failed.fetch_add(1, Ordering::Relaxed);
        self.total_dispatch_ns
            .fetch_add(elapsed_ns, Ordering::Relaxed);
        self.max_dispatch_ns
            .fetch_max(elapsed_ns, Ordering::Relaxed);
        self.last_dispatch_ns.store(elapsed_ns, Ordering::Relaxed);
    }

    fn record_drop(&self) {
        self.frames_dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// Sink that receives validated frames from the dispatcher thread.
///
/// Implementations must be thread-safe because the dispatcher calls `consume`
/// from its own thread. `consume` may block, but the listener applies a bounded
/// dispatch timeout around the real graphics service implementation.
pub trait AndroidFrameConsumer: Send + Sync + 'static {
    /// Consume one frame. On error the frame (and its fd) is dropped.
    fn consume(&self, frame: ReceivedAndroidDmabuf) -> Result<(), String>;

    /// Called once when the dispatcher thread stops.
    fn shutdown(&self) {}
}

/// Production sink that routes frames to the thread-confined graphics service.
pub struct GraphicsServiceConsumer {
    service: GraphicsServiceHandle,
    package_name: String,
    activity_name: String,
    dispatch_timeout: Duration,
    runtime: tokio::runtime::Runtime,
}

impl GraphicsServiceConsumer {
    /// Create a consumer with its own single-threaded Tokio runtime.
    ///
    /// The runtime is owned by the dispatcher thread's consumer; it never runs
    /// on the graphics service thread or the Wayland event thread.
    pub fn new(
        service: GraphicsServiceHandle,
        package_name: String,
        activity_name: String,
        dispatch_timeout: Duration,
    ) -> Result<Self, GraphicsBridgeError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| {
                GraphicsBridgeError::ConfigError(format!(
                    "failed to create Android listener dispatcher runtime: {e}"
                ))
            })?;
        Ok(Self {
            service,
            package_name,
            activity_name,
            dispatch_timeout,
            runtime,
        })
    }
}

impl AndroidFrameConsumer for GraphicsServiceConsumer {
    fn consume(&self, frame: ReceivedAndroidDmabuf) -> Result<(), String> {
        let surface_id = frame.descriptor.surface_id;
        let future = self.service.present_dmabuf(
            surface_id,
            self.package_name.clone(),
            self.activity_name.clone(),
            frame.descriptor,
            frame.fd,
        );
        match self
            .runtime
            .block_on(async { tokio::time::timeout(self.dispatch_timeout, future).await })
        {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err(format!(
                "graphics service did not present frame within {:?}",
                self.dispatch_timeout
            )),
        }
    }
}

struct QueuedFrame {
    frame: ReceivedAndroidDmabuf,
    received_at: Instant,
}

/// A running host-side listener.
pub struct AndroidDmabufListener {
    metrics: Arc<MetricsInner>,
    shutdown: Arc<AtomicBool>,
    wake_tx: Arc<OwnedFd>,
    listener_thread: Option<JoinHandle<()>>,
    dispatcher_thread: Option<JoinHandle<()>>,
    socket_path: PathBuf,
}

impl AndroidDmabufListener {
    /// Bind `config.socket_path` and start the listener/dispatcher threads.
    ///
    /// Binding happens synchronously, so permission/path errors are returned to
    /// the caller instead of disappearing inside a thread.
    pub fn start(
        config: AndroidDmabufListenerConfig,
        service: GraphicsServiceHandle,
    ) -> Result<Self, GraphicsBridgeError> {
        let consumer = Arc::new(GraphicsServiceConsumer::new(
            service,
            config.package_name.clone(),
            config.activity_name.clone(),
            config.dispatch_timeout,
        )?);
        Self::start_with_consumer(config, consumer)
    }

    /// Start with a custom consumer (used by tests and embedders that already
    /// own a presentation path).
    pub fn start_with_consumer(
        config: AndroidDmabufListenerConfig,
        consumer: Arc<dyn AndroidFrameConsumer>,
    ) -> Result<Self, GraphicsBridgeError> {
        config.validate()?;

        let bound = BoundSocket::bind(&config)?;
        let (wake_rx, wake_tx) = pipe_pair()?;
        let (tx, rx) = mpsc::sync_channel(config.queue_capacity);
        let metrics = Arc::new(MetricsInner::default());
        let shutdown = Arc::new(AtomicBool::new(false));

        let listener_metrics = metrics.clone();
        let listener_shutdown = shutdown.clone();
        let listener_config = config.clone();
        let listener_thread = thread::Builder::new()
            .name("mai-android-dmabuf-listener".to_string())
            .spawn(move || {
                listener_loop(
                    bound,
                    wake_rx,
                    listener_config,
                    listener_metrics,
                    listener_shutdown,
                    tx,
                );
            })
            .map_err(|e| {
                GraphicsBridgeError::ConfigError(format!(
                    "failed to spawn Android DMA-BUF listener thread: {e}"
                ))
            })?;

        let dispatcher_metrics = metrics.clone();
        let dispatcher_shutdown = shutdown.clone();
        let dispatcher_thread = match thread::Builder::new()
            .name("mai-android-dmabuf-dispatcher".to_string())
            .spawn(move || {
                dispatcher_loop(rx, consumer, dispatcher_metrics, dispatcher_shutdown);
            }) {
            Ok(thread) => thread,
            Err(e) => {
                // The listener owns the sender; stop it and join before
                // returning so no fd or socket file is leaked.
                shutdown.store(true, Ordering::Release);
                wake(&wake_tx);
                let _ = listener_thread.join();
                return Err(GraphicsBridgeError::ConfigError(format!(
                    "failed to spawn Android DMA-BUF dispatcher thread: {e}"
                )));
            }
        };

        Ok(Self {
            metrics,
            shutdown,
            wake_tx: Arc::new(wake_tx),
            listener_thread: Some(listener_thread),
            dispatcher_thread: Some(dispatcher_thread),
            socket_path: config.socket_path,
        })
    }

    /// Path of the bound socket (removed on shutdown).
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Snapshot of acquisition and dispatch counters.
    pub fn metrics(&self) -> AndroidListenerMetrics {
        self.metrics.snapshot()
    }

    /// Signal both threads to stop without blocking.
    pub fn shutdown(&self) {
        if !self.shutdown.swap(true, Ordering::AcqRel) {
            wake(&self.wake_tx);
        }
    }

    /// Signal shutdown and join both threads, removing the socket file.
    ///
    /// This blocks for at most roughly `poll_interval` plus the consumer's
    /// dispatch timeout. It is safe to call more than once.
    pub fn wait(&mut self) {
        self.shutdown();
        if let Some(thread) = self.listener_thread.take()
            && let Err(e) = thread.join()
        {
            warn!("Android DMA-BUF listener thread panicked: {e:?}");
        }
        if let Some(thread) = self.dispatcher_thread.take()
            && let Err(e) = thread.join()
        {
            warn!("Android DMA-BUF dispatcher thread panicked: {e:?}");
        }
    }
}

impl Drop for AndroidDmabufListener {
    fn drop(&mut self) {
        self.wait();
    }
}

struct BoundSocket {
    fd: OwnedFd,
    path: PathBuf,
    dev: u64,
    ino: u64,
}

impl BoundSocket {
    fn bind(config: &AndroidDmabufListenerConfig) -> Result<Self, GraphicsBridgeError> {
        if let Some(parent) = config.socket_path.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                GraphicsBridgeError::PermissionDenied(format!(
                    "failed to create Android DMA-BUF socket directory {}: {e}",
                    parent.display()
                ))
            })?;
        }

        prepare_socket_path(&config.socket_path, config.remove_stale_socket)?;

        let fd = unsafe {
            libc::socket(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                0,
            )
        };
        if fd < 0 {
            return Err(GraphicsBridgeError::IpcError(
                std::io::Error::last_os_error(),
            ));
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };

        let (address, address_len) = sockaddr_un(&config.socket_path)?;
        let result = unsafe {
            libc::bind(
                fd.as_raw_fd(),
                &address as *const libc::sockaddr_un as *const libc::sockaddr,
                address_len,
            )
        };
        if result != 0 {
            return Err(GraphicsBridgeError::IpcError(
                std::io::Error::last_os_error(),
            ));
        }

        if let Err(e) = std::fs::set_permissions(
            &config.socket_path,
            std::os::unix::fs::PermissionsExt::from_mode(config.socket_mode),
        ) {
            let _ = std::fs::remove_file(&config.socket_path);
            return Err(GraphicsBridgeError::PermissionDenied(format!(
                "failed to set Android DMA-BUF socket mode 0o{:o}: {e}",
                config.socket_mode
            )));
        }

        if unsafe { libc::listen(fd.as_raw_fd(), 8) } != 0 {
            let error = std::io::Error::last_os_error();
            let _ = std::fs::remove_file(&config.socket_path);
            return Err(GraphicsBridgeError::IpcError(error));
        }

        let metadata = std::fs::symlink_metadata(&config.socket_path).map_err(|e| {
            GraphicsBridgeError::IpcError(std::io::Error::new(
                e.kind(),
                format!(
                    "failed to stat bound Android DMA-BUF socket {}: {e}",
                    config.socket_path.display()
                ),
            ))
        })?;

        info!(
            path = %config.socket_path.display(),
            mode = format_args!("0o{:o}", config.socket_mode),
            "Android DMA-BUF listener bound"
        );

        Ok(Self {
            fd,
            path: config.socket_path.clone(),
            dev: metadata.dev(),
            ino: metadata.ino(),
        })
    }
}

impl Drop for BoundSocket {
    fn drop(&mut self) {
        // Also runs if the listener thread was never spawned, so bind errors
        // cannot leave a stale socket path behind.
        remove_owned_socket(&self.path, self.dev, self.ino);
    }
}

fn prepare_socket_path(path: &Path, remove_stale: bool) -> Result<(), GraphicsBridgeError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.file_type().is_socket() {
                return Err(GraphicsBridgeError::ConfigError(format!(
                    "refusing to use {}: existing path is not a Unix socket",
                    path.display()
                )));
            }
            if socket_is_live(path) {
                return Err(GraphicsBridgeError::ConfigError(format!(
                    "Android DMA-BUF listener is already active at {}",
                    path.display()
                )));
            }
            if !remove_stale {
                return Err(GraphicsBridgeError::ConfigError(format!(
                    "stale Android DMA-BUF socket exists at {} and remove_stale_socket is false",
                    path.display()
                )));
            }
            std::fs::remove_file(path).map_err(|e| {
                GraphicsBridgeError::PermissionDenied(format!(
                    "failed to remove stale Android DMA-BUF socket {}: {e}",
                    path.display()
                ))
            })?;
            debug!(path = %path.display(), "removed stale Android DMA-BUF socket");
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(GraphicsBridgeError::IpcError(e)),
    }
}

fn socket_is_live(path: &Path) -> bool {
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        // If we cannot probe, assume it is live rather than deleting a socket
        // we do not own.
        return true;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let (address, address_len) = match sockaddr_un(path) {
        Ok(value) => value,
        Err(_) => return true,
    };
    let result = unsafe {
        libc::connect(
            fd.as_raw_fd(),
            &address as *const libc::sockaddr_un as *const libc::sockaddr,
            address_len,
        )
    };
    if result == 0 {
        return true;
    }
    let error = io::Error::last_os_error();
    !matches!(
        error.raw_os_error(),
        Some(code) if code == libc::ECONNREFUSED || code == libc::ENOENT
    )
}

fn sockaddr_un(path: &Path) -> Result<(libc::sockaddr_un, libc::socklen_t), GraphicsBridgeError> {
    let bytes = path.as_os_str().as_bytes();
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if bytes.len() >= address.sun_path.len() {
        return Err(GraphicsBridgeError::ConfigError(format!(
            "Unix socket path is too long: {}",
            path.display()
        )));
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (index, byte) in bytes.iter().enumerate() {
        address.sun_path[index] = *byte as libc::c_char;
    }
    let length = std::mem::size_of::<libc::sa_family_t>() + bytes.len() + 1;
    Ok((address, length as libc::socklen_t))
}

fn pipe_pair() -> Result<(OwnedFd, OwnedFd), GraphicsBridgeError> {
    let mut fds = [0i32; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(GraphicsBridgeError::IpcError(
            std::io::Error::last_os_error(),
        ));
    }
    Ok(unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) })
}

fn wake(fd: &OwnedFd) {
    let byte = [1u8];
    let _ = unsafe { libc::write(fd.as_raw_fd(), byte.as_ptr() as *const libc::c_void, 1) };
}

fn drain_wake(fd: &OwnedFd) {
    let mut buffer = [0u8; 64];
    loop {
        let result = unsafe {
            libc::read(
                fd.as_raw_fd(),
                buffer.as_mut_ptr() as *mut libc::c_void,
                buffer.len(),
            )
        };
        if result <= 0 {
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn listener_loop(
    bound: BoundSocket,
    wake_rx: OwnedFd,
    config: AndroidDmabufListenerConfig,
    metrics: Arc<MetricsInner>,
    shutdown: Arc<AtomicBool>,
    tx: SyncSender<QueuedFrame>,
) {
    let mut active: Option<OwnedFd> = None;
    let mut last_activity = Instant::now();

    while !shutdown.load(Ordering::Acquire) {
        let mut pollfds = Vec::with_capacity(3);
        pollfds.push(libc::pollfd {
            fd: bound.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
        pollfds.push(libc::pollfd {
            fd: wake_rx.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
        if let Some(connection) = &active {
            pollfds.push(libc::pollfd {
                fd: connection.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            });
        }

        let timeout_ms = config.poll_interval.as_millis().clamp(1, i32::MAX as u128) as i32;
        let result = unsafe {
            libc::poll(
                pollfds.as_mut_ptr(),
                pollfds.len() as libc::nfds_t,
                timeout_ms,
            )
        };
        if result < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            warn!(%error, "Android DMA-BUF listener poll failed");
            break;
        }

        if pollfds[1].revents & libc::POLLIN != 0 {
            drain_wake(&wake_rx);
            if shutdown.load(Ordering::Acquire) {
                break;
            }
        }

        if pollfds[0].revents & libc::POLLIN != 0 {
            accept_connections(
                &bound.fd,
                &config,
                &metrics,
                &mut active,
                &mut last_activity,
            );
        }

        let connection_index = if active.is_some() { 2 } else { usize::MAX };
        if connection_index < pollfds.len() {
            let revents = pollfds[connection_index].revents;
            if revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0
                && revents & libc::POLLIN == 0
            {
                close_active(&mut active, &metrics, "peer hung up");
            } else if revents & libc::POLLIN != 0 {
                let fd = active.as_ref().map(|connection| connection.as_raw_fd());
                if let Some(fd) = fd {
                    match recv_android_dmabuf_from_peer_checked(fd, config.expected_uid) {
                        Ok(AndroidDmabufReceive::Frame(frame)) => {
                            last_activity = Instant::now();
                            let now_ns = monotonic_now_ns();
                            let age_ns = frame_age_ns(frame.descriptor.timestamp_ns, now_ns);
                            metrics.record_acquisition(age_ns);
                            let queued = QueuedFrame {
                                frame,
                                received_at: Instant::now(),
                            };
                            match tx.try_send(queued) {
                                Ok(()) => {}
                                Err(TrySendError::Full(dropped)) => {
                                    metrics.record_drop();
                                    warn!(
                                        surface_id = dropped.frame.descriptor.surface_id,
                                        "Android DMA-BUF queue is full; dropped frame"
                                    );
                                }
                                Err(TrySendError::Disconnected(dropped)) => {
                                    metrics.record_drop();
                                    warn!(
                                        surface_id = dropped.frame.descriptor.surface_id,
                                        "Android DMA-BUF dispatcher stopped; dropped frame"
                                    );
                                    break;
                                }
                            }
                        }
                        Ok(AndroidDmabufReceive::Idle) => {}
                        Ok(AndroidDmabufReceive::PeerClosed) => {
                            close_active(&mut active, &metrics, "peer closed");
                        }
                        Err(error) => {
                            metrics.frames_rejected.fetch_add(1, Ordering::Relaxed);
                            warn!(%error, "rejected Android DMA-BUF datagram; closing connection");
                            close_active(&mut active, &metrics, "protocol error");
                        }
                    }
                }
            }
        }

        if active.is_some() && last_activity.elapsed() >= config.idle_timeout {
            close_active(&mut active, &metrics, "idle timeout");
        }
    }

    close_active(&mut active, &metrics, "listener shutdown");
    drop(wake_rx);
    drop(tx);
    drop(bound);
    info!("Android DMA-BUF listener stopped");
}

fn accept_connections(
    listener: &OwnedFd,
    config: &AndroidDmabufListenerConfig,
    metrics: &MetricsInner,
    active: &mut Option<OwnedFd>,
    last_activity: &mut Instant,
) {
    loop {
        let fd = unsafe {
            libc::accept4(
                listener.as_raw_fd(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            )
        };
        if fd < 0 {
            let error = io::Error::last_os_error();
            match error.raw_os_error() {
                Some(code) if code == libc::EAGAIN || code == libc::EWOULDBLOCK => return,
                Some(code) if code == libc::EINTR => continue,
                _ => {
                    warn!(%error, "Android DMA-BUF accept failed");
                    return;
                }
            }
        }
        let connection = unsafe { OwnedFd::from_raw_fd(fd) };

        let credentials = match peer_credentials(connection.as_raw_fd()) {
            Ok(credentials) => credentials,
            Err(error) => {
                metrics.connections_rejected.fetch_add(1, Ordering::Relaxed);
                warn!(%error, "failed to query Android agent credentials");
                continue;
            }
        };
        let uid_ok = credentials.uid == config.expected_uid;
        let gid_ok = config
            .expected_gid
            .map(|gid| credentials.gid == gid)
            .unwrap_or(true);
        if !uid_ok || !gid_ok {
            metrics.connections_rejected.fetch_add(1, Ordering::Relaxed);
            warn!(
                pid = credentials.pid,
                uid = credentials.uid,
                gid = credentials.gid,
                expected_uid = config.expected_uid,
                expected_gid = ?config.expected_gid,
                "rejected Android DMA-BUF agent with unexpected credentials"
            );
            continue;
        }
        if active.is_some() {
            metrics.connections_rejected.fetch_add(1, Ordering::Relaxed);
            warn!(
                pid = credentials.pid,
                uid = credentials.uid,
                "rejected Android DMA-BUF agent: another agent is already connected"
            );
            continue;
        }

        info!(
            pid = credentials.pid,
            uid = credentials.uid,
            gid = credentials.gid,
            "Android DMA-BUF agent connected"
        );
        metrics.connections_accepted.fetch_add(1, Ordering::Relaxed);
        *active = Some(connection);
        *last_activity = Instant::now();
    }
}

fn close_active(active: &mut Option<OwnedFd>, metrics: &MetricsInner, reason: &str) {
    if active.take().is_some() {
        metrics.connections_closed.fetch_add(1, Ordering::Relaxed);
        info!(reason, "Android DMA-BUF agent connection closed");
    }
}

fn dispatcher_loop(
    rx: Receiver<QueuedFrame>,
    consumer: Arc<dyn AndroidFrameConsumer>,
    metrics: Arc<MetricsInner>,
    shutdown: Arc<AtomicBool>,
) {
    while !shutdown.load(Ordering::Acquire) {
        let queued = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(queued) => queued,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };

        if shutdown.load(Ordering::Acquire) {
            metrics.record_drop();
            drop(queued);
            continue;
        }

        let received_at = queued.received_at;
        let surface_id = queued.frame.descriptor.surface_id;
        let dispatch_started = Instant::now();
        match consumer.consume(queued.frame) {
            Ok(()) => {
                let elapsed = received_at.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                metrics.record_dispatch(elapsed);
                debug!(
                    surface_id,
                    elapsed_ns = elapsed,
                    dispatch_ns = dispatch_started.elapsed().as_nanos(),
                    "Android frame dispatched"
                );
            }
            Err(error) => {
                let elapsed = received_at.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                metrics.record_dispatch_failure(elapsed);
                warn!(surface_id, %error, "Android frame dispatch failed");
            }
        }
    }

    // Drop anything still queued so its fd is closed promptly.
    while let Ok(queued) = rx.try_recv() {
        metrics.record_drop();
        drop(queued);
    }
    consumer.shutdown();
    info!("Android DMA-BUF dispatcher stopped");
}

fn remove_owned_socket(path: &Path, dev: u64, ino: u64) {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.dev() == dev && metadata.ino() == ino => {
            if let Err(error) = std::fs::remove_file(path) {
                warn!(
                    path = %path.display(),
                    %error,
                    "failed to remove Android DMA-BUF socket"
                );
            }
        }
        Ok(_) => {
            warn!(
                path = %path.display(),
                "Android DMA-BUF socket path was replaced; not removing it"
            );
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            warn!(
                path = %path.display(),
                %error,
                "failed to inspect Android DMA-BUF socket during cleanup"
            );
        }
    }
}

fn monotonic_now_ns() -> u64 {
    let mut timespec = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut timespec) } != 0 {
        return 0;
    }
    (timespec.tv_sec as u64)
        .saturating_mul(1_000_000_000)
        .saturating_add(timespec.tv_nsec as u64)
}

fn frame_age_ns(timestamp_ns: u64, now_ns: u64) -> Option<u64> {
    // Reject zero, future and implausibly old timestamps rather than emitting
    // a meaningless latency number. The producer is expected to use
    // CLOCK_MONOTONIC, which is shared by all processes in the kernel.
    if timestamp_ns == 0 || timestamp_ns > now_ns {
        return None;
    }
    let age = now_ns - timestamp_ns;
    if age > 60_000_000_000 {
        return None;
    }
    Some(age)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DrmFormat;
    use crate::android_dmabuf::AndroidDmabufDescriptor;
    use std::os::fd::RawFd;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestSocketPath {
        path: PathBuf,
    }

    impl TestSocketPath {
        fn new() -> Self {
            let counter = TEST_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mai-android-listener-{}-{}-{}.sock",
                std::process::id(),
                counter,
                monotonic_now_ns()
            ));
            Self { path }
        }
    }

    impl Drop for TestSocketPath {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    struct RecordingConsumer {
        tx: mpsc::Sender<ReceivedAndroidDmabuf>,
    }

    impl AndroidFrameConsumer for RecordingConsumer {
        fn consume(&self, frame: ReceivedAndroidDmabuf) -> Result<(), String> {
            self.tx
                .send(frame)
                .map_err(|_| "recording consumer disconnected".to_string())
        }
    }

    fn config(path: &Path) -> AndroidDmabufListenerConfig {
        AndroidDmabufListenerConfig {
            socket_path: path.to_path_buf(),
            expected_uid: unsafe { libc::geteuid() },
            expected_gid: None,
            socket_mode: 0o600,
            poll_interval: Duration::from_millis(10),
            idle_timeout: Duration::from_secs(2),
            dispatch_timeout: Duration::from_secs(2),
            queue_capacity: 4,
            package_name: "com.example.agent".to_string(),
            activity_name: "MainActivity".to_string(),
            remove_stale_socket: true,
        }
    }

    fn pipe_pair() -> (OwnedFd, OwnedFd) {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) }, 0);
        unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
    }

    fn connect_seqpacket(path: &Path) -> OwnedFd {
        let fd =
            unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) };
        assert!(fd >= 0, "socket failed: {}", io::Error::last_os_error());
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let (address, address_len) = sockaddr_un(path).expect("address");
        let result = unsafe {
            libc::connect(
                fd.as_raw_fd(),
                &address as *const libc::sockaddr_un as *const libc::sockaddr,
                address_len,
            )
        };
        assert_eq!(result, 0, "connect failed: {}", io::Error::last_os_error());
        fd
    }

    fn descriptor() -> AndroidDmabufDescriptor {
        AndroidDmabufDescriptor {
            surface_id: 7,
            format: DrmFormat::RGBA8888,
            width: 64,
            height: 64,
            stride: 256,
            modifier: 0,
            timestamp_ns: monotonic_now_ns(),
        }
    }

    #[test]
    fn listener_config_rejects_zero_idle_timeout_and_world_access() {
        let path = TestSocketPath::new();
        let mut cfg = config(&path.path);
        cfg.idle_timeout = Duration::ZERO;
        assert!(cfg.validate().is_err());

        let mut cfg = config(&path.path);
        cfg.socket_mode = 0o666;
        assert!(cfg.validate().is_err());
    }

    fn send_frame(socket: RawFd, fd: RawFd, descriptor: &AndroidDmabufDescriptor) {
        let payload = descriptor.encode();
        let mut iov = libc::iovec {
            iov_base: payload.as_ptr() as *mut libc::c_void,
            iov_len: payload.len(),
        };
        let mut control = [0u8; 64];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen =
            unsafe { libc::CMSG_SPACE(std::mem::size_of::<libc::c_int>() as u32) } as usize;

        let cmsg = unsafe { libc::CMSG_FIRSTHDR(&msg) };
        assert!(!cmsg.is_null());
        unsafe {
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<libc::c_int>() as u32) as usize;
            std::ptr::write(libc::CMSG_DATA(cmsg) as *mut libc::c_int, fd);
        }
        let sent = unsafe { libc::sendmsg(socket, &msg, 0) };
        assert_eq!(
            sent,
            payload.len() as isize,
            "sendmsg failed: {}",
            io::Error::last_os_error()
        );
    }

    fn wait_until(mut condition: impl FnMut() -> bool, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        condition()
    }

    #[test]
    fn listener_accepts_and_dispatches_a_frame() {
        let path = TestSocketPath::new();
        let (frame_tx, frame_rx) = mpsc::channel();
        let consumer = Arc::new(RecordingConsumer { tx: frame_tx });
        let mut listener = AndroidDmabufListener::start_with_consumer(config(&path.path), consumer)
            .expect("listener must bind");

        let (read_fd, _write_fd) = pipe_pair();
        let socket = connect_seqpacket(&path.path);
        send_frame(socket.as_raw_fd(), read_fd.as_raw_fd(), &descriptor());

        let frame = frame_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("frame must reach the dispatcher");
        assert_eq!(frame.descriptor.surface_id, 7);
        assert!(frame.fd.as_raw_fd() >= 0);

        assert!(wait_until(
            || listener.metrics().frames_dispatched == 1,
            Duration::from_secs(2)
        ));
        let metrics = listener.metrics();
        assert_eq!(metrics.connections_accepted, 1);
        assert_eq!(metrics.frames_received, 1);
        assert_eq!(metrics.frames_rejected, 0);
        assert_eq!(metrics.frames_dropped, 0);

        listener.shutdown();
        listener.wait();
        assert!(!path.path.exists(), "socket file must be removed");
    }

    #[test]
    fn listener_rejects_a_peer_with_the_wrong_uid() {
        let path = TestSocketPath::new();
        let (frame_tx, frame_rx) = mpsc::channel();
        let consumer = Arc::new(RecordingConsumer { tx: frame_tx });
        let mut cfg = config(&path.path);
        cfg.expected_uid = cfg.expected_uid.wrapping_add(1);
        let mut listener =
            AndroidDmabufListener::start_with_consumer(cfg, consumer).expect("listener must bind");

        let _socket = connect_seqpacket(&path.path);
        assert!(wait_until(
            || listener.metrics().connections_rejected == 1,
            Duration::from_secs(2)
        ));
        assert_eq!(listener.metrics().connections_accepted, 0);
        assert!(frame_rx.recv_timeout(Duration::from_millis(100)).is_err());

        listener.shutdown();
        listener.wait();
    }

    #[test]
    fn listener_survives_agent_reconnect() {
        let path = TestSocketPath::new();
        let (frame_tx, frame_rx) = mpsc::channel();
        let consumer = Arc::new(RecordingConsumer { tx: frame_tx });
        let mut listener = AndroidDmabufListener::start_with_consumer(config(&path.path), consumer)
            .expect("listener must bind");

        {
            let (read_fd, _write_fd) = pipe_pair();
            let socket = connect_seqpacket(&path.path);
            send_frame(socket.as_raw_fd(), read_fd.as_raw_fd(), &descriptor());
            frame_rx
                .recv_timeout(Duration::from_secs(3))
                .expect("first frame");
            // Dropping the client closes the connection.
        }
        assert!(wait_until(
            || listener.metrics().connections_closed >= 1,
            Duration::from_secs(2)
        ));

        {
            let (read_fd, _write_fd) = pipe_pair();
            let socket = connect_seqpacket(&path.path);
            send_frame(socket.as_raw_fd(), read_fd.as_raw_fd(), &descriptor());
            frame_rx
                .recv_timeout(Duration::from_secs(3))
                .expect("second frame after reconnect");
        }
        assert!(wait_until(
            || listener.metrics().connections_accepted == 2,
            Duration::from_secs(2)
        ));

        listener.shutdown();
        listener.wait();
    }

    #[test]
    fn listener_rejects_a_datagram_without_an_fd() {
        let path = TestSocketPath::new();
        let (frame_tx, frame_rx) = mpsc::channel();
        let consumer = Arc::new(RecordingConsumer { tx: frame_tx });
        let mut listener = AndroidDmabufListener::start_with_consumer(config(&path.path), consumer)
            .expect("listener must bind");

        let socket = connect_seqpacket(&path.path);
        let payload = descriptor().encode();
        let sent = unsafe {
            libc::send(
                socket.as_raw_fd(),
                payload.as_ptr() as *const libc::c_void,
                payload.len(),
                0,
            )
        };
        assert_eq!(sent, payload.len() as isize);

        assert!(wait_until(
            || {
                let metrics = listener.metrics();
                metrics.frames_rejected == 1 && metrics.connections_closed >= 1
            },
            Duration::from_secs(2)
        ));
        assert!(frame_rx.recv_timeout(Duration::from_millis(100)).is_err());

        listener.shutdown();
        listener.wait();
    }

    #[test]
    fn listener_closes_idle_agent_and_allows_reconnect() {
        let path = TestSocketPath::new();
        let (frame_tx, frame_rx) = mpsc::channel();
        let consumer = Arc::new(RecordingConsumer { tx: frame_tx });
        let mut cfg = config(&path.path);
        cfg.idle_timeout = Duration::from_millis(100);
        let mut listener =
            AndroidDmabufListener::start_with_consumer(cfg, consumer).expect("listener must bind");

        let _first = connect_seqpacket(&path.path);
        assert!(wait_until(
            || listener.metrics().connections_closed >= 1,
            Duration::from_secs(2)
        ));

        // After the idle close, a new agent can connect and send a frame.
        let (read_fd, _write_fd) = pipe_pair();
        let socket = connect_seqpacket(&path.path);
        send_frame(socket.as_raw_fd(), read_fd.as_raw_fd(), &descriptor());
        frame_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("frame after reconnect");

        listener.shutdown();
        listener.wait();
    }

    #[test]
    fn shutdown_is_idempotent_and_removes_the_socket() {
        let path = TestSocketPath::new();
        let (frame_tx, _frame_rx) = mpsc::channel();
        let consumer = Arc::new(RecordingConsumer { tx: frame_tx });
        let mut listener = AndroidDmabufListener::start_with_consumer(config(&path.path), consumer)
            .expect("listener must bind");

        listener.shutdown();
        listener.shutdown();
        listener.wait();
        listener.wait();
        assert!(!path.path.exists());
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn config_rejects_insecure_and_invalid_values() {
        let mut cfg = AndroidDmabufListenerConfig::default();
        cfg.socket_mode = 0o1700;
        assert!(cfg.validate().is_err());

        cfg.socket_mode = 0o600;
        cfg.queue_capacity = 0;
        assert!(cfg.validate().is_err());

        cfg.queue_capacity = 4;
        cfg.poll_interval = Duration::ZERO;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn frame_age_rejects_anomalous_clock_domains() {
        assert_eq!(frame_age_ns(0, 1_000), None);
        assert_eq!(frame_age_ns(2_000, 1_000), None);
        assert_eq!(frame_age_ns(1, 61_000_000_000), None);
        assert_eq!(frame_age_ns(1_000, 1_500), Some(500));
    }
}
