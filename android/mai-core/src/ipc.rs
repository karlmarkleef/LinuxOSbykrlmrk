//! Inter-process communication for MAI components

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use anyhow::Result;
use parking_lot::Mutex as ParkingMutex;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Mutex as AsyncMutex, oneshot};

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

/// Maximum framed IPC message size (4 MiB) to prevent unbounded allocation
/// from untrusted wire length prefixes.
pub const MAX_IPC_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

/// Default request timeout for [`IpcClient::request`].
pub const DEFAULT_IPC_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Resolve the default per-user IPC socket path: `$XDG_RUNTIME_DIR/mai/ipc.sock`.
///
/// Falls back to `/run/user/<euid>/mai/ipc.sock` on Unix when `XDG_RUNTIME_DIR`
/// is unset or not an absolute path.
pub fn default_socket_path() -> PathBuf {
    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let path = PathBuf::from(runtime_dir);
        if path.is_absolute()
            && !path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return path.join("mai").join("ipc.sock");
        }
    }
    #[cfg(unix)]
    {
        // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/run/user/{uid}/mai/ipc.sock"))
    }
    #[cfg(not(unix))]
    {
        dirs::runtime_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mai")
            .join("ipc.sock")
    }
}

/// Write a single length-prefixed JSON IPC frame asynchronously.
pub async fn write_frame<W>(writer: &mut W, msg: &IpcMessage) -> Result<(), crate::MaiError>
where
    W: AsyncWrite + Unpin,
{
    let data = serde_json::to_vec(msg).map_err(crate::MaiError::SerializationError)?;
    if data.len() > MAX_IPC_MESSAGE_BYTES {
        return Err(crate::MaiError::ConfigError(format!(
            "IPC message size {} exceeds {} byte limit",
            data.len(),
            MAX_IPC_MESSAGE_BYTES
        )));
    }
    let len = u32::try_from(data.len())
        .map_err(|_| crate::MaiError::ConfigError("IPC message exceeds u32 frame length".into()))?
        .to_le_bytes();
    writer.write_all(&len).await?;
    writer.write_all(&data).await?;
    writer.flush().await?;
    Ok(())
}

/// Read a single length-prefixed JSON IPC frame asynchronously.
///
/// Returns `Ok(None)` on clean EOF at a frame boundary. Rejects zero-length or
/// oversized frames without allocating unbounded memory.
pub async fn read_frame<R>(reader: &mut R) -> Result<Option<IpcMessage>, crate::MaiError>
where
    R: AsyncRead + Unpin,
{
    let mut len_buf = [0u8; 4];
    let mut read_so_far = 0usize;
    while read_so_far < 4 {
        let n = reader.read(&mut len_buf[read_so_far..]).await?;
        if n == 0 {
            if read_so_far == 0 {
                return Ok(None);
            }
            return Err(crate::MaiError::IpcError(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "truncated IPC frame length prefix",
            )));
        }
        read_so_far += n;
    }

    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_IPC_MESSAGE_BYTES {
        return Err(crate::MaiError::ConfigError(format!(
            "invalid IPC frame length {len} (allowed 1..={MAX_IPC_MESSAGE_BYTES})"
        )));
    }

    let mut data = vec![0u8; len];
    reader.read_exact(&mut data).await?;
    let msg = serde_json::from_slice(&data).map_err(crate::MaiError::SerializationError)?;
    Ok(Some(msg))
}

/// Synchronous Unix domain socket connection
#[cfg(unix)]
pub struct UnixSocketConnection {
    stream: std::os::unix::net::UnixStream,
    connected: bool,
}

#[cfg(unix)]
impl UnixSocketConnection {
    /// Wrap an existing blocking Unix socket stream.
    pub fn new(stream: std::os::unix::net::UnixStream) -> Self {
        Self {
            stream,
            connected: true,
        }
    }
}

#[cfg(unix)]
impl IpcConnection for UnixSocketConnection {
    fn send(&mut self, msg: IpcMessage) -> Result<(), crate::MaiError> {
        let data = serde_json::to_vec(&msg).map_err(super::MaiError::SerializationError)?;
        if data.len() > MAX_IPC_MESSAGE_BYTES {
            return Err(super::MaiError::ConfigError(format!(
                "IPC message size {} exceeds {} byte limit",
                data.len(),
                MAX_IPC_MESSAGE_BYTES
            )));
        }

        // Write length prefix + data
        let len = (data.len() as u32).to_le_bytes();
        self.stream.write_all(&len)?;
        self.stream.write_all(&data)?;
        Ok(())
    }

