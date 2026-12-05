//! Thread-confined graphics service
//!
//! The DRM/GBM backend and the Wayland event queue are not `Send`/`Sync`
//! (GBM's device handle is a raw pointer). MAI therefore owns the
//! [`GraphicsBridge`] on one dedicated thread and exposes a small, thread-safe
//! command handle to the Android runtime and the rest of the system.
//!
//! This is not a mock: the same real bridge, connection and protocol objects
//! are used on the service thread. The handle only transfers ownership of the
//! DMA-BUF fd via a channel.

use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use tokio::sync::{mpsc, oneshot};
use tracing::{debug, info, warn};

use crate::android_dmabuf::AndroidDmabufDescriptor;
use crate::graphics_capabilities::WaylandCaps;
use crate::wayland_connection::WaylandConnection;
use crate::{GraphicsBridge, GraphicsBridgeConfig, GraphicsBridgeError};

enum GraphicsCommand {
    Present {
        surface_id: u64,
        package_name: String,
        activity_name: String,
        descriptor: AndroidDmabufDescriptor,
        fd: OwnedFd,
        enqueued_at: Instant,
        reply: oneshot::Sender<Result<(), String>>,
    },
    DestroySurface {
        surface_id: u64,
        reply: oneshot::Sender<Result<(), String>>,
    },
    HasSurface {
        surface_id: u64,
        reply: oneshot::Sender<bool>,
    },
    Capabilities {
        reply: oneshot::Sender<Option<WaylandCaps>>,
    },
    Shutdown,
}

/// Cumulative service counters.
///
/// These are CPU-side service timings (including Wayland request encoding and
/// flush), **not** GPU or compositor frame timings. They are intended for
/// regression detection and leak/throughput monitoring.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GraphicsServiceMetrics {
    /// Present commands dequeued by the service thread
    pub frames_received: u64,
    /// Present requests rejected before reaching the service thread
    pub frames_rejected: u64,
    /// Frames accepted by the bridge (surface created or updated)
    pub frames_presented: u64,
    /// Frames rejected by validation or the Wayland path
    pub frames_failed: u64,
    /// Surfaces explicitly destroyed
    pub surfaces_destroyed: u64,
    /// Total CPU time spent waiting between command send and service dequeue
    pub total_queue_ns: u64,
    /// Longest queue wait observed, in nanoseconds
    pub max_queue_ns: u64,
    /// Total CPU time spent presenting frames, in nanoseconds
    pub total_present_ns: u64,
    /// Longest single presentation call, in nanoseconds
    pub max_present_ns: u64,
    /// Most recent presentation call, in nanoseconds
    pub last_present_ns: u64,
}

#[derive(Default)]
struct MetricsInner {
    frames_received: AtomicU64,
    frames_rejected: AtomicU64,
    frames_presented: AtomicU64,
    frames_failed: AtomicU64,
    surfaces_destroyed: AtomicU64,
    total_queue_ns: AtomicU64,
    max_queue_ns: AtomicU64,
    total_present_ns: AtomicU64,
    max_present_ns: AtomicU64,
    last_present_ns: AtomicU64,
}

impl MetricsInner {
    fn snapshot(&self) -> GraphicsServiceMetrics {
        GraphicsServiceMetrics {
            frames_received: self.frames_received.load(Ordering::Relaxed),
            frames_rejected: self.frames_rejected.load(Ordering::Relaxed),
            frames_presented: self.frames_presented.load(Ordering::Relaxed),
            frames_failed: self.frames_failed.load(Ordering::Relaxed),
            surfaces_destroyed: self.surfaces_destroyed.load(Ordering::Relaxed),
            total_queue_ns: self.total_queue_ns.load(Ordering::Relaxed),
            max_queue_ns: self.max_queue_ns.load(Ordering::Relaxed),
            total_present_ns: self.total_present_ns.load(Ordering::Relaxed),
            max_present_ns: self.max_present_ns.load(Ordering::Relaxed),
            last_present_ns: self.last_present_ns.load(Ordering::Relaxed),
        }
    }

    fn record_received(&self, queue_ns: u64) {
        self.frames_received.fetch_add(1, Ordering::Relaxed);
        self.total_queue_ns.fetch_add(queue_ns, Ordering::Relaxed);
        self.max_queue_ns.fetch_max(queue_ns, Ordering::Relaxed);
    }

    fn record_rejected(&self) {
        self.frames_rejected.fetch_add(1, Ordering::Relaxed);
    }

    fn record_present(&self, elapsed_ns: u64) {
        self.frames_presented.fetch_add(1, Ordering::Relaxed);
        self.total_present_ns
            .fetch_add(elapsed_ns, Ordering::Relaxed);
        self.max_present_ns.fetch_max(elapsed_ns, Ordering::Relaxed);
        self.last_present_ns.store(elapsed_ns, Ordering::Relaxed);
    }

    fn record_failure(&self, elapsed_ns: u64) {
        self.frames_failed.fetch_add(1, Ordering::Relaxed);
        self.total_present_ns
            .fetch_add(elapsed_ns, Ordering::Relaxed);
        self.max_present_ns.fetch_max(elapsed_ns, Ordering::Relaxed);
        self.last_present_ns.store(elapsed_ns, Ordering::Relaxed);
    }
}

