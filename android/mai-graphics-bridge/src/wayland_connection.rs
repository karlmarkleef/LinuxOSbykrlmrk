//! Real Wayland connection, registry discovery and global binding for MAI
//!
//! Establishes a live connection to the running compositor through the
//! environment (`WAYLAND_DISPLAY` / `WAYLAND_SOCKET`), performs a registry
//! roundtrip, binds the interfaces required for DMA-BUF presentation
//! (`wl_compositor`, `zwp_linux_dmabuf_v1`) and records the DMA-BUF formats and
//! modifiers actually advertised by the compositor.
//!
//! Capabilities are never fabricated: [`WaylandCaps::detected`] is only set
//! after a successful registry roundtrip, and formats/modifiers come from the
//! `zwp_linux_dmabuf_v1` events.
//!
//! Failures are reported explicitly via [`crate::GraphicsBridgeError`] and are
//! never converted into a fake connection.

use std::sync::{Arc, Mutex, MutexGuard};

use tracing::{debug, info, warn};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_registry::{Event as RegistryEvent, WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::{
    Event as DmabufEvent, ZwpLinuxDmabufV1,
};

use crate::GraphicsBridgeError;
use crate::graphics_capabilities::WaylandCaps;
use crate::wayland_surface::NoWaylandData;

/// Result type for Wayland connection operations
pub type WaylandConnectionResult<T> = Result<T, GraphicsBridgeError>;

/// `DRM_FORMAT_MOD_INVALID`: the compositor did not advertise an explicit
/// modifier (linux-dmabuf v1/v2 implicit-modifier semantics).
pub const DRM_FORMAT_MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

/// Highest `wl_compositor` version this client binds.
///
/// Version 4 is required for `wl_surface.damage_buffer`, which is the damage
/// model MAI should use for HiDPI-aware partial updates. Newer versions add
/// unrelated requests, so binding 4 is sufficient and maximally compatible.
const MAX_WL_COMPOSITOR_VERSION: u32 = 4;

/// Highest `zwp_linux_dmabuf_v1` version this client binds.
///
/// Version 3 introduced the `modifier` event; binding 3 lets us collect real
/// modifiers instead of assuming linear/implicit ones.
const MAX_DMABUF_VERSION: u32 = 3;

/// A registry global advertised by the compositor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalInfo {
    /// Numeric name used to bind the global
    pub name: u32,
    /// Interface name, e.g. `wl_compositor`
    pub interface: String,
    /// Version advertised by the compositor
    pub version: u32,
}

/// Snapshot of the globals advertised by the compositor.
#[derive(Debug, Clone, Default)]
pub struct GlobalList {
    globals: Vec<GlobalInfo>,
}

impl GlobalList {
    /// Insert or update a global.
    pub fn insert(&mut self, global: GlobalInfo) {
        if let Some(existing) = self.globals.iter_mut().find(|g| g.name == global.name) {
            *existing = global;
        } else {
            self.globals.push(global);
        }
    }

    /// Remove a global by registry name.
    pub fn remove(&mut self, name: u32) {
        self.globals.retain(|g| g.name != name);
    }

    /// Find a global by interface name.
    pub fn find(&self, interface: &str) -> Option<&GlobalInfo> {
        self.globals.iter().find(|g| g.interface == interface)
    }

    /// Returns `true` when the interface is advertised.
    pub fn has(&self, interface: &str) -> bool {
        self.find(interface).is_some()
    }

    /// Advertised version for an interface, or `0` when absent.
    pub fn version(&self, interface: &str) -> u32 {
        self.find(interface).map(|g| g.version).unwrap_or(0)
    }

    /// Iterate over all advertised globals.
    pub fn iter(&self) -> impl Iterator<Item = &GlobalInfo> {
        self.globals.iter()
    }

    /// Number of advertised globals.
    pub fn len(&self) -> usize {
        self.globals.len()
    }

    /// Returns `true` when no globals have been recorded.
    pub fn is_empty(&self) -> bool {
        self.globals.is_empty()
    }
}

/// A DMA-BUF format/modifier pair advertised by the compositor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmabufFormat {
    /// DRM fourcc code
    pub format: u32,
    /// DRM format modifier (`DRM_FORMAT_MOD_INVALID` for implicit modifiers)
    pub modifier: u64,
}