    fn receive(&mut self) -> Option<IpcMessage> {
        // Read length prefix
        let mut len_buf = [0u8; 4];
        if std::io::Read::read_exact(&mut self.stream, &mut len_buf).is_err() {
            self.connected = false;
            return None;
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        if len == 0 || len > MAX_IPC_MESSAGE_BYTES {
            return None;
        }

        let mut data = vec![0u8; len];
        if std::io::Read::read_exact(&mut self.stream, &mut data).is_err() {
            self.connected = false;
            return None;
        }

        serde_json::from_slice(&data).ok()
    }

    fn is_connected(&self) -> bool {
        self.connected
    }

    fn close(&mut self) -> Result<(), crate::MaiError> {
        self.connected = false;
        self.stream
            .shutdown(std::net::Shutdown::Both)
            .map_err(super::MaiError::IpcError)
    }
}

/// Asynchronous IPC client for communicating with MAI services over Unix
/// domain sockets.
///
/// Uses a split `tokio::net::UnixStream` with a dedicated background reader
/// dispatch task so `request()` receives responses concurrently without
/// deadlocking on a shared lock.
#[cfg(unix)]
pub struct IpcClient {
    writer: Arc<AsyncMutex<Option<tokio::net::unix::OwnedWriteHalf>>>,
    pending_requests: Arc<ParkingMutex<HashMap<u64, oneshot::Sender<IpcMessage>>>>,
    next_request_id: AtomicU64,
    connected: Arc<AtomicBool>,
    reader_task: ParkingMutex<Option<tokio::task::JoinHandle<()>>>,
}

#[cfg(unix)]
impl IpcClient {
    /// Wrap a connected async Unix stream and start its background reader loop.
    pub fn from_unix_stream(stream: tokio::net::UnixStream) -> Self {
        let (mut reader, write_half) = stream.into_split();
        let writer = Arc::new(AsyncMutex::new(Some(write_half)));
        let pending_requests: Arc<ParkingMutex<HashMap<u64, oneshot::Sender<IpcMessage>>>> =
            Arc::new(ParkingMutex::new(HashMap::new()));
        let connected = Arc::new(AtomicBool::new(true));

        let reader_pending = Arc::clone(&pending_requests);
        let reader_connected = Arc::clone(&connected);
        let reader_writer = Arc::clone(&writer);

        let handle = tokio::spawn(async move {
            loop {
                match read_frame(&mut reader).await {
                    Ok(Some(msg)) => match msg {
                        IpcMessage::Response { id, .. } => {
                            let sender = reader_pending.lock().remove(&id);
                            if let Some(tx) = sender {
                                let _ = tx.send(msg);
                            }
                        }
                        IpcMessage::Ping { timestamp } => {
                            let mut guard = reader_writer.lock().await;
                            if let Some(write_half) = guard.as_mut() {
                                let _ =
                                    write_frame(write_half, &IpcMessage::Pong { timestamp }).await;
                            }
                        }
                        IpcMessage::Event { event_type, .. } => {
                            tracing::debug!(event_type = %event_type, "received MAI IPC event");
                        }
                        IpcMessage::Pong { .. } | IpcMessage::Request { .. } => {}
                    },
                    Ok(None) => {
                        tracing::debug!("MAI IPC stream closed by peer");
                        break;
                    }
                    Err(error) => {
                        tracing::warn!("MAI IPC reader stopped on error: {error}");
                        break;
                    }
                }
            }

            reader_connected.store(false, Ordering::SeqCst);
            // Drop all pending waiters so in-flight requests fail promptly
            // instead of hanging until timeout.
            reader_pending.lock().clear();
        });

        Self {
            writer,
            pending_requests,
            next_request_id: AtomicU64::new(1),
            connected,
            reader_task: ParkingMutex::new(Some(handle)),
        }
    }

    /// Connect to a Unix domain socket path (or Linux `@name` abstract socket).
    pub async fn connect_unix<P: AsRef<Path>>(socket_path: P) -> Result<Self, crate::MaiError> {
        let path = socket_path.as_ref();
        #[cfg(target_os = "linux")]
        if let Some(text) = path.to_str()
            && let Some(abstract_name) = text.strip_prefix('@')
        {
            use std::os::linux::net::SocketAddrExt;
            let name = abstract_name.to_owned();
            let std_stream = tokio::task::spawn_blocking(move || {
                let addr = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes())?;
                let stream = std::os::unix::net::UnixStream::connect_addr(&addr)?;
                stream.set_nonblocking(true)?;
                Ok::<_, std::io::Error>(stream)
            })
            .await
            .map_err(|error| {
                crate::MaiError::IpcError(std::io::Error::other(format!(
                    "abstract socket connect task failed: {error}"
                )))
            })??;
            let stream = tokio::net::UnixStream::from_std(std_stream)?;
            return Ok(Self::from_unix_stream(stream));
        }

