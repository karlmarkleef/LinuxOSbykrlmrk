//! Hyprland IPC client for MAI Window Bridge
//!
//! Real Hyprland IPC over Unix domain socket. Connects to the Hyprland
//! compositor's socket, sends commands, and subscribes to events.
//!
//! Socket path: `$HYPRLAND_INSTANCE_SIGNATURE` determines the instance
//! directory under `/run/user/<UID>/hypr/`. The `.socket.sock` file inside
//! that directory is the IPC endpoint.
//!
//! Protocol: send `<command>\n`, receive `<reply>\n`.
//! Subscription: send `subscript <event>\n`, receive async event lines.

use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::{RwLock, mpsc};
use tracing::{debug, error, info, warn};

/// Hyprland IPC error
#[derive(Debug, thiserror::Error)]
pub enum HyprlandIPCError {
    #[error("Hyprland socket not found: {0}")]
    SocketNotFound(String),

    #[error("Hyprland connection failed: {0}")]
    ConnectionFailed(String),

    #[error("Hyprland command failed: {0}")]
    CommandFailed(String),

    #[error("Hyprland IPC error: {0}")]
    IPCError(String),

    #[error("Hyprland disconnected")]
    Disconnected,
}

/// Hyprland socket instance information
#[derive(Debug, Clone)]
pub struct HyprlandInstance {
    pub signature: String,
    pub socket_path: PathBuf,
}

/// Hyprland event types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum HyprlandEvent {
    WindowOpen { address: String },
    WindowClose { address: String },
    ActiveWindow { address: String },
    Workspace { id: i32 },
    Fullscreen { address: String, state: i32 },
    MoveWindow { address: String, workspace: i32 },
    ChangeWindowTitle { address: String, title: String },
    Other { raw: String },
}

/// Hyprland IPC client
pub struct HyprlandIPC {
    instance: Option<HyprlandInstance>,
    stream: Arc<RwLock<Option<StdUnixStream>>>,
    running: Arc<AtomicBool>,
}