/// Reconstruct a 64-bit modifier from the two 32-bit linux-dmabuf fields.
pub fn modifier_from_parts(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock only means a previous holder panicked while updating
    // discovery state; the data itself is still valid for our purposes.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Dispatch<WlRegistry, NoWaylandData> for NoWaylandData {
    fn event(
        state: &mut Self,
        _proxy: &WlRegistry,
        event: RegistryEvent,
        _data: &NoWaylandData,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            RegistryEvent::Global {
                name,
                interface,
                version,
            } => {
                let info = GlobalInfo {
                    name,
                    interface,
                    version,
                };
                debug!(?info, "Wayland global advertised");
                state.record_global(info);
            }
            RegistryEvent::GlobalRemove { name } => {
                debug!(name, "Wayland global removed");
                state.remove_global(name);
            }
            _ => {
                // wl_registry is non-exhaustive; future versions may add events.
            }
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, NoWaylandData> for NoWaylandData {
    fn event(
        state: &mut Self,
        _proxy: &ZwpLinuxDmabufV1,
        event: DmabufEvent,
        _data: &NoWaylandData,
        _conn: &Connection,
        _qhandle: &QueueHandle<Self>,
    ) {
        match event {
            DmabufEvent::Format { format } => {
                // linux-dmabuf v1/v2: implicit modifier.
                state.record_dmabuf_format(DmabufFormat {
                    format,
                    modifier: DRM_FORMAT_MOD_INVALID,
                });
            }
            DmabufEvent::Modifier {
                format,
                modifier_hi,
                modifier_lo,
            } => {
                let format = DmabufFormat {
                    format,
                    modifier: modifier_from_parts(modifier_hi, modifier_lo),
                };
                debug!(?format, "Wayland DMA-BUF format/modifier advertised");
                state.record_dmabuf_format(format);
            }
            _ => {
                // linux-dmabuf is non-exhaustive; ignore unknown events.
            }
        }
    }
}

/// A live Wayland connection with discovered globals and bound presentation
/// interfaces.
///
/// Holds the connection, one event queue, the registry (kept alive so global
/// additions/removals continue to be tracked), the `wl_compositor` and
/// `zwp_linux_dmabuf_v1` globals when available, and the advertised DMA-BUF
/// formats/modifiers.
pub struct WaylandConnection {
    connection: Connection,
    event_queue: Mutex<EventQueue<NoWaylandData>>,
    queue_handle: QueueHandle<NoWaylandData>,
    registry: WlRegistry,
    globals: Arc<Mutex<GlobalList>>,
    dmabuf_formats: Arc<Mutex<Vec<DmabufFormat>>>,
    compositor: Option<WlCompositor>,
    dmabuf: Option<ZwpLinuxDmabufV1>,
}

impl WaylandConnection {
    /// Connect to the active Wayland display and discover its globals.
    ///
    /// Returns [`GraphicsBridgeError::WaylandConnectionFailed`] when no
    /// compositor can be reached, and
    /// [`GraphicsBridgeError::WaylandProtocolError`] when registry discovery
    /// fails. Never returns a fake connection.
    pub fn connect() -> WaylandConnectionResult<Self> {
        let connection = Connection::connect_to_env().map_err(|e| {
            GraphicsBridgeError::WaylandConnectionFailed(format!(
                "failed to connect to Wayland display: {e}"
            ))
        })?;

        let mut event_queue: EventQueue<NoWaylandData> = connection.new_event_queue();
        let queue_handle = event_queue.handle();

        let globals = Arc::new(Mutex::new(GlobalList::default()));
        let dmabuf_formats = Arc::new(Mutex::new(Vec::new()));
        let mut state = NoWaylandData::with_storage(globals.clone(), dmabuf_formats.clone());

        let registry = connection
            .display()
            .get_registry(&queue_handle, NoWaylandData::default());

        event_queue.roundtrip(&mut state).map_err(|e| {
            GraphicsBridgeError::WaylandProtocolError(format!(
                "registry discovery roundtrip failed: {e}"
            ))
        })?;

        let snapshot = lock(&globals).clone();
        info!(
            globals = snapshot.len(),
            compositor = snapshot.has("wl_compositor"),
            dmabuf = snapshot.has("zwp_linux_dmabuf_v1"),
            shm = snapshot.has("wl_shm"),
            "Wayland registry discovered"
        );

        if !snapshot.has("wl_compositor") {
            warn!("compositor does not advertise wl_compositor; surface creation is unavailable");
        }

        let compositor = snapshot.find("wl_compositor").map(|global| {
            let version = global.version.min(MAX_WL_COMPOSITOR_VERSION);
            debug!(name = global.name, version, "binding wl_compositor");
            registry.bind::<WlCompositor, NoWaylandData, _>(
                global.name,
                version,
                &queue_handle,
                NoWaylandData::default(),
            )
        });

        let dmabuf = snapshot.find("zwp_linux_dmabuf_v1").map(|global| {
            let version = global.version.min(MAX_DMABUF_VERSION);
            debug!(name = global.name, version, "binding zwp_linux_dmabuf_v1");
            registry.bind::<ZwpLinuxDmabufV1, NoWaylandData, _>(
                global.name,
                version,
                &queue_handle,
                NoWaylandData::default(),
            )
        });

        // Second roundtrip delivers the initial zwp_linux_dmabuf_v1 format /
        // modifier events. Without it the capability snapshot would be empty
        // even though the protocol is supported.
        event_queue.roundtrip(&mut state).map_err(|e| {
            GraphicsBridgeError::WaylandProtocolError(format!(
                "DMA-BUF capability roundtrip failed: {e}"
            ))
        })?;

        let formats = lock(&dmabuf_formats).len();
        info!(
            dmabuf_formats = formats,
            "Wayland DMA-BUF capabilities discovered"
        );

        Ok(Self {
            connection,
            event_queue: Mutex::new(event_queue),
            queue_handle,
            registry,
            globals,
            dmabuf_formats,
            compositor,
            dmabuf,
        })
    }

    /// Backwards-compatible alias for [`WaylandConnection::connect`].
    pub fn new() -> WaylandConnectionResult<Self> {
        Self::connect()
    }

    /// Returns `true` when the connection has not seen a protocol error.
    ///
    /// This is a client-side liveness indicator; a dead socket is only
    /// detected on the next read/write and is reported by [`Self::flush`] or
    /// [`Self::roundtrip`].
    pub fn is_connected(&self) -> bool {
        self.connection.protocol_error().is_none()
    }

    /// The underlying Wayland connection.
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Queue handle used for all MAI protocol objects.
    pub fn queue_handle(&self) -> &QueueHandle<NoWaylandData> {
        &self.queue_handle
    }

    /// The bound `wl_compositor` global, if advertised.
    pub fn compositor(&self) -> Option<&WlCompositor> {
        self.compositor.as_ref()
    }

    /// The bound `zwp_linux_dmabuf_v1` global, if advertised.
    pub fn dmabuf(&self) -> Option<&ZwpLinuxDmabufV1> {
        self.dmabuf.as_ref()
    }

    /// Version of the bound `zwp_linux_dmabuf_v1` global (`0` when absent).
    pub fn dmabuf_version(&self) -> u32 {
        self.dmabuf
            .as_ref()
            .map(|dmabuf| dmabuf.version())
            .unwrap_or(0)
    }

    /// Snapshot of the discovered registry globals.
    pub fn globals(&self) -> GlobalList {
        lock(&self.globals).clone()
    }

    /// Snapshot of the compositor-advertised DMA-BUF formats and modifiers.
    pub fn dmabuf_formats(&self) -> Vec<DmabufFormat> {
        lock(&self.dmabuf_formats).clone()
    }

    /// Real capability snapshot derived from the discovery roundtrip.
    pub fn caps(&self) -> WaylandCaps {
        let globals = lock(&self.globals);
        let formats = lock(&self.dmabuf_formats);
        WaylandCaps::from_globals(&globals, &formats, self.dmabuf_version())
    }

    /// The live registry proxy (kept for global tracking).
    pub fn registry(&self) -> &WlRegistry {
        &self.registry
    }

    /// Create a `wl_surface` from the bound compositor.
    ///
    /// Fails when the compositor did not advertise `wl_compositor`.
    pub fn create_surface(
        &self,
    ) -> WaylandConnectionResult<wayland_client::protocol::wl_surface::WlSurface> {
        let compositor = self.compositor.as_ref().ok_or_else(|| {
            GraphicsBridgeError::WaylandProtocolError(
                "compositor does not advertise wl_compositor".to_string(),
            )
        })?;
        Ok(compositor.create_surface(&self.queue_handle, NoWaylandData::default()))
    }

    /// Process already-queued events for this connection's event queue.
    ///
    /// This also updates the global list when the compositor adds or removes
    /// globals. Returns the number of dispatched events.
    pub fn dispatch_pending(&self) -> WaylandConnectionResult<usize> {
        let mut state =
            NoWaylandData::with_storage(self.globals.clone(), self.dmabuf_formats.clone());
        let mut queue = lock(&self.event_queue);
        queue.dispatch_pending(&mut state).map_err(|e| {
            GraphicsBridgeError::WaylandProtocolError(format!(
                "failed to dispatch pending Wayland events: {e}"
            ))
        })
    }

    /// Blocking roundtrip; useful to surface server-side protocol errors.
    pub fn roundtrip(&self) -> WaylandConnectionResult<usize> {
        let mut state =
            NoWaylandData::with_storage(self.globals.clone(), self.dmabuf_formats.clone());
        let mut queue = lock(&self.event_queue);
        queue.roundtrip(&mut state).map_err(|e| {
            GraphicsBridgeError::WaylandProtocolError(format!("Wayland roundtrip failed: {e}"))
        })
    }

    /// Flush pending requests to the compositor.
    pub fn flush(&self) -> WaylandConnectionResult<()> {
        self.connection.flush().map_err(|e| {
            GraphicsBridgeError::WaylandProtocolError(format!(
                "failed to flush Wayland requests: {e}"
            ))
        })
    }
}

impl Drop for WaylandConnection {
    fn drop(&mut self) {
        // Explicitly destroy protocol objects that have destructor requests.
        // Dropping a wayland-client proxy does not send the destructor.
        // `wl_compositor` and `wl_registry` have no destructor requests in the
        // Wayland protocol, so only `zwp_linux_dmabuf_v1` is destroyed here.
        if let Some(dmabuf) = self.dmabuf.take() {
            dmabuf.destroy();
        }
        if let Err(e) = self.connection.flush() {
            debug!(%e, "Wayland flush during teardown failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_list_insert_find_and_remove() {
        let mut globals = GlobalList::default();
        globals.insert(GlobalInfo {
            name: 1,
            interface: "wl_compositor".to_string(),
            version: 6,
        });
        globals.insert(GlobalInfo {
            name: 2,
            interface: "zwp_linux_dmabuf_v1".to_string(),
            version: 3,
        });

        assert!(globals.has("wl_compositor"));
        assert_eq!(globals.version("wl_compositor"), 6);
        assert_eq!(globals.version("wl_shm"), 0);
        assert_eq!(globals.len(), 2);

        // Re-inserting the same name updates instead of duplicating.
        globals.insert(GlobalInfo {
            name: 1,
            interface: "wl_compositor".to_string(),
            version: 4,
        });
        assert_eq!(globals.len(), 2);
        assert_eq!(globals.version("wl_compositor"), 4);

        globals.remove(1);
        assert!(!globals.has("wl_compositor"));
        assert_eq!(globals.len(), 1);
    }

    #[test]
    fn modifier_reconstruction_is_lossless() {
        let modifier: u64 = 0x0100_0000_0000_0002;
        let hi = (modifier >> 32) as u32;
        let lo = (modifier & 0xFFFF_FFFF) as u32;
        assert_eq!(modifier_from_parts(hi, lo), modifier);
    }

    #[test]
    fn wayland_connection_state_is_consistent() {
        // Without a live compositor the connection must fail cleanly; with one
        // it must succeed and report detected capabilities. Either outcome is
        // valid, but the resulting state must be consistent.
        match WaylandConnection::connect() {
            Ok(conn) => {
                assert!(conn.is_connected());
                let caps = conn.caps();
                assert!(caps.detected);
                assert_eq!(caps.has_compositor, conn.compositor().is_some());
                assert_eq!(caps.has_linux_dmabuf, conn.dmabuf().is_some());
            }
            Err(e) => {
                assert!(
                    matches!(
                        e,
                        GraphicsBridgeError::WaylandConnectionFailed(_)
                            | GraphicsBridgeError::WaylandProtocolError(_)
                    ),
                    "unexpected error variant: {e:?}"
                );
            }
        }
    }
}