/// Thread-safe handle to the graphics service.
///
/// Cloning is cheap; all clones send commands to the same bridge thread.
#[derive(Clone)]
pub struct GraphicsServiceHandle {
    tx: mpsc::Sender<GraphicsCommand>,
    metrics: Arc<MetricsInner>,
}

impl GraphicsServiceHandle {
    /// Present one Android DMA-BUF frame on a managed surface.
    ///
    /// Takes ownership of `fd`; the service wraps it in an
    /// [`crate::android_surface::AndroidSurface`] for the duration of the
    /// presentation call and closes it when the call returns.
    pub async fn present_dmabuf(
        &self,
        surface_id: u64,
        package_name: String,
        activity_name: String,
        descriptor: AndroidDmabufDescriptor,
        fd: OwnedFd,
    ) -> Result<(), GraphicsBridgeError> {
        if descriptor.surface_id != surface_id {
            self.metrics.record_rejected();
            return Err(GraphicsBridgeError::DmabufImportFailed(format!(
                "descriptor surface ID {} does not match reserved surface ID {surface_id}",
                descriptor.surface_id
            )));
        }

        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(GraphicsCommand::Present {
                surface_id,
                package_name,
                activity_name,
                descriptor,
                fd,
                enqueued_at: Instant::now(),
                reply: reply_tx,
            })
            .await
            .map_err(|_| {
                self.metrics.record_rejected();
                service_unavailable()
            })?;
        reply_rx
            .await
            .map_err(|_| service_unavailable())?
            .map_err(GraphicsBridgeError::WaylandProtocolError)
    }

    /// Destroy the managed Wayland surface for an app.
    pub async fn destroy_surface(&self, surface_id: u64) -> Result<(), GraphicsBridgeError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(GraphicsCommand::DestroySurface {
                surface_id,
                reply: reply_tx,
            })
            .await
            .map_err(|_| service_unavailable())?;
        reply_rx
            .await
            .map_err(|_| service_unavailable())?
            .map_err(GraphicsBridgeError::ConfigError)
    }

    /// Returns `true` when a surface exists for `surface_id`.
    pub async fn has_surface(&self, surface_id: u64) -> bool {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .tx
            .send(GraphicsCommand::HasSurface {
                surface_id,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return false;
        }
        reply_rx.await.unwrap_or(false)
    }

    /// Capability snapshot from the live Wayland connection, if any.
    pub async fn capabilities(&self) -> Option<WaylandCaps> {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .tx
            .send(GraphicsCommand::Capabilities { reply: reply_tx })
            .await
            .is_err()
        {
            return None;
        }
        reply_rx.await.ok().flatten()
    }

    /// Snapshot of CPU-side service counters.
    pub fn metrics(&self) -> GraphicsServiceMetrics {
        self.metrics.snapshot()
    }

    /// Ask the service thread to stop. Does not block waiting for the thread.
    pub fn shutdown(&self) {
        let _ = self.tx.try_send(GraphicsCommand::Shutdown);
    }
}

fn service_unavailable() -> GraphicsBridgeError {
    GraphicsBridgeError::ConfigError("graphics service thread is not running".to_string())
}

/// Spawn the dedicated graphics service thread.
///
/// The bridge is constructed **inside** the thread because the DRM/GBM backend
/// is not `Send`. Readiness is reported synchronously so configuration errors
/// are not hidden.
pub fn spawn_graphics_service(
    config: GraphicsBridgeConfig,
) -> Result<GraphicsServiceHandle, GraphicsBridgeError> {
    let (tx, rx) = mpsc::channel(64);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let metrics = Arc::new(MetricsInner::default());
    let thread_metrics = metrics.clone();

    std::thread::Builder::new()
        .name("mai-graphics".to_string())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("failed to create graphics runtime: {e}")));
                    return;
                }
            };

            let mut bridge = match GraphicsBridge::new(config) {
                Ok(bridge) => bridge,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };

            match WaylandConnection::connect() {
                Ok(connection) => {
                    bridge.set_wayland_connection(connection);
                    info!("Graphics service connected to Wayland");
                }
                Err(e) => {
                    warn!(%e, "Graphics service running without a Wayland connection");
                }
            }

            if ready_tx.send(Ok(())).is_err() {
                return;
            }
            runtime.block_on(run_service(bridge, rx, thread_metrics));
        })
        .map_err(|e| {
            GraphicsBridgeError::ConfigError(format!("failed to spawn graphics service: {e}"))
        })?;

    match ready_rx.recv() {
        Ok(Ok(())) => Ok(GraphicsServiceHandle { tx, metrics }),
        Ok(Err(e)) => Err(GraphicsBridgeError::ConfigError(e)),
        Err(_) => Err(GraphicsBridgeError::ConfigError(
            "graphics service thread exited during startup".to_string(),
        )),
    }
}