impl HyprlandIPC {
    /// Create a new Hyprland IPC client, auto-detecting the instance from
    /// `$HYPRLAND_INSTANCE_SIGNATURE`.
    pub fn new() -> Result<Self, HyprlandIPCError> {
        let instance = Self::detect_instance()?;
        Ok(Self {
            instance: Some(instance),
            stream: Arc::new(RwLock::new(None)),
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Create a new Hyprland IPC client with a specific instance signature.
    pub fn with_instance(signature: &str) -> Result<Self, HyprlandIPCError> {
        let uid = std::process::id();
        let socket_path =
            PathBuf::from(format!("/run/user/{}/hypr/{}/.socket.sock", uid, signature));
        if !socket_path.exists() {
            return Err(HyprlandIPCError::SocketNotFound(format!("{socket_path:?}")));
        }
        Ok(Self {
            instance: Some(HyprlandInstance {
                signature: signature.to_string(),
                socket_path,
            }),
            stream: Arc::new(RwLock::new(None)),
            running: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Auto-detect the Hyprland instance from environment variables.
    fn detect_instance() -> Result<HyprlandInstance, HyprlandIPCError> {
        let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").map_err(|_| {
            HyprlandIPCError::SocketNotFound("HYPRLAND_INSTANCE_SIGNATURE not set".to_string())
        })?;

        let uid = std::process::id();
        let socket_path =
            PathBuf::from(format!("/run/user/{}/hypr/{}/.socket.sock", uid, signature));

        if !socket_path.exists() {
            return Err(HyprlandIPCError::SocketNotFound(format!("{socket_path:?}")));
        }

        Ok(HyprlandInstance {
            signature,
            socket_path,
        })
    }

    /// Returns the detected instance signature, if any.
    pub fn instance_signature(&self) -> Option<&str> {
        self.instance.as_ref().map(|i| i.signature.as_str())
    }

    /// Connect to the Hyprland IPC socket.
    pub async fn connect(&self) -> Result<(), HyprlandIPCError> {
        let instance = self.instance.as_ref().ok_or_else(|| {
            HyprlandIPCError::SocketNotFound("no Hyprland instance detected".to_string())
        })?;

        let std_stream = StdUnixStream::connect(&instance.socket_path)
            .map_err(|e| HyprlandIPCError::ConnectionFailed(format!("{e}")))?;

        let mut stream_lock = self.stream.write().await;
        *stream_lock = Some(std_stream);
        info!("Connected to Hyprland IPC at {:?}", instance.socket_path);
        Ok(())
    }

    /// Send a command to Hyprland and receive the reply.
    pub async fn send_command(&self, command: &str) -> Result<String, HyprlandIPCError> {
        let std_stream = {
            let guard = self.stream.read().await;
            guard
                .as_ref()
                .ok_or_else(|| HyprlandIPCError::Disconnected)?
                .try_clone()
                .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?
        };

        let tokio_stream = UnixStream::from_std(std_stream)
            .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?;

        let (mut reader, mut writer) = tokio_stream.into_split();

        use tokio::io::AsyncWriteExt;
        writer
            .write_all(format!("{command}\n").as_bytes())
            .await
            .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?;
        writer
            .flush()
            .await
            .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?;

        let mut reader = BufReader::new(reader);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .await
            .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?;

        if line.is_empty() {
            return Err(HyprlandIPCError::Disconnected);
        }

        Ok(line.trim_end().to_string())
    }

    /// Subscribe to a Hyprland event stream.
    ///
    /// The callback is invoked for each event line received.
    pub async fn subscribe(
        &self,
        event: &str,
        mut callback: impl FnMut(HyprlandEvent) + Send + 'static,
    ) -> Result<(), HyprlandIPCError> {
        // Send subscription command
        self.send_command(&format!("subscript {event}")).await?;

        // Get stream for reading events
        let std_stream = {
            let guard = self.stream.read().await;
            guard
                .as_ref()
                .ok_or_else(|| HyprlandIPCError::Disconnected)?
                .try_clone()
                .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?
        };

        let tokio_stream = UnixStream::from_std(std_stream)
            .map_err(|e| HyprlandIPCError::IPCError(format!("{e}")))?;

        self.running.store(true, Ordering::Relaxed);

        let reader = BufReader::new(tokio_stream);
        let mut lines = reader.lines();
        let running = self.running.clone();

        tokio::spawn(async move {
            while running.load(Ordering::Relaxed) {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        if let Some(event) = parse_hyprland_event(&line) {
                            callback(event);
                        } else {
                            debug!("Unparsed Hyprland event: {line}");
                        }
                    }
                    Ok(None) => {
                        info!("Hyprland IPC stream ended");
                        break;
                    }
                    Err(e) => {
                        error!("Hyprland IPC read error: {e}");
                        break;
                    }
                }
            }
        });

        Ok(())
    }

    /// Stop the IPC client and event processing.
    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

/// Dispatch a command to Hyprland (e.g., "focuswindow", "kill", "movewindow").
pub async fn dispatch_command(
    ipc: &HyprlandIPC,
    command: &str,
) -> Result<String, HyprlandIPCError> {
    ipc.send_command(&format!("dispatch {command}")).await
}

/// Get a Hyprland configuration option.
pub async fn get_option(ipc: &HyprlandIPC, option: &str) -> Result<String, HyprlandIPCError> {
    ipc.send_command(&format!("getoption {option}")).await
}

/// Parse a raw Hyprland event line into a structured event.
///
/// Hyprland event lines are like: `event>>data` where data may be JSON
/// or plain text.
pub fn parse_hyprland_event(line: &str) -> Option<HyprlandEvent> {
    let mut parts = line.splitn(2, ">>");
    let event_name = parts.next().unwrap_or(line).trim();
    let data = parts.next().unwrap_or("").trim();

    match event_name {
        "window" => {
            // Format: window>>open>>0x123 or window>>close>>0x123
            let sub_parts: Vec<&str> = data.splitn(2, ">>").collect();
            if sub_parts.len() == 2 {
                match sub_parts[0] {
                    "open" => Some(HyprlandEvent::WindowOpen {
                        address: sub_parts[1].to_string(),
                    }),
                    "close" => Some(HyprlandEvent::WindowClose {
                        address: sub_parts[1].to_string(),
                    }),
                    _ => None,
                }
            } else {
                None
            }
        }
        "activewindow" => Some(HyprlandEvent::ActiveWindow {
            address: data.to_string(),
        }),
        "workspace" => {
            // Format: workspace>>{"id":1}
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(id) = val.get("id").and_then(|v| v.as_i64()) {
                    Some(HyprlandEvent::Workspace { id: id as i32 })
                } else {
                    None
                }
            } else {
                None
            }
        }
        "fullscreen" => {
            // Format: fullscreen>>0x123>>1
            let sub_parts: Vec<&str> = data.splitn(2, ">>").collect();
            if sub_parts.len() == 2 {
                Some(HyprlandEvent::Fullscreen {
                    address: sub_parts[0].to_string(),
                    state: sub_parts[1].parse().unwrap_or(0),
                })
            } else {
                None
            }
        }
        "movewindow" => {
            // Format: movewindow>>0x123>>1
            let sub_parts: Vec<&str> = data.splitn(2, ">>").collect();
            if sub_parts.len() == 2 {
                Some(HyprlandEvent::MoveWindow {
                    address: sub_parts[0].to_string(),
                    workspace: sub_parts[1].parse().unwrap_or(0),
                })
            } else {
                None
            }
        }
        _ => Some(HyprlandEvent::Other {
            raw: format!("{event_name}>>{data}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hyprland_event_window_open() {
        let line = "window>>open>>0x123";
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(event, HyprlandEvent::WindowOpen { .. }));
        if let HyprlandEvent::WindowOpen { address } = event {
            assert_eq!(address, "0x123");
        } else {
            panic!("Expected WindowOpen");
        }
    }

    #[test]
    fn test_parse_hyprland_event_window_close() {
        let line = "window>>close>>0x123";
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(event, HyprlandEvent::WindowClose { .. }));
        if let HyprlandEvent::WindowClose { address } = event {
            assert_eq!(address, "0x123");
        } else {
            panic!("Expected WindowClose");
        }
    }

    #[test]
    fn test_parse_hyprland_event_activewindow() {
        let line = "activewindow>>0x123";
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(event, HyprlandEvent::ActiveWindow { .. }));
        if let HyprlandEvent::ActiveWindow { address } = event {
            assert_eq!(address, "0x123");
        } else {
            panic!("Expected ActiveWindow");
        }
    }

    #[test]
    fn test_parse_hyprland_event_workspace() {
        let line = r#"workspace>>{"id":1}"#;
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(event, HyprlandEvent::Workspace { id: 1 }));
    }

    #[test]
    fn test_parse_hyprland_event_fullscreen() {
        let line = "fullscreen>>0x123>>1";
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(
            event,
            HyprlandEvent::Fullscreen {
                address: ref addr,
                state: 1
            } if addr == "0x123"
        ));
    }

    #[test]
    fn test_parse_hyprland_event_movewindow() {
        let line = "movewindow>>0x123>>1";
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(event, HyprlandEvent::MoveWindow { .. }));
        if let HyprlandEvent::MoveWindow { address, workspace } = event {
            assert_eq!(address, "0x123");
            assert_eq!(workspace, 1);
        } else {
            panic!("Expected MoveWindow");
        }
    }

    #[test]
    fn test_parse_hyprland_event_other() {
        let line = "someunknown>>data";
        let event = parse_hyprland_event(line).unwrap();
        assert!(matches!(event, HyprlandEvent::Other { .. }));
        if let HyprlandEvent::Other { raw } = event {
            assert_eq!(raw, "someunknown>>data");
        } else {
            panic!("Expected Other");
        }
    }
}
