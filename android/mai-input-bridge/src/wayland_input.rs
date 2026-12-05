//! Wayland input handling for MAI Input Bridge
//!
//! Attempts a real connection to the Wayland display. Seat/keyboard/pointer/
//! touch event dispatch is future work; this module deliberately does not
//! poll or fabricate physical input events.

use super::{InputBridgeError, InputEvent};
use tracing::{info, warn};
use wayland_client::Connection;

/// Wayland input handler.
///
/// Holds a real `wayland_client::Connection` when one could be established,
/// otherwise represents a disconnected/degraded state.
pub struct WaylandInputHandler {
    connection: Option<Connection>,
}

impl WaylandInputHandler {
    /// Attempt a real connection to the Wayland display via the environment
    /// (`WAYLAND_DISPLAY` / `WAYLAND_SOCKET`).
    ///
    /// Returns [`InputBridgeError::WaylandConnectionFailed`] when no
    /// compositor/socket is available — this is an honest failure, not a fake
    /// connection.
    pub fn new() -> Result<Self, InputBridgeError> {
        match Connection::connect_to_env() {
            Ok(conn) => {
                info!("Connected to Wayland display");
                Ok(Self {
                    connection: Some(conn),
                })
            }
            Err(e) => Err(InputBridgeError::WaylandConnectionFailed(format!(
                "failed to connect to Wayland display: {e}"
            ))),
        }
    }

    /// Poll for input events from the Wayland seat.
    ///
    /// Seat listeners (keyboard, pointer, touch, gesture) are not yet bound,
    /// so this returns no events rather than fabricating input. This is
    /// intentional: a normal Wayland client cannot observe global physical
    /// input, and no fake global input polling API is implemented.
    pub async fn poll_events(&self) -> Result<Vec<InputEvent>, InputBridgeError> {
        let _ = &self.connection;
        Ok(Vec::new())
    }
}