        let stream = tokio::net::UnixStream::connect(path)
            .await
            .map_err(crate::MaiError::IpcError)?;
        Ok(Self::from_unix_stream(stream))
    }

    /// Connect to the default per-user MAI IPC socket (`$XDG_RUNTIME_DIR/mai/ipc.sock`).
    pub async fn connect_default() -> Result<Self, crate::MaiError> {
        Self::connect_unix(default_socket_path()).await
    }

    /// Return whether the underlying IPC connection is still open.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    /// Send a request and wait for its correlated response with the default timeout.
    pub async fn request(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, crate::MaiError> {
        self.request_with_timeout(method, params, DEFAULT_IPC_REQUEST_TIMEOUT)
            .await
    }

    /// Send a request and wait for its correlated response within `request_timeout`.
    pub async fn request_with_timeout(
        &self,
        method: &str,
        params: serde_json::Value,
        request_timeout: Duration,
    ) -> Result<serde_json::Value, crate::MaiError> {
        if !self.is_connected() {
            return Err(crate::MaiError::IpcError(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "IPC client is not connected",
            )));
        }

        let id = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending_requests.lock().insert(id, tx);

        let send_result = {
            let mut guard = self.writer.lock().await;
            match guard.as_mut() {
                Some(write_half) => {
                    write_frame(
                        write_half,
                        &IpcMessage::Request {
                            id,
                            method: method.to_string(),
                            params,
                        },
                    )
                    .await
                }
                None => Err(crate::MaiError::IpcError(std::io::Error::new(
                    std::io::ErrorKind::NotConnected,
                    "IPC client writer is closed",
                ))),
            }
        };

        if let Err(error) = send_result {
            self.pending_requests.lock().remove(&id);
            return Err(error);
        }

        match tokio::time::timeout(request_timeout, rx).await {
            Ok(Ok(IpcMessage::Response { result, error, .. })) => {
                if let Some(error) = error {
                    Err(crate::MaiError::ConfigError(error))
                } else {
                    Ok(result.unwrap_or(serde_json::Value::Null))
                }
            }
            Ok(Ok(_)) => Err(crate::MaiError::ConfigError(
                "Unexpected response type".to_string(),
            )),
            Ok(Err(_)) => {
                self.pending_requests.lock().remove(&id);
                Err(crate::MaiError::IpcError(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "IPC connection closed before response arrived",
                )))
            }
            Err(_) => {
                self.pending_requests.lock().remove(&id);
                Err(crate::MaiError::Timeout("Request timeout".to_string()))
            }
        }
    }

    /// Send an asynchronous fire-and-forget event message.
    pub async fn send_event(
        &self,
        event_type: &str,
        payload: serde_json::Value,
    ) -> Result<(), crate::MaiError> {
        let mut guard = self.writer.lock().await;
        let Some(write_half) = guard.as_mut() else {
            return Err(crate::MaiError::IpcError(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "IPC client writer is closed",
            )));
        };
        write_frame(
            write_half,
            &IpcMessage::Event {
                event_type: event_type.to_string(),
                payload,
            },
        )
        .await
    }

    /// Close the connection and stop the background reader task cleanly.
    pub async fn close(&self) -> Result<(), crate::MaiError> {
        self.connected.store(false, Ordering::SeqCst);
        let mut guard = self.writer.lock().await;
        let shutdown_result = if let Some(mut write_half) = guard.take() {
            write_half
                .shutdown()
                .await
                .map_err(crate::MaiError::IpcError)
        } else {
            Ok(())
        };
        drop(guard);

        if let Some(handle) = self.reader_task.lock().take() {
            handle.abort();
        }
        self.pending_requests.lock().clear();
        shutdown_result
    }
}