async fn run_service(
    bridge: GraphicsBridge,
    mut rx: mpsc::Receiver<GraphicsCommand>,
    metrics: Arc<MetricsInner>,
) {
    while let Some(command) = rx.recv().await {
        match command {
            GraphicsCommand::Present {
                surface_id,
                package_name,
                activity_name,
                descriptor,
                fd,
                enqueued_at,
                reply,
            } => {
                metrics
                    .record_received(enqueued_at.elapsed().as_nanos().min(u64::MAX as u128) as u64);
                let surface =
                    descriptor.into_android_surface_with_fd(fd, package_name, activity_name);
                let started = Instant::now();
                let result = bridge.present_android_buffer(surface_id, &surface).await;
                let elapsed_ns = started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                if let Err(e) = &result {
                    metrics.record_failure(elapsed_ns);
                    warn!(surface_id, %e, "DMA-BUF presentation failed");
                } else {
                    metrics.record_present(elapsed_ns);
                    debug!(surface_id, elapsed_ns, "DMA-BUF frame presented");
                }
                let _ = reply.send(result.map_err(|e| e.to_string()));
            }
            GraphicsCommand::DestroySurface { surface_id, reply } => {
                let result = bridge.destroy_wayland_surface_for_app(surface_id).await;
                if result.is_ok() {
                    metrics.surfaces_destroyed.fetch_add(1, Ordering::Relaxed);
                }
                let _ = reply.send(result.map_err(|e| e.to_string()));
            }
            GraphicsCommand::HasSurface { surface_id, reply } => {
                let _ = reply.send(bridge.has_wayland_surface(surface_id).await);
            }
            GraphicsCommand::Capabilities { reply } => {
                let _ = reply.send(bridge.wayland_capabilities());
            }
            GraphicsCommand::Shutdown => break,
        }
    }

    if let Err(e) = bridge.stop().await {
        warn!(%e, "graphics service shutdown failed");
    }
    info!("Graphics service stopped");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DrmFormat;
    use crate::android_dmabuf::AndroidDmabufDescriptor;
    use std::os::fd::FromRawFd;

    fn pipe_fd() -> (OwnedFd, OwnedFd) {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let read = unsafe { OwnedFd::from_raw_fd(fds[0]) };
        let write = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        (read, write)
    }

    #[tokio::test]
    async fn service_handles_unknown_surfaces_without_wayland() {
        let service = spawn_graphics_service(GraphicsBridgeConfig::default())
            .expect("graphics service must start");

        assert!(!service.has_surface(9_999).await);
        let err = service.destroy_surface(9_999).await.unwrap_err();
        assert!(matches!(err, GraphicsBridgeError::ConfigError(_)));

        // Capabilities are either real (if a compositor is reachable) or absent;
        // they must never be a fabricated "supported" snapshot.
        if let Some(caps) = service.capabilities().await {
            assert!(caps.detected);
        }

        service.shutdown();
    }

    #[tokio::test]
    async fn service_rejects_presentation_without_wayland() {
        let service = spawn_graphics_service(GraphicsBridgeConfig::default())
            .expect("graphics service must start");
        let (read_fd, _write_fd) = pipe_fd();
        let descriptor = AndroidDmabufDescriptor {
            surface_id: 1,
            format: DrmFormat::ARGB8888,
            width: 64,
            height: 64,
            stride: 256,
            modifier: 0,
            timestamp_ns: 0,
        };

        let result = service
            .present_dmabuf(
                1,
                "com.example.app".to_string(),
                "MainActivity".to_string(),
                descriptor,
                read_fd,
            )
            .await;
        // Without a compositor this must fail explicitly rather than pretend to
        // present. If the test host does have a compositor, the import is
        // expected to reach the real protocol path (and may fail for the pipe
        // fd, which is not a DMA-BUF); either way success is impossible here.
        assert!(
            result.is_err(),
            "pipe fd must not be presentable as DMA-BUF"
        );

        let metrics = service.metrics();
        assert_eq!(metrics.frames_received, 1);
        assert_eq!(metrics.frames_rejected, 0);
        assert_eq!(metrics.frames_presented, 0);
        assert_eq!(metrics.frames_failed, 1);
        assert_eq!(metrics.surfaces_destroyed, 0);
        assert!(metrics.last_present_ns > 0);

        service.shutdown();
    }

    #[tokio::test]
    async fn shutdown_stops_accepting_work() {
        let service = spawn_graphics_service(GraphicsBridgeConfig::default())
            .expect("graphics service must start");
        service.shutdown();

        // Give the service thread time to process Shutdown and exit.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        assert!(!service.has_surface(1).await);
        let (read_fd, _write_fd) = pipe_fd();
        let descriptor = AndroidDmabufDescriptor {
            surface_id: 1,
            format: DrmFormat::ARGB8888,
            width: 16,
            height: 16,
            stride: 64,
            modifier: 0,
            timestamp_ns: 0,
        };
        let result = service
            .present_dmabuf(
                1,
                "com.example.app".to_string(),
                "MainActivity".to_string(),
                descriptor,
                read_fd,
            )
            .await;
        assert!(result.is_err(), "stopped service must reject work");
    }
}
