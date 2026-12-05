//! Inter-process communication for MAI components

use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::{RwLock, mpsc, oneshot};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use super::{MaiError, MaiResult};

/// IPC message types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcMessage {
    /// Request a response
    Request {
        id: u64,
        method: String,
        params: serde_json::Value,
    },
    /// Response to a request
    Response {
        id: u64,
        result: Option<serde_json::Value>,
        error: Option<String>,
    },
    /// Event notification (no response expected)
    Event {
        event_type: String,
        payload: serde_json::Value,
    },
    /// Heartbeat/ping
    Ping {
        timestamp: u64,
    },
    Pong {
        timestamp: u64,
    },
}

/// IPC connection traits
pub trait IpcConnection: Send + Sync {
    fn send(&mut self, msg: IpcMessage) -> Result<(), crate::MaiError>;
    fn receive(&mut self) -> Option<IpcMessage>;
    fn is_connected(&self) -> bool;
    fn close(&mut self) -> Result<(), crate::MaiError>;
}

/// Unix domain socket connection
#[cfg(unix)]
pub struct UnixSocketConnection {
    stream: std::os::unix::net::UnixStream,
    buffer: Vec<u8>,
}

#[cfg(unix)]
impl IpcConnection for UnixSocketConnection {
    fn send(&mut self, msg: IpcMessage) -> Result<(), crate::MaiError> {
        let data = serde_json::to_vec(&msg).map_err(|e| super::MaiError::SerializationError(e))?;

        // Write length prefix + data
        let len = (data.len() as u32).to_le_bytes();
        use std::io::Write;
        self.stream.write_all(&len)?;
        self.stream.write_all(&data)?;
        Ok(())
    }

    fn receive(&mut self) -> Option<IpcMessage> {
        // Read length prefix
        let mut len_buf = [0u8; 4];
        if std::io::Read::read_exact(&mut self.stream, &mut len_buf).is_err() {
            return None;
        }
        let len = u32::from_le_bytes(len_buf) as usize;

        let mut data = vec![0u8; len];
        if std::io::Read::read_exact(&mut self.stream, &mut data).is_err() {
            return None;
        }

        serde_json::from_slice(&data).ok()
    }

    fn is_connected(&self) -> bool {
        true // Simplified
    }

    fn close(&mut self) -> Result<(), crate::MaiError> {
        self.stream
            .shutdown(std::net::Shutdown::Both)
            .map_err(|e| super::MaiError::IpcError(e))
    }
}

/// IPC client for communicating with MAI services
pub struct IpcClient {
    connection: Arc<std::sync::Mutex<Box<dyn IpcConnection>>>,
    pending_requests:
        std::sync::Arc<parking_lot::RwLock<HashMap<u64, oneshot::Sender<IpcMessage>>>>,
    next_request_id: AtomicU64,
}

impl IpcClient {
    pub fn new(connection: Box<dyn IpcConnection>) -> Self {
        Self {
            connection: Arc::new(std::sync::Mutex::new(connection)),
            pending_requests: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            next_request_id: AtomicU64::new(1),
        }
    }

    pub fn connect_unix(socket_path: &str) -> Result<Self, crate::MaiError> {
        #[cfg(unix)]
        {
            let stream = std::os::unix::net::UnixStream::connect(socket_path)
                .map_err(|e| crate::MaiError::IpcError(e))?;
            let conn = UnixSocketConnection {
                stream,
                buffer: Vec::new(),
            };
            Ok(Self::new(Box::new(conn)))
        }
        #[cfg(not(unix))]
        {
            Err(crate::MaiError::ConfigError(
                "Unix sockets not supported on this platform".to_string(),
            ))
        }
    }

    /// Send a request and wait for response
    pub async fn request(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, crate::MaiError> {
        let id = self.next_request_id.fetch_add(1, Ordering::Relaxed);

        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending_requests.write().insert(id, tx);

        let msg = IpcMessage::Request {
            id,
            method: method.to_string(),
            params: params.clone(),
        };

        {
            let mut conn = self.connection.lock().unwrap();
            conn.send(IpcMessage::Request {
                id,
                method: method.to_string(),
                params,
            })?;
        }

        // Wait for response with timeout
        match tokio::time::timeout(std::time::Duration::from_secs(30), rx).await {
            Ok(Ok(response)) => match response {
                IpcMessage::Response { result, error, .. } => {
                    if let Some(error) = error {
                        Err(crate::MaiError::ConfigError(error))
                    } else {
                        Ok(result.unwrap_or(serde_json::Value::Null))
                    }
                }
                _ => Err(crate::MaiError::ConfigError(
                    "Unexpected response type".to_string(),
                )),
            },
            Ok(Err(_)) => Err(crate::MaiError::ConfigError("Request timeout".to_string())),
            Err(_) => Err(crate::MaiError::ConfigError("Channel closed".to_string())),
        }
    }

    pub fn send_event(
        &self,
        event_type: &str,
        payload: serde_json::Value,
    ) -> Result<(), crate::MaiError> {
        let msg = IpcMessage::Event {
            event_type: event_type.to_string(),
            payload,
        };
        let mut conn = self.connection.lock().unwrap();
        conn.send(msg)
    }

    pub fn close(&mut self) -> Result<(), crate::MaiError> {
        let mut conn = self.connection.lock().unwrap();
        conn.close()
    }
}