#[cfg(unix)]
impl Drop for IpcClient {
    fn drop(&mut self) {
        self.connected.store(false, Ordering::SeqCst);
        if let Some(handle) = self.reader_task.lock().take() {
            handle.abort();
        }
        self.pending_requests.lock().clear();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    #[test]
    fn unix_ipc_rejects_oversized_length_prefix_without_allocating() {
        let (mut writer, reader) = UnixStream::pair().expect("UnixStream::pair");
        let oversized = (MAX_IPC_MESSAGE_BYTES as u32 + 1).to_le_bytes();
        writer.write_all(&oversized).expect("write length");

        let mut conn = UnixSocketConnection::new(reader);
        assert!(conn.receive().is_none());
    }

    #[test]
    fn unix_ipc_roundtrips_ping_message() {
        let (left, right) = UnixStream::pair().expect("UnixStream::pair");
        let mut sender = UnixSocketConnection::new(left);
        let mut receiver = UnixSocketConnection::new(right);
        sender.send(IpcMessage::Ping { timestamp: 42 }).unwrap();
        match receiver.receive() {
            Some(IpcMessage::Ping { timestamp }) => assert_eq!(timestamp, 42),
            other => panic!("expected Ping(42), got {other:?}"),
        }
    }

    #[test]
    fn default_socket_path_uses_per_user_location() {
        let path = default_socket_path();
        assert!(path.is_absolute());
        assert_ne!(path, Path::new("/run/mai/ipc.sock"));
        assert!(path.ends_with("mai/ipc.sock"));
    }

    #[tokio::test]
    async fn ipc_client_roundtrips_request_response_without_deadlock() {
        let (client_stream, server_stream) =
            tokio::net::UnixStream::pair().expect("tokio UnixStream::pair");

        let server = tokio::spawn(async move {
            let (mut reader, mut writer) = server_stream.into_split();
            while let Ok(Some(msg)) = read_frame(&mut reader).await {
                if let IpcMessage::Request { id, method, params } = msg {
                    let response = match method.as_str() {
                        "echo" => IpcMessage::Response {
                            id,
                            result: Some(serde_json::json!({ "echoed": params })),
                            error: None,
                        },
                        other => IpcMessage::Response {
                            id,
                            result: None,
                            error: Some(format!("unknown method: {other}")),
                        },
                    };
                    write_frame(&mut writer, &response).await.unwrap();
                }
            }
        });

        let client = IpcClient::from_unix_stream(client_stream);
        assert!(client.is_connected());

        let reply = client
            .request_with_timeout(
                "echo",
                serde_json::json!({ "hello": "world" }),
                Duration::from_secs(2),
            )
            .await
            .expect("IPC request must receive response promptly");
        assert_eq!(reply, serde_json::json!({ "echoed": { "hello": "world" } }));

        let err = client
            .request_with_timeout("missing", serde_json::Value::Null, Duration::from_secs(2))
            .await
            .expect_err("error response must surface");
        assert!(err.to_string().contains("unknown method: missing"));

        client.close().await.expect("clean close");
        assert!(!client.is_connected());
        server.await.unwrap();
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn ipc_client_connect_unix_roundtrips_over_abstract_socket() {
        use std::os::linux::net::SocketAddrExt;

        let name = format!("mai-test-ipc-{}", uuid::Uuid::new_v4());
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
        let std_listener = std::os::unix::net::UnixListener::bind_addr(&addr).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let listener = tokio::net::UnixListener::from_std(std_listener).unwrap();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (mut reader, mut writer) = stream.into_split();
            if let Ok(Some(IpcMessage::Request { id, method, .. })) = read_frame(&mut reader).await
            {
                write_frame(
                    &mut writer,
                    &IpcMessage::Response {
                        id,
                        result: Some(serde_json::json!({ "ok": method })),
                        error: None,
                    },
                )
                .await
                .unwrap();
            }
        });

        let client = IpcClient::connect_unix(format!("@{name}")).await.unwrap();
        let reply = client
            .request_with_timeout("ping_op", serde_json::json!({}), Duration::from_secs(2))
            .await
            .unwrap();
        assert_eq!(reply, serde_json::json!({ "ok": "ping_op" }));
        client.close().await.unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn ipc_client_wakes_pending_requests_immediately_on_peer_disconnect() {
        let (client_stream, server_stream) =
            tokio::net::UnixStream::pair().expect("tokio UnixStream::pair");

        let server = tokio::spawn(async move {
            let (mut reader, _writer) = server_stream.into_split();
            let _ = read_frame(&mut reader).await;
            // Drop without replying
        });

        let client = IpcClient::from_unix_stream(client_stream);
        let err = client
            .request_with_timeout("drop_me", serde_json::Value::Null, Duration::from_secs(5))
            .await
            .expect_err("peer disconnect must fail pending request promptly");
        assert!(matches!(err, crate::MaiError::IpcError(_)));
        server.await.unwrap();
    }
}
