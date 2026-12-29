//! Per-user MAI package service and versioned JSON-lines client.
//!
//! The socket is private to the current user under `$XDG_RUNTIME_DIR/mai/`.
//! Each connection carries one JSON request and receives one JSON response.

#[cfg(unix)]
mod unix_service {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use anyhow::{Context, Result, bail};
    use mai_package_manager::{
        MaiPackageService, MaiPackageServiceConfig, PackageBackend, WaydroidValidationBackend,
    };
    use mai_waydroid_adapter::WaydroidAdapterConfig;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::signal::unix::{SignalKind, signal};
    use tokio::task::JoinSet;
    use tracing::{debug, error, info, warn};

    const PROTOCOL_VERSION: u32 = 1;
    const MAX_REQUEST_BYTES: usize = 64 * 1024;
    const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
    const MAX_REQUEST_ID_BYTES: usize = 128;
    const SHUTDOWN_DRAIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

    fn env_timeout_secs(name: &str, default_secs: u64, min_secs: u64, max_secs: u64) -> u64 {
        std::env::var(name)
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(|secs| secs.clamp(min_secs, max_secs))
            .unwrap_or(default_secs)
    }

    fn sanitize_for_log(input: &str) -> String {
        input
            .chars()
            .map(|ch| {
                if ch.is_control()
                    || matches!(
                        ch,
                        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                    )
                {
                    ' '
                } else {
                    ch
                }
            })
            .take(256)
            .collect()
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum SocketEndpoint {
        Filesystem(PathBuf),
        #[cfg(target_os = "linux")]
        Abstract(String),
    }

    impl std::fmt::Display for SocketEndpoint {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Filesystem(path) => write!(f, "{}", path.display()),
                #[cfg(target_os = "linux")]
                Self::Abstract(name) => write!(f, "@{name}"),
            }
        }
    }

    #[derive(Debug, Deserialize)]
    #[serde(tag = "op", rename_all = "snake_case")]
    enum Operation {
        Status,
        Diagnostics,
        Inspect {
            apk_path: PathBuf,
        },
        Install {
            apk_path: PathBuf,
            reviewed_package_name: String,
            reviewed_sha256: String,
            #[serde(default)]
            reviewed_signer_sha256: Option<String>,
            #[serde(default)]
            approved_permissions: Vec<String>,
        },
        Update {
            apk_path: PathBuf,
            reviewed_package_name: String,
            reviewed_sha256: String,
            #[serde(default)]
            reviewed_signer_sha256: Option<String>,
            #[serde(default)]
            approved_permissions: Vec<String>,
        },
        Uninstall {
            package_name: String,
        },
        Verify {
            package_name: String,
        },
        Launch {
            package_name: String,
        },
        ShowFullUi,
        ListInstalled,
        Reconcile,
        Shutdown,
    }

    #[derive(Debug, Deserialize)]
    struct Request {
        protocol: u32,
        request_id: String,
        #[serde(flatten)]
        operation: Operation,
    }

    #[derive(Debug, Serialize)]
    struct Response {
        protocol: u32,
        request_id: String,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<ResponseError>,
    }

    #[derive(Debug, Serialize)]
    struct ResponseError {
        code: &'static str,
        message: String,
    }

    struct SocketPathGuard(Option<PathBuf>);

    impl SocketPathGuard {
        fn cleanup(&mut self) -> Result<()> {
            if let Some(path) = self.0.take()
                && let Err(error) = std::fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                return Err(error).with_context(|| format!("remove MAI socket {}", path.display()));
            }
            Ok(())
        }
    }

    impl Drop for SocketPathGuard {
        fn drop(&mut self) {
            if let Err(error) = self.cleanup() {
                warn!("could not clean up MAI socket on drop: {error:#}");
            }
        }
    }

    fn data_dirs() -> Result<(PathBuf, PathBuf)> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .context("XDG_RUNTIME_DIR must be set for the per-user MAI socket")?;
        let runtime = require_absolute_path("XDG_RUNTIME_DIR", runtime)?;
        let state_home = match std::env::var_os("XDG_STATE_HOME") {
            Some(path) => PathBuf::from(path),
            None => std::env::var_os("HOME")
                .map(PathBuf::from)
                .context("HOME or XDG_STATE_HOME must be set")?
                .join(".local/state"),
        };
        let state_home = require_absolute_path("XDG_STATE_HOME/HOME", state_home)?;
        Ok((runtime.join("mai"), state_home.join("mai")))
    }

    struct ServiceInstanceLock(Option<std::fs::File>);

    impl Drop for ServiceInstanceLock {
        fn drop(&mut self) {
            if let Some(file) = self.0.take() {
                let _ = file.unlock();
            }
        }
    }

    fn acquire_instance_lock(lock_path: &Path) -> Result<ServiceInstanceLock> {
        if let Ok(meta) = std::fs::symlink_metadata(lock_path)
            && meta.file_type().is_symlink()
        {
            bail!(
                "refusing to use symlinked MAI service lock file {}",
                lock_path.display()
            );
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(lock_path)
            .with_context(|| format!("open MAI service lock file {}", lock_path.display()))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("secure MAI service lock file {}", lock_path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(ServiceInstanceLock(Some(file))),
            Err(std::fs::TryLockError::WouldBlock) => bail!(
                "another mai-package-service instance already holds {}",
                lock_path.display()
            ),
            Err(std::fs::TryLockError::Error(error)) => {
                Err(error).with_context(|| format!("lock MAI service file {}", lock_path.display()))
            }
        }
    }

    fn resolve_socket_endpoint_from(
        runtime_dir: &Path,
        override_value: Option<&std::ffi::OsStr>,
        allow_test_abstract: bool,
    ) -> Result<SocketEndpoint> {
        let Some(raw) = override_value else {
            return Ok(SocketEndpoint::Filesystem(
                runtime_dir.join("package-service.sock"),
            ));
        };
        if let Some(text) = raw.to_str()
            && let Some(abstract_name) = text.strip_prefix('@')
        {
            #[cfg(target_os = "linux")]
            {
                if !allow_test_abstract {
                    bail!(
                        "abstract MAI_SOCKET_PATH requires explicit test harness opt-in (MAI_ALLOW_TEST_ABSTRACT_SOCKET=1)"
                    );
                }
                if !abstract_name.starts_with("mai-test-")
                    || abstract_name.len() > 96
                    || abstract_name.bytes().any(|byte| {
                        !byte.is_ascii()
                            || byte.is_ascii_control()
                            || byte.is_ascii_whitespace()
                            || byte == b'/'
                    })
                {
                    bail!(
                        "test abstract socket name must start with 'mai-test-' and contain only printable non-whitespace ASCII"
                    );
                }
                return Ok(SocketEndpoint::Abstract(abstract_name.to_string()));
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = (abstract_name, allow_test_abstract);
                bail!("abstract Unix sockets are supported only on Linux");
            }
        }
        let path = require_absolute_path("MAI_SOCKET_PATH", PathBuf::from(raw))?;
        Ok(SocketEndpoint::Filesystem(path))
    }

    fn resolve_socket_endpoint(runtime_dir: &Path) -> Result<SocketEndpoint> {
        let allow_test_abstract =
            std::env::var("MAI_ALLOW_TEST_ABSTRACT_SOCKET").as_deref() == Ok("1");
        let override_value = std::env::var_os("MAI_SOCKET_PATH");
        resolve_socket_endpoint_from(runtime_dir, override_value.as_deref(), allow_test_abstract)
    }

    fn validate_request_id(request_id: &str) -> Result<()> {
        if request_id.is_empty()
            || request_id.len() > MAX_REQUEST_ID_BYTES
            || request_id
                .bytes()
                .any(|byte| !byte.is_ascii() || byte.is_ascii_control())
        {
            bail!("request_id must be 1..={MAX_REQUEST_ID_BYTES} printable ASCII characters");
        }
        Ok(())
    }

    fn require_absolute_path(name: &str, path: PathBuf) -> Result<PathBuf> {
        if !path.is_absolute() {
            bail!("{name} must be an absolute path");
        }
        if path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            bail!("{name} must not contain parent directory traversal ('..')");
        }
        if path
            .to_string_lossy()
            .bytes()
            .any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f)
        {
            bail!("{name} contains invalid control characters");
        }
        Ok(path)
    }

    async fn validate_ipc_apk_path(path: &Path) -> Result<()> {
        let _ = require_absolute_path("apk_path", path.to_path_buf())?;
        let meta = tokio::fs::symlink_metadata(path).await.with_context(|| {
            format!(
                "inspect APK path {}",
                sanitize_for_log(&path.to_string_lossy())
            )
        })?;
        if meta.file_type().is_symlink() {
            bail!(
                "refusing symlinked APK path {}",
                sanitize_for_log(&path.to_string_lossy())
            );
        }
        if !meta.is_file() {
            bail!(
                "APK path is not a regular file: {}",
                sanitize_for_log(&path.to_string_lossy())
            );
        }
        Ok(())
    }

    fn service_config(state_dir: PathBuf) -> MaiPackageServiceConfig {
        let staging_dir = state_dir.join("staging");
        let mut waydroid = WaydroidAdapterConfig::default();
        if let Some(path) = std::env::var_os("MAI_WAYDROID_CLI") {
            waydroid.cli_path = PathBuf::from(path);
        }
        waydroid.default_timeout = std::time::Duration::from_secs(env_timeout_secs(
            "MAI_WAYDROID_TIMEOUT_SECS",
            waydroid.default_timeout.as_secs().max(1),
            1,
            300,
        ));
        MaiPackageServiceConfig {
            state_dir,
            staging_dir,
            waydroid,
            ..Default::default()
        }
    }

    async fn read_limited_line<R: AsyncRead + Unpin>(
        reader: &mut R,
    ) -> std::io::Result<Option<Vec<u8>>> {
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = reader.read(&mut buffer).await?;
            if read == 0 {
                return if bytes.is_empty() {
                    Ok(None)
                } else {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "MAI request is incomplete (missing newline terminator)",
                    ))
                };
            }
            let newline = buffer[..read].iter().position(|byte| *byte == b'\n');
            let take = newline.map_or(read, |position| position + 1);
            if bytes.len().saturating_add(take) > MAX_REQUEST_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "MAI request exceeds the 64 KiB limit",
                ));
            }
            bytes.extend_from_slice(&buffer[..take]);
            if newline.is_some() {
                return Ok(Some(bytes));
            }
        }
    }

    async fn write_response(stream: &mut UnixStream, response: &Response) -> std::io::Result<()> {
        let mut bytes = serde_json::to_vec(response).map_err(std::io::Error::other)?;
        if bytes.len().saturating_add(1) > MAX_RESPONSE_BYTES {
            let small = Response {
                protocol: PROTOCOL_VERSION,
                request_id: response.request_id.clone(),
                ok: false,
                data: None,
                error: Some(ResponseError {
                    code: "response_too_large",
                    message: "MAI response exceeds the 4 MiB limit".to_string(),
                }),
            };
            bytes = serde_json::to_vec(&small).map_err(std::io::Error::other)?;
        }
        bytes.push(b'\n');
        stream.write_all(&bytes).await?;
        stream.shutdown().await
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum SocketPathKind {
        Missing,
        Socket,
        Symlink,
        Other,
    }

    #[async_trait::async_trait]
    trait SocketBindOps {
        type Listener;
        async fn inspect_path(&self, path: &Path) -> std::io::Result<SocketPathKind>;
        async fn probe_connect(&self, path: &Path) -> std::io::Result<()>;
        async fn remove_file(&self, path: &Path) -> std::io::Result<()>;
        fn bind(&self, path: &Path) -> std::io::Result<Self::Listener>;
    }

    struct RealSocketBindOps;

    #[async_trait::async_trait]
    impl SocketBindOps for RealSocketBindOps {
        type Listener = UnixListener;

        async fn inspect_path(&self, path: &Path) -> std::io::Result<SocketPathKind> {
            match tokio::fs::symlink_metadata(path).await {
                Ok(meta) if meta.file_type().is_symlink() => Ok(SocketPathKind::Symlink),
                Ok(meta) if meta.file_type().is_socket() => {
                    // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
                    let expected_uid = unsafe { libc::geteuid() };
                    if meta.uid() != expected_uid {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            format!(
                                "existing socket {} is owned by UID {}, expected {}",
                                path.display(),
                                meta.uid(),
                                expected_uid
                            ),
                        ));
                    }
                    Ok(SocketPathKind::Socket)
                }
                Ok(_) => Ok(SocketPathKind::Other),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(SocketPathKind::Missing)
                }
                Err(error) => Err(error),
            }
        }

        async fn probe_connect(&self, path: &Path) -> std::io::Result<()> {
            UnixStream::connect(path).await.map(|_| ())
        }

        async fn remove_file(&self, path: &Path) -> std::io::Result<()> {
            tokio::fs::remove_file(path).await
        }

        fn bind(&self, path: &Path) -> std::io::Result<Self::Listener> {
            UnixListener::bind(path)
        }
    }

    async fn bind_socket_with<O: SocketBindOps>(
        socket_path: &Path,
        ops: &O,
    ) -> Result<O::Listener> {
        match ops.inspect_path(socket_path).await {
            Ok(SocketPathKind::Socket) => match ops.probe_connect(socket_path).await {
                Ok(()) => bail!(
                    "MAI package service already has an active socket at {}",
                    socket_path.display()
                ),
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
                    ) =>
                {
                    ops.remove_file(socket_path).await.with_context(|| {
                        format!("remove stale MAI socket {}", socket_path.display())
                    })?;
                }
                Err(error) => {
                    return Err(error).with_context(|| {
                        format!("check existing MAI socket {}", socket_path.display())
                    });
                }
            },
            Ok(SocketPathKind::Symlink) => bail!(
                "refusing to replace symlinked MAI socket path {}",
                socket_path.display()
            ),
            Ok(SocketPathKind::Other) => bail!(
                "refusing to replace non-socket MAI path {}",
                socket_path.display()
            ),
            Ok(SocketPathKind::Missing) => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("inspect MAI socket path {}", socket_path.display()));
            }
        }

        ops.bind(socket_path)
            .with_context(|| format!("bind MAI service socket {}", socket_path.display()))
    }

    async fn bind_socket(socket_path: &Path) -> Result<UnixListener> {
        bind_socket_with(socket_path, &RealSocketBindOps).await
    }

    #[cfg(target_os = "linux")]
    fn bind_abstract_socket(name: &str) -> Result<UnixListener> {
        use std::os::linux::net::SocketAddrExt;
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes())
            .with_context(|| format!("construct abstract MAI socket @{name}"))?;
        let listener = std::os::unix::net::UnixListener::bind_addr(&addr)
            .with_context(|| format!("bind abstract MAI service socket @{name}"))?;
        listener
            .set_nonblocking(true)
            .context("set abstract MAI service socket non-blocking")?;
        UnixListener::from_std(listener).context("convert abstract MAI listener to tokio")
    }

    async fn connect_endpoint(endpoint: &SocketEndpoint) -> Result<UnixStream> {
        match endpoint {
            SocketEndpoint::Filesystem(socket_path) => UnixStream::connect(socket_path)
                .await
                .with_context(|| format!("connect to MAI service at {}", socket_path.display())),
            #[cfg(target_os = "linux")]
            SocketEndpoint::Abstract(name) => {
                use std::os::linux::net::SocketAddrExt;
                let name_owned = name.clone();
                let stream = tokio::task::spawn_blocking(
                    move || -> Result<std::os::unix::net::UnixStream> {
                        let addr = std::os::unix::net::SocketAddr::from_abstract_name(
                            name_owned.as_bytes(),
                        )
                        .with_context(|| format!("construct abstract MAI socket @{name_owned}"))?;
                        let stream = std::os::unix::net::UnixStream::connect_addr(&addr)
                            .with_context(|| format!("connect to MAI service at @{name_owned}"))?;
                        stream
                            .set_nonblocking(true)
                            .context("set abstract MAI client stream non-blocking")?;
                        Ok(stream)
                    },
                )
                .await
                .context("join abstract socket connect task")??;
                UnixStream::from_std(stream).context("convert abstract MAI stream to tokio")
            }
        }
    }

    async fn dispatch(service: &MaiPackageService, operation: Operation) -> Result<(Value, bool)> {
        match operation {
            Operation::Status => Ok((
                serde_json::to_value(service.runtime_status().await?)?,
                false,
            )),
            Operation::Diagnostics => {
                Ok((serde_json::to_value(service.diagnostics().await?)?, false))
            }
            Operation::Inspect { apk_path } => {
                validate_ipc_apk_path(&apk_path).await?;
                Ok((
                    serde_json::to_value(service.inspect_apk(apk_path).await?)?,
                    false,
                ))
            }
            Operation::Install {
                apk_path,
                reviewed_package_name,
                reviewed_sha256,
                reviewed_signer_sha256,
                approved_permissions,
            } => {
                validate_ipc_apk_path(&apk_path).await?;
                Ok((
                    serde_json::to_value(
                        service
                            .install_reviewed_with_signer(
                                apk_path,
                                &approved_permissions,
                                &reviewed_package_name,
                                &reviewed_sha256,
                                reviewed_signer_sha256.as_deref(),
                            )
                            .await?,
                    )?,
                    false,
                ))
            }
            Operation::Update {
                apk_path,
                reviewed_package_name,
                reviewed_sha256,
                reviewed_signer_sha256,
                approved_permissions,
            } => {
                validate_ipc_apk_path(&apk_path).await?;
                Ok((
                    serde_json::to_value(
                        service
                            .update_reviewed_with_signer(
                                apk_path,
                                &approved_permissions,
                                &reviewed_package_name,
                                &reviewed_sha256,
                                reviewed_signer_sha256.as_deref(),
                            )
                            .await?,
                    )?,
                    false,
                ))
            }
            Operation::Uninstall { package_name } => Ok((
                serde_json::to_value(service.uninstall(&package_name).await?)?,
                false,
            )),
            Operation::Verify { package_name } => Ok((
                serde_json::to_value(service.verify_package(&package_name).await?)?,
                false,
            )),
            Operation::Launch { package_name } => Ok((
                serde_json::to_value(service.launch(&package_name).await?)?,
                false,
            )),
            Operation::ShowFullUi => {
                Ok((serde_json::to_value(service.show_full_ui().await?)?, false))
            }
            Operation::ListInstalled => Ok((
                serde_json::to_value(service.list_installed().await?)?,
                false,
            )),
            Operation::Reconcile => Ok((
                serde_json::to_value(service.reconcile_registry().await?)?,
                false,
            )),
            Operation::Shutdown => Ok((json!({"accepted": true}), true)),
        }
    }

    async fn handle_connection(service: Arc<MaiPackageService>, mut stream: UnixStream) -> bool {
        // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
        let expected_uid = unsafe { libc::geteuid() };
        let peer = match stream.peer_cred() {
            Ok(cred) => cred,
            Err(error) => {
                warn!("could not inspect MAI Unix socket peer credentials: {error}");
                let response = Response {
                    protocol: PROTOCOL_VERSION,
                    request_id: String::new(),
                    ok: false,
                    data: None,
                    error: Some(ResponseError {
                        code: "unauthorized_peer",
                        message: "could not verify peer UID via SO_PEERCRED".to_string(),
                    }),
                };
                let _ = write_response(&mut stream, &response).await;
                return false;
            }
        };
        if peer.uid() != expected_uid {
            warn!(
                peer_uid = peer.uid(),
                expected_uid,
                peer_pid = ?peer.pid(),
                "rejected MAI socket client from unauthorized UID"
            );
            let response = Response {
                protocol: PROTOCOL_VERSION,
                request_id: String::new(),
                ok: false,
                data: None,
                error: Some(ResponseError {
                    code: "unauthorized_peer",
                    message: "peer UID is not authorized to use this per-user MAI socket"
                        .to_string(),
                }),
            };
            let _ = write_response(&mut stream, &response).await;
            return false;
        }

        let mut reader = BufReader::new(&mut stream);
        let line = match tokio::time::timeout(
            std::time::Duration::from_secs(15),
            read_limited_line(&mut reader),
        )
        .await
        {
            Err(_) => {
                let response = Response {
                    protocol: PROTOCOL_VERSION,
                    request_id: String::new(),
                    ok: false,
                    data: None,
                    error: Some(ResponseError {
                        code: "request_timeout",
                        message: "timed out waiting for a request line".to_string(),
                    }),
                };
                drop(reader);
                if let Err(write_error) = write_response(&mut stream, &response).await {
                    warn!("could not send MAI request-timeout response: {write_error}");
                }
                return false;
            }
            Ok(Ok(Some(line))) => line,
            Ok(Ok(None)) => return false,
            Ok(Err(error)) => {
                let response = Response {
                    protocol: PROTOCOL_VERSION,
                    request_id: String::new(),
                    ok: false,
                    data: None,
                    error: Some(ResponseError {
                        code: "invalid_request",
                        message: error.to_string(),
                    }),
                };
                drop(reader);
                if let Err(write_error) = write_response(&mut stream, &response).await {
                    warn!("could not send MAI invalid-request response: {write_error}");
                }
                return false;
            }
        };
        drop(reader);

        let request: Request = match serde_json::from_slice(&line) {
            Ok(request) => request,
            Err(error) => {
                let response = Response {
                    protocol: PROTOCOL_VERSION,
                    request_id: String::new(),
                    ok: false,
                    data: None,
                    error: Some(ResponseError {
                        code: "invalid_request",
                        message: error.to_string(),
                    }),
                };
                if let Err(write_error) = write_response(&mut stream, &response).await {
                    warn!("could not send MAI parse-error response: {write_error}");
                }
                return false;
            }
        };
        let request_id = request.request_id;
        if let Err(error) = validate_request_id(&request_id) {
            let response = Response {
                protocol: PROTOCOL_VERSION,
                request_id: String::new(),
                ok: false,
                data: None,
                error: Some(ResponseError {
                    code: "invalid_request",
                    message: error.to_string(),
                }),
            };
            if let Err(write_error) = write_response(&mut stream, &response).await {
                warn!("could not send MAI request-id error response: {write_error}");
            }
            return false;
        }
        if request.protocol != PROTOCOL_VERSION {
            let response = Response {
                protocol: PROTOCOL_VERSION,
                request_id,
                ok: false,
                data: None,
                error: Some(ResponseError {
                    code: "unsupported_protocol",
                    message: format!(
                        "unsupported MAI protocol version {}; supported version is {}",
                        request.protocol, PROTOCOL_VERSION
                    ),
                }),
            };
            if let Err(write_error) = write_response(&mut stream, &response).await {
                warn!("could not send MAI unsupported-protocol response: {write_error}");
            }
            return false;
        }

        debug!(
            request_id = %sanitize_for_log(&request_id),
            peer_uid = peer.uid(),
            peer_pid = ?peer.pid(),
            "dispatching MAI package service request"
        );
        let op_timeout = std::time::Duration::from_secs(env_timeout_secs(
            "MAI_SERVER_OP_TIMEOUT_SECS",
            300,
            1,
            600,
        ));
        let result =
            match tokio::time::timeout(op_timeout, dispatch(&service, request.operation)).await {
                Ok(outcome) => outcome,
                Err(_) => {
                    let response = Response {
                        protocol: PROTOCOL_VERSION,
                        request_id,
                        ok: false,
                        data: None,
                        error: Some(ResponseError {
                            code: "operation_timeout",
                            message: format!(
                                "MAI package service operation timed out after {}s",
                                op_timeout.as_secs()
                            ),
                        }),
                    };
                    if let Err(write_error) = write_response(&mut stream, &response).await {
                        warn!("failed to write MAI timeout response: {write_error}");
                    }
                    return false;
                }
            };
        match result {
            Ok((data, shutdown)) => {
                let response = Response {
                    protocol: PROTOCOL_VERSION,
                    request_id,
                    ok: true,
                    data: Some(data),
                    error: None,
                };
                if let Err(error) = write_response(&mut stream, &response).await {
                    warn!("failed to write MAI service response: {error}");
                }
                shutdown
            }
            Err(error) => {
                let response = Response {
                    protocol: PROTOCOL_VERSION,
                    request_id,
                    ok: false,
                    data: None,
                    error: Some(ResponseError {
                        code: "operation_failed",
                        message: format!("{error:#}"),
                    }),
                };
                if let Err(write_error) = write_response(&mut stream, &response).await {
                    warn!("failed to write MAI service error response: {write_error}");
                }
                false
            }
        }
    }

    /// Send a best-effort systemd `sd_notify` datagram when running under
    /// `Type=notify` (`$NOTIFY_SOCKET`). Supports both filesystem paths and
    /// Linux abstract sockets (`@...`).
    fn notify_systemd(state: &str) {
        let Ok(raw_socket) = std::env::var("NOTIFY_SOCKET") else {
            return;
        };
        if raw_socket.is_empty() {
            return;
        }
        let Ok(sock) = std::os::unix::net::UnixDatagram::unbound() else {
            return;
        };
        #[cfg(target_os = "linux")]
        if let Some(abstract_name) = raw_socket.strip_prefix('@') {
            use std::os::linux::net::SocketAddrExt;
            if let Ok(addr) =
                std::os::unix::net::SocketAddr::from_abstract_name(abstract_name.as_bytes())
            {
                let _ = sock.send_to_addr(state.as_bytes(), &addr);
            }
            return;
        }
        let _ = sock.send_to(state.as_bytes(), Path::new(&raw_socket));
    }

    async fn serve() -> Result<()> {
        // Restrict file-creation umask to owner-only before creating sockets,
        // locks, staging files, or journals, even when started outside systemd.
        // SAFETY: umask() is a thread-safe process-wide POSIX syscall with no memory-safety preconditions.
        unsafe {
            libc::umask(0o077);
        }
        let (runtime_dir, state_dir) = data_dirs()?;
        let endpoint = resolve_socket_endpoint(&runtime_dir)?;
        let lock_dir = match &endpoint {
            SocketEndpoint::Filesystem(socket_path) => socket_path
                .parent()
                .context("MAI socket path must have a parent directory")?
                .to_path_buf(),
            #[cfg(target_os = "linux")]
            SocketEndpoint::Abstract(_) => runtime_dir.clone(),
        };
        if let Ok(meta) = tokio::fs::symlink_metadata(&lock_dir).await
            && meta.file_type().is_symlink()
        {
            bail!(
                "refusing to use symlinked MAI socket directory {}",
                lock_dir.display()
            );
        }
        tokio::fs::create_dir_all(&lock_dir)
            .await
            .with_context(|| format!("create runtime directory {}", lock_dir.display()))?;
        let lock_dir_meta = tokio::fs::symlink_metadata(&lock_dir)
            .await
            .with_context(|| format!("inspect runtime directory {}", lock_dir.display()))?;
        if lock_dir_meta.file_type().is_symlink() || !lock_dir_meta.is_dir() {
            bail!(
                "MAI runtime path {} is not a real directory",
                lock_dir.display()
            );
        }
        // SAFETY: geteuid() is an infallible POSIX getter with no memory-safety preconditions.
        let expected_uid = unsafe { libc::geteuid() };
        if lock_dir_meta.uid() != expected_uid {
            bail!(
                "MAI runtime directory {} is owned by UID {}, expected {}",
                lock_dir.display(),
                lock_dir_meta.uid(),
                expected_uid
            );
        }
        tokio::fs::set_permissions(&lock_dir, std::fs::Permissions::from_mode(0o700))
            .await
            .with_context(|| format!("secure runtime directory {}", lock_dir.display()))?;

        // Serialize startup across instances before initializing Waydroid or
        // recovering durable transaction journals.
        let lock_path = lock_dir.join("package-service.lock");
        let _instance_lock = acquire_instance_lock(&lock_path)?;

        // Initialize the composition root before binding the socket so clients
        // never connect to an uninitialized service during startup/recovery.
        let service = Arc::new(
            MaiPackageService::initialize(service_config(state_dir))
                .await
                .context("initialize MAI package service")?,
        );

        let (listener, mut socket_guard) = match &endpoint {
            SocketEndpoint::Filesystem(socket_path) => {
                let listener = match bind_socket(socket_path).await {
                    Ok(listener) => listener,
                    Err(error) => {
                        return Err(match service.shutdown().await {
                            Ok(()) => error,
                            Err(shutdown_error) => anyhow::anyhow!(
                                "{error:#}; shutdown cleanup also failed: {shutdown_error:#}"
                            ),
                        });
                    }
                };
                let guard = SocketPathGuard(Some(socket_path.clone()));
                if let Err(error) =
                    std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))
                        .with_context(|| {
                            format!("secure MAI service socket {}", socket_path.display())
                        })
                {
                    return Err(match service.shutdown().await {
                        Ok(()) => error,
                        Err(shutdown_error) => anyhow::anyhow!(
                            "{error:#}; shutdown cleanup also failed: {shutdown_error:#}"
                        ),
                    });
                }
                (listener, guard)
            }
            #[cfg(target_os = "linux")]
            SocketEndpoint::Abstract(name) => {
                let listener = match bind_abstract_socket(name) {
                    Ok(listener) => listener,
                    Err(error) => {
                        return Err(match service.shutdown().await {
                            Ok(()) => error,
                            Err(shutdown_error) => anyhow::anyhow!(
                                "{error:#}; shutdown cleanup also failed: {shutdown_error:#}"
                            ),
                        });
                    }
                };
                (listener, SocketPathGuard(None))
            }
        };
        info!(
            endpoint = %endpoint,
            protocol = PROTOCOL_VERSION,
            "MAI package service ready"
        );
        notify_systemd("READY=1\n");

        let mut sigterm =
            signal(SignalKind::terminate()).context("install SIGTERM shutdown handler")?;
        let mut clients = JoinSet::new();
        loop {
            tokio::select! {
                accept_result = listener.accept() => {
                    match accept_result {
                        Ok((stream, _address)) => {
                            let service = service.clone();
                            clients.spawn(async move { handle_connection(service, stream).await });
                        }
                        Err(error) => warn!("MAI socket accept failed: {error}"),
                    }
                }
                signal = tokio::signal::ctrl_c() => {
                    signal.context("wait for SIGINT shutdown signal")?;
                    info!("received SIGINT; shutting down MAI service");
                    break;
                }
                _ = sigterm.recv() => {
                    info!("received SIGTERM; shutting down MAI service");
                    break;
                }
                joined = clients.join_next(), if !clients.is_empty() => {
                    match joined {
                        Some(Ok(true)) => {
                            info!("received shutdown request");
                            break;
                        }
                        Some(Ok(false)) => {}
                        Some(Err(error)) => error!("MAI client task failed: {error}"),
                        None => {}
                    }
                }
            }
        }

        // Stop accepting new clients and allow in-flight requests to drain
        // before stopping the Waydroid session.
        notify_systemd("STOPPING=1\n");
        drop(listener);
        if !clients.is_empty() {
            let drain = tokio::time::timeout(SHUTDOWN_DRAIN_TIMEOUT, async {
                while clients.join_next().await.is_some() {}
            })
            .await;
            if drain.is_err() {
                warn!(
                    "aborting remaining MAI client tasks after {:?} drain timeout",
                    SHUTDOWN_DRAIN_TIMEOUT
                );
                clients.abort_all();
                while clients.join_next().await.is_some() {}
            }
        }
        service
            .shutdown()
            .await
            .context("gracefully stop MAI runtime")?;
        socket_guard
            .cleanup()
            .context("remove MAI socket on graceful shutdown")?;
        Ok(())
    }

    fn request_value(operation: Value) -> Value {
        let mut request = operation;
        request["protocol"] = json!(PROTOCOL_VERSION);
        request["request_id"] = json!(uuid::Uuid::new_v4().to_string());
        request
    }

    async fn inspect_apk_locally(path: &Path) -> Result<Value> {
        let backend = WaydroidValidationBackend::new(PathBuf::new());
        let inspection = backend
            .inspect(path)
            .await
            .context("inspect APK locally without starting Waydroid")?;
        serde_json::to_value(inspection).context("serialize local APK inspection")
    }

    fn decode_response_line(line: &[u8], request_id: &str) -> Result<Value> {
        if line.len() > MAX_RESPONSE_BYTES {
            bail!("MAI service response exceeds the 4 MiB client limit");
        }
        if line.last() != Some(&b'\n') {
            bail!("MAI service returned an incomplete response line");
        }
        let response: Value = serde_json::from_slice(line).context("parse MAI service response")?;
        if response["protocol"].as_u64() != Some(u64::from(PROTOCOL_VERSION)) {
            bail!("MAI service response has an unsupported protocol version");
        }
        if response["request_id"].as_str() != Some(request_id) {
            bail!("MAI service response request ID does not match the request");
        }
        if response["ok"] != true {
            let message = response["error"]["message"]
                .as_str()
                .unwrap_or("unknown error");
            bail!("MAI request failed: {message}");
        }
        Ok(response)
    }

    async fn request_server(operation: Value) -> Result<Value> {
        let (runtime_dir, _) = data_dirs()?;
        let endpoint = resolve_socket_endpoint(&runtime_dir)?;
        let connect_timeout =
            std::time::Duration::from_secs(env_timeout_secs("MAI_CONNECT_TIMEOUT_SECS", 5, 1, 60));
        let mut stream = tokio::time::timeout(connect_timeout, connect_endpoint(&endpoint))
            .await
            .with_context(|| {
                format!(
                    "timed out connecting to MAI service at {endpoint} after {}s",
                    connect_timeout.as_secs()
                )
            })??;
        let request = request_value(operation);
        let request_id = request["request_id"]
            .as_str()
            .context("generated MAI request has no request ID")?
            .to_string();
        let mut bytes = serde_json::to_vec(&request)?;
        bytes.push(b'\n');
        stream.write_all(&bytes).await?;
        stream.shutdown().await?;

        let is_lightweight = matches!(
            request.get("op").and_then(Value::as_str),
            Some("status" | "diagnostics" | "list_installed")
        );
        let default_client_timeout = if is_lightweight { 60 } else { 300 };
        let client_timeout = std::time::Duration::from_secs(env_timeout_secs(
            "MAI_CLIENT_TIMEOUT_SECS",
            default_client_timeout,
            1,
            600,
        ));
        let reader = BufReader::new(stream);
        let mut line = Vec::new();
        tokio::time::timeout(
            client_timeout,
            reader
                .take((MAX_RESPONSE_BYTES + 1) as u64)
                .read_until(b'\n', &mut line),
        )
        .await
        .with_context(|| {
            format!(
                "timed out waiting for a MAI service response after {}s",
                client_timeout.as_secs()
            )
        })?
        .context("read MAI service response")?;
        decode_response_line(&line, &request_id)
    }

    fn operation_from_args(mut args: impl Iterator<Item = String>) -> Result<Value> {
        let command = args.next().unwrap_or_else(|| "help".to_string());
        let value = match command.as_str() {
            "status" | "diagnostics" | "show-full-ui" | "list-installed" | "reconcile"
            | "shutdown" => {
                json!({"op": command.replace('-', "_")})
            }
            "inspect" => {
                let first = args.next().context("APK path is required")?;
                let apk_path = if first == "--" {
                    args.next().context("APK path is required after --")?
                } else if first.starts_with('-') {
                    bail!("unknown option for inspect: {first}");
                } else {
                    first
                };
                if args.next().is_some() {
                    bail!("inspect accepts only one APK path");
                }
                json!({"op": command, "apk_path": apk_path})
            }
            "install" | "update" => {
                let mut apk_path: Option<String> = None;
                let mut reviewed_package_name = None;
                let mut reviewed_sha256 = None;
                let mut reviewed_signer_sha256 = None;
                let mut approved_permissions = Vec::new();
                while let Some(token) = args.next() {
                    match token.as_str() {
                        "--" => {
                            let positional =
                                args.next().context("APK path is required after --")?;
                            if apk_path.is_some() {
                                bail!("APK path may be specified only once");
                            }
                            apk_path = Some(positional);
                            if args.next().is_some() {
                                bail!("unexpected extra arguments after --");
                            }
                            break;
                        }
                        "--expected-package" => {
                            if reviewed_package_name.is_some() {
                                bail!("--expected-package may be specified only once");
                            }
                            reviewed_package_name = Some(
                                args.next()
                                    .context("package name is required after --expected-package")?,
                            );
                        }
                        "--expected-sha256" => {
                            if reviewed_sha256.is_some() {
                                bail!("--expected-sha256 may be specified only once");
                            }
                            reviewed_sha256 = Some(
                                args.next()
                                    .context("digest is required after --expected-sha256")?,
                            );
                        }
                        "--expected-signer" => {
                            if reviewed_signer_sha256.is_some() {
                                bail!("--expected-signer may be specified only once");
                            }
                            reviewed_signer_sha256 = Some(args.next().context(
                                "signer certificate SHA-256 is required after --expected-signer",
                            )?);
                        }
                        "--approve-permission" => {
                            approved_permissions.push(args.next().context(
                                "permission name is required after --approve-permission",
                            )?);
                        }
                        other if other.starts_with('-') => bail!("unknown option: {other}"),
                        other => {
                            if apk_path.is_some() {
                                bail!("APK path may be specified only once");
                            }
                            apk_path = Some(other.to_string());
                        }
                    }
                }
                let apk_path = apk_path.context("APK path is required")?;
                let mut payload = json!({
                    "op": command,
                    "apk_path": apk_path,
                    "reviewed_package_name": reviewed_package_name
                        .context("--expected-package is required for install/update")?,
                    "reviewed_sha256": reviewed_sha256
                        .context("--expected-sha256 is required for install/update")?,
                    "approved_permissions": approved_permissions,
                });
                if let Some(signer) = reviewed_signer_sha256 {
                    payload["reviewed_signer_sha256"] = json!(signer);
                }
                payload
            }
            "uninstall" | "verify" | "launch" => {
                let first = args.next().context("package name is required")?;
                let package_name = if first == "--" {
                    args.next().context("package name is required after --")?
                } else {
                    first
                };
                if args.next().is_some() {
                    bail!("unexpected extra arguments");
                }
                json!({"op": command, "package_name": package_name})
            }
            "help" | "--help" | "-h" => {
                println!(
                    "Usage: mai-package-service serve | status | diagnostics | inspect APK | install APK --expected-package PACKAGE --expected-sha256 SHA256 [--expected-signer SHA256] [--approve-permission NAME]... | update APK --expected-package PACKAGE --expected-sha256 SHA256 [--expected-signer SHA256] [--approve-permission NAME]... | uninstall PACKAGE | verify PACKAGE | launch PACKAGE | show-full-ui | list-installed | reconcile | shutdown"
                );
                return Ok(json!({"op": "help"}));
            }
            _ => bail!("unknown command: {command}"),
        };
        if args.next().is_some() {
            bail!("unexpected extra arguments");
        }
        Ok(value)
    }

    fn is_serve_command(args: &[String]) -> Result<bool> {
        if args.first().map(String::as_str) == Some("serve") {
            if args.len() > 1 {
                bail!("serve does not accept extra arguments");
            }
            return Ok(true);
        }
        Ok(false)
    }

    pub async fn main() -> Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if is_serve_command(&args)? {
            tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
                )
                .init();
            return serve().await;
        }
        let mut operation = operation_from_args(args.into_iter())?;
        if operation["op"] == "help" {
            return Ok(());
        }
        if operation["op"] == "inspect" {
            let apk_path = operation["apk_path"]
                .as_str()
                .context("inspect operation is missing its APK path")?;
            let response = json!({
                "protocol": PROTOCOL_VERSION,
                "request_id": uuid::Uuid::new_v4().to_string(),
                "ok": true,
                "data": inspect_apk_locally(Path::new(apk_path)).await?,
            });
            println!("{}", serde_json::to_string_pretty(&response)?);
            return Ok(());
        }
        if matches!(operation["op"].as_str(), Some("install" | "update"))
            && let Some(raw_apk) = operation["apk_path"].as_str()
        {
            let candidate = Path::new(raw_apk);
            if !candidate.is_absolute()
                && !candidate
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                let abs = std::env::current_dir()
                    .context("resolve current directory for relative APK path")?
                    .join(candidate);
                operation["apk_path"] = json!(abs.to_string_lossy().into_owned());
            }
        }
        let response = request_server(operation).await?;
        println!("{}", serde_json::to_string_pretty(&response)?);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use mai_waydroid_adapter::{MockConfig, SessionState};

        async fn mock_service() -> (Arc<MaiPackageService>, tempfile::TempDir) {
            let temp = tempfile::tempdir().expect("temporary service state");
            let config = MaiPackageServiceConfig {
                state_dir: temp.path().join("state"),
                staging_dir: temp.path().join("staging"),
                waydroid: WaydroidAdapterConfig {
                    use_mock: true,
                    mock_config: Some(MockConfig {
                        waydroid_installed: true,
                        version: "1.6.3".to_string(),
                        session_state: SessionState::Running,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                ..Default::default()
            };
            let service = MaiPackageService::initialize(config)
                .await
                .expect("mock MAI service initializes");
            (Arc::new(service), temp)
        }

        #[test]
        fn cli_request_preserves_all_explicit_permission_approvals() {
            let operation = json!({
                "op": "install",
                "apk_path": "/var/lib/mai-test/example.apk",
                "reviewed_package_name": "org.example.test",
                "reviewed_sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "approved_permissions": ["android.permission.CAMERA", "android.permission.INTERNET"],
            });
            let request = request_value(operation);
            let parsed: Request = serde_json::from_value(request).expect("valid protocol request");
            assert_eq!(parsed.protocol, PROTOCOL_VERSION);
            assert!(!parsed.request_id.is_empty());
            match parsed.operation {
                Operation::Install {
                    approved_permissions,
                    ..
                } => {
                    assert_eq!(
                        approved_permissions,
                        vec![
                            "android.permission.CAMERA".to_string(),
                            "android.permission.INTERNET".to_string(),
                        ]
                    );
                }
                _ => panic!("install request must retain its operation"),
            }
        }

        #[test]
        fn install_cli_requires_reviewed_package_and_digest() {
            let command = [
                "install",
                "./app.apk",
                "--approve-permission",
                "android.permission.INTERNET",
            ]
            .into_iter()
            .map(String::from);
            assert!(operation_from_args(command).is_err());

            let command = [
                "install",
                "./app.apk",
                "--expected-package",
                "org.example.app",
                "--expected-sha256",
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "--approve-permission",
                "android.permission.INTERNET",
            ]
            .into_iter()
            .map(String::from);
            let operation = operation_from_args(command).unwrap();
            assert_eq!(operation["reviewed_package_name"], "org.example.app");
            assert_eq!(operation["reviewed_sha256"].as_str().unwrap().len(), 64);
        }

        #[test]
        fn response_requires_matching_protocol_and_request_id() {
            let response = br#"{"protocol":1,"request_id":"req-1","ok":true,"data":{}}"#;
            let mut response_with_newline = response.to_vec();
            response_with_newline.push(b'\n');
            assert!(decode_response_line(&response_with_newline, "req-1").is_ok());
            assert!(decode_response_line(&response_with_newline, "req-2").is_err());
        }

        #[test]
        fn response_requires_complete_newline_terminated_json() {
            let incomplete = br#"{"protocol":1,"request_id":"req-1","ok":true}"#;
            assert!(decode_response_line(incomplete, "req-1").is_err());
        }

        #[test]
        fn service_data_paths_must_be_absolute() {
            assert!(
                require_absolute_path("XDG_RUNTIME_DIR", PathBuf::from("relative/run")).is_err()
            );
            assert!(
                require_absolute_path("XDG_STATE_HOME", PathBuf::from("relative/state")).is_err()
            );
        }

        #[tokio::test]
        async fn socket_request_line_is_bounded() {
            let (mut writer, mut reader) = tokio::io::duplex(MAX_REQUEST_BYTES + 8);
            writer
                .write_all(&vec![b'a'; MAX_REQUEST_BYTES + 1])
                .await
                .expect("write test data");
            let error = read_limited_line(&mut reader)
                .await
                .expect_err("oversized request must be rejected");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        }

        struct MockSocketBindOps {
            kind: std::sync::Mutex<SocketPathKind>,
            probe_result: std::sync::Mutex<Option<std::io::ErrorKind>>,
            removed: std::sync::atomic::AtomicBool,
            bound: std::sync::atomic::AtomicBool,
        }

        impl MockSocketBindOps {
            fn new(kind: SocketPathKind, probe_result: Option<std::io::ErrorKind>) -> Self {
                Self {
                    kind: std::sync::Mutex::new(kind),
                    probe_result: std::sync::Mutex::new(probe_result),
                    removed: std::sync::atomic::AtomicBool::new(false),
                    bound: std::sync::atomic::AtomicBool::new(false),
                }
            }
        }

        #[async_trait::async_trait]
        impl SocketBindOps for MockSocketBindOps {
            type Listener = ();

            async fn inspect_path(&self, _path: &Path) -> std::io::Result<SocketPathKind> {
                Ok(*self.kind.lock().unwrap())
            }

            async fn probe_connect(&self, _path: &Path) -> std::io::Result<()> {
                match *self.probe_result.lock().unwrap() {
                    None => Ok(()),
                    Some(kind) => Err(std::io::Error::new(kind, "mock probe error")),
                }
            }

            async fn remove_file(&self, _path: &Path) -> std::io::Result<()> {
                self.removed
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                *self.kind.lock().unwrap() = SocketPathKind::Missing;
                Ok(())
            }

            fn bind(&self, _path: &Path) -> std::io::Result<Self::Listener> {
                self.bound.store(true, std::sync::atomic::Ordering::SeqCst);
                *self.kind.lock().unwrap() = SocketPathKind::Socket;
                Ok(())
            }
        }

        fn filesystem_supports_unix_sockets(dir: &Path) -> bool {
            let probe = dir.join(format!("probe-{}.sock", uuid::Uuid::new_v4()));
            match UnixListener::bind(&probe) {
                Ok(listener) => {
                    drop(listener);
                    let _ = std::fs::remove_file(&probe);
                    true
                }
                Err(_) => false,
            }
        }

        #[tokio::test]
        async fn active_socket_is_preserved_instead_of_replaced() {
            let mock = MockSocketBindOps::new(SocketPathKind::Socket, None);
            let error =
                bind_socket_with(Path::new("/run/user/1000/mai/package-service.sock"), &mock)
                    .await
                    .expect_err("active service socket must not be replaced");
            assert!(error.to_string().contains("already has an active socket"));
            assert!(!mock.removed.load(std::sync::atomic::Ordering::SeqCst));
            assert!(!mock.bound.load(std::sync::atomic::Ordering::SeqCst));

            let temp = tempfile::tempdir().expect("temporary socket directory");
            if filesystem_supports_unix_sockets(temp.path()) {
                let path = temp.path().join("package-service.sock");
                let _listener = UnixListener::bind(&path).expect("bind active test listener");
                let real_err = bind_socket(&path)
                    .await
                    .expect_err("active service socket must not be replaced");
                assert!(
                    real_err
                        .to_string()
                        .contains("already has an active socket")
                );
                assert!(
                    tokio::fs::symlink_metadata(path)
                        .await
                        .expect("existing listener path remains")
                        .file_type()
                        .is_socket()
                );
            }
        }

        #[tokio::test]
        async fn stale_socket_is_removed_before_rebinding() {
            let mock = MockSocketBindOps::new(
                SocketPathKind::Socket,
                Some(std::io::ErrorKind::ConnectionRefused),
            );
            bind_socket_with(Path::new("/run/user/1000/mai/package-service.sock"), &mock)
                .await
                .expect("stale service socket is safely replaced");
            assert!(mock.removed.load(std::sync::atomic::Ordering::SeqCst));
            assert!(mock.bound.load(std::sync::atomic::Ordering::SeqCst));

            let temp = tempfile::tempdir().expect("temporary socket directory");
            if filesystem_supports_unix_sockets(temp.path()) {
                let path = temp.path().join("package-service.sock");
                let stale = UnixListener::bind(&path).expect("create stale listener path");
                drop(stale);

                let listener = bind_socket(&path)
                    .await
                    .expect("stale service socket is safely replaced");
                assert!(
                    tokio::fs::symlink_metadata(path)
                        .await
                        .expect("new listener path exists")
                        .file_type()
                        .is_socket()
                );
                drop(listener);
            }
        }

        #[tokio::test]
        async fn non_socket_path_is_never_removed() {
            let temp = tempfile::tempdir().expect("temporary socket directory");
            let path = temp.path().join("package-service.sock");
            tokio::fs::write(&path, b"preserve me")
                .await
                .expect("create non-socket path");

            let err = bind_socket(&path)
                .await
                .expect_err("regular file must never be replaced by socket bind");
            assert!(err.to_string().contains("non-socket"));
            assert_eq!(tokio::fs::read(&path).await.unwrap(), b"preserve me");

            let symlink_path = temp.path().join("symlink.sock");
            std::os::unix::fs::symlink(&path, &symlink_path).expect("create symlink");
            let link_err = bind_socket(&symlink_path)
                .await
                .expect_err("symlink path must never be replaced by socket bind");
            assert!(link_err.to_string().contains("symlinked"));
            assert_eq!(tokio::fs::read(&path).await.unwrap(), b"preserve me");
        }

        #[tokio::test]
        async fn client_and_server_complete_a_status_protocol_roundtrip() {
            let (service, _temp) = mock_service().await;
            let (server_stream, client_stream) =
                UnixStream::pair().expect("create connected Unix stream pair");
            let server = tokio::spawn(handle_connection(service.clone(), server_stream));

            let request = request_value(json!({"op": "status"}));
            let request_id = request["request_id"].as_str().unwrap().to_string();
            let mut client_stream = client_stream;
            let mut request_bytes = serde_json::to_vec(&request).unwrap();
            request_bytes.push(b'\n');
            client_stream.write_all(&request_bytes).await.unwrap();
            client_stream.shutdown().await.unwrap();

            let mut response_bytes = Vec::new();
            BufReader::new(client_stream)
                .read_until(b'\n', &mut response_bytes)
                .await
                .unwrap();
            let response = decode_response_line(&response_bytes, &request_id).unwrap();
            assert!(response["data"].is_object());
            assert!(!server.await.unwrap());
            service.shutdown().await.unwrap();
        }

        #[test]
        fn serve_detection_preserves_client_subcommands_and_parses_new_ops() {
            let status_args = vec!["status".to_string()];
            assert!(!is_serve_command(&status_args).unwrap());
            let op = operation_from_args(status_args.into_iter()).unwrap();
            assert_eq!(op["op"], "status");

            assert!(is_serve_command(&["serve".to_string()]).unwrap());
            assert!(is_serve_command(&["serve".to_string(), "extra".to_string()]).is_err());

            let signer = "f".repeat(64);
            let update_args = vec![
                "update".to_string(),
                "./app.apk".to_string(),
                "--expected-package".to_string(),
                "org.example.app".to_string(),
                "--expected-sha256".to_string(),
                "a".repeat(64),
                "--expected-signer".to_string(),
                signer.clone(),
            ];
            let update_op = operation_from_args(update_args.into_iter()).unwrap();
            assert_eq!(update_op["op"], "update");
            assert_eq!(update_op["reviewed_signer_sha256"], signer);

            assert_eq!(
                operation_from_args(["show-full-ui".to_string()].into_iter()).unwrap()["op"],
                "show_full_ui"
            );
            assert_eq!(
                operation_from_args(["diagnostics".to_string()].into_iter()).unwrap()["op"],
                "diagnostics"
            );
            let verify_op = operation_from_args(
                ["verify".to_string(), "org.example.app".to_string()].into_iter(),
            )
            .unwrap();
            assert_eq!(verify_op["op"], "verify");
            assert_eq!(verify_op["package_name"], "org.example.app");
        }

        #[tokio::test]
        async fn protocol_rejects_unsupported_version_and_empty_request_id() {
            let (service, _temp) = mock_service().await;
            let (server_stream, mut client_stream) =
                UnixStream::pair().expect("create connected Unix stream pair");
            let server = tokio::spawn(handle_connection(service.clone(), server_stream));

            let bad_version = br#"{"protocol":99,"request_id":"req-bad","op":"status"}"#;
            client_stream.write_all(bad_version).await.unwrap();
            client_stream.write_all(b"\n").await.unwrap();
            client_stream.shutdown().await.unwrap();

            let mut response_bytes = Vec::new();
            BufReader::new(client_stream)
                .read_until(b'\n', &mut response_bytes)
                .await
                .unwrap();
            let parsed: Value = serde_json::from_slice(&response_bytes).unwrap();
            assert_eq!(parsed["ok"], false);
            assert_eq!(parsed["error"]["code"], "unsupported_protocol");
            assert!(!server.await.unwrap());

            let (server_stream, mut client_stream) =
                UnixStream::pair().expect("create connected Unix stream pair");
            let server = tokio::spawn(handle_connection(service.clone(), server_stream));
            let empty_id = br#"{"protocol":1,"request_id":"","op":"status"}"#;
            client_stream.write_all(empty_id).await.unwrap();
            client_stream.write_all(b"\n").await.unwrap();
            client_stream.shutdown().await.unwrap();

            let mut response_bytes = Vec::new();
            BufReader::new(client_stream)
                .read_until(b'\n', &mut response_bytes)
                .await
                .unwrap();
            let parsed: Value = serde_json::from_slice(&response_bytes).unwrap();
            assert_eq!(parsed["ok"], false);
            assert_eq!(parsed["error"]["code"], "invalid_request");
            assert!(!server.await.unwrap());
            service.shutdown().await.unwrap();
        }

        #[tokio::test]
        async fn instance_lock_prevents_duplicate_service_startup() {
            let temp = tempfile::tempdir().unwrap();
            let lock_path = temp.path().join("package-service.lock");
            let first = acquire_instance_lock(&lock_path).expect("first lock succeeds");
            assert!(acquire_instance_lock(&lock_path).is_err());
            drop(first);
            let _second = acquire_instance_lock(&lock_path).expect("reacquire after drop");
        }

        #[test]
        fn cli_supports_double_dash_for_dashed_apk_filenames() {
            let inspect = operation_from_args(
                ["inspect", "--", "-weird.apk"]
                    .into_iter()
                    .map(String::from),
            )
            .unwrap();
            assert_eq!(inspect["op"], "inspect");
            assert_eq!(inspect["apk_path"], "-weird.apk");

            let digest = "a".repeat(64);
            let install = operation_from_args(
                [
                    "install",
                    "--expected-package",
                    "org.example.app",
                    "--expected-sha256",
                    &digest,
                    "--",
                    "-leading-dash.apk",
                ]
                .into_iter()
                .map(String::from),
            )
            .unwrap();
            assert_eq!(install["op"], "install");
            assert_eq!(install["apk_path"], "-leading-dash.apk");
            assert_eq!(install["reviewed_package_name"], "org.example.app");
        }

        #[test]
        fn socket_endpoint_resolution_enforces_security_boundaries() {
            let runtime = Path::new("/run/user/1000/mai");
            assert_eq!(
                resolve_socket_endpoint_from(runtime, None, false).unwrap(),
                SocketEndpoint::Filesystem(runtime.join("package-service.sock"))
            );
            assert!(
                resolve_socket_endpoint_from(
                    runtime,
                    Some(std::ffi::OsStr::new("@mai-test-demo")),
                    false
                )
                .is_err(),
                "abstract socket must be rejected without explicit test opt-in"
            );
            assert!(
                resolve_socket_endpoint_from(
                    runtime,
                    Some(std::ffi::OsStr::new("@not-a-test-prefix")),
                    true
                )
                .is_err(),
                "abstract socket name must use mai-test- prefix"
            );
            assert!(
                resolve_socket_endpoint_from(
                    runtime,
                    Some(std::ffi::OsStr::new("/run/user/1000/../escape.sock")),
                    false
                )
                .is_err(),
                "parent traversal must be rejected in MAI_SOCKET_PATH"
            );
            #[cfg(target_os = "linux")]
            assert_eq!(
                resolve_socket_endpoint_from(
                    runtime,
                    Some(std::ffi::OsStr::new("@mai-test-unit-1")),
                    true
                )
                .unwrap(),
                SocketEndpoint::Abstract("mai-test-unit-1".to_string())
            );
        }

        #[test]
        fn log_sanitizer_strips_control_and_bidi_characters() {
            let sanitized = sanitize_for_log("org.example\nFAKE\r\x1b[31m\u{202e}app");
            assert!(!sanitized.contains('\n'));
            assert!(!sanitized.contains('\r'));
            assert!(!sanitized.contains('\x1b'));
            assert!(!sanitized.contains('\u{202e}'));
        }

        #[tokio::test]
        async fn ipc_apk_path_validation_rejects_relative_traversal_and_symlinks() {
            let temp = tempfile::tempdir().unwrap();
            let real = temp.path().join("app.apk");
            tokio::fs::write(&real, b"PK").await.unwrap();
            validate_ipc_apk_path(&real).await.unwrap();

            assert!(
                validate_ipc_apk_path(Path::new("relative.apk"))
                    .await
                    .is_err()
            );
            assert!(
                validate_ipc_apk_path(&temp.path().join("sub").join("..").join("app.apk"))
                    .await
                    .is_err()
            );
            let link = temp.path().join("link.apk");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(validate_ipc_apk_path(&link).await.is_err());
        }

        #[cfg(target_os = "linux")]
        #[tokio::test]
        async fn abstract_socket_roundtrip_enforces_peer_cred_without_filesystem_writes() {
            let (service, _temp) = mock_service().await;
            let name = format!("mai-test-unit-{}", uuid::Uuid::new_v4());
            let listener = bind_abstract_socket(&name).expect("bind abstract socket");
            let service_clone = service.clone();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.expect("accept client");
                handle_connection(service_clone, stream).await
            });

            let endpoint = SocketEndpoint::Abstract(name);
            let mut client = connect_endpoint(&endpoint).await.expect("connect abstract");
            let request = request_value(json!({"op": "diagnostics"}));
            let request_id = request["request_id"].as_str().unwrap().to_string();
            let mut bytes = serde_json::to_vec(&request).unwrap();
            bytes.push(b'\n');
            client.write_all(&bytes).await.unwrap();
            client.shutdown().await.unwrap();

            let mut response_bytes = Vec::new();
            BufReader::new(client)
                .read_until(b'\n', &mut response_bytes)
                .await
                .unwrap();
            let response = decode_response_line(&response_bytes, &request_id).unwrap();
            assert_eq!(response["data"]["protocol_version"], 1);
            assert_eq!(
                response["data"]["permission_grants_owner"],
                "android_package_manager"
            );
            assert!(!server.await.unwrap());
            service.shutdown().await.unwrap();
        }

        #[tokio::test]
        async fn protocol_handles_truncated_malformed_and_empty_disconnect_cleanly() {
            let (service, _temp) = mock_service().await;

            // 1. Immediate client disconnect (0 bytes)
            let (server_stream, client_stream) = UnixStream::pair().unwrap();
            let server = tokio::spawn(handle_connection(service.clone(), server_stream));
            drop(client_stream);
            assert!(!server.await.unwrap());

            // 2. Truncated request without newline terminator
            let (server_stream, mut client_stream) = UnixStream::pair().unwrap();
            let server = tokio::spawn(handle_connection(service.clone(), server_stream));
            client_stream
                .write_all(br#"{"protocol":1,"request_id":"req-trunc","op":"status"}"#)
                .await
                .unwrap();
            client_stream.shutdown().await.unwrap();
            let mut resp_bytes = Vec::new();
            BufReader::new(client_stream)
                .read_until(b'\n', &mut resp_bytes)
                .await
                .unwrap();
            let parsed: Value = serde_json::from_slice(&resp_bytes).unwrap();
            assert_eq!(parsed["ok"], false);
            assert_eq!(parsed["error"]["code"], "invalid_request");
            assert!(
                parsed["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("missing newline")
            );
            assert!(!server.await.unwrap());

            // 3. Malformed JSON with newline
            let (server_stream, mut client_stream) = UnixStream::pair().unwrap();
            let server = tokio::spawn(handle_connection(service.clone(), server_stream));
            client_stream.write_all(b"{not-valid-json\n").await.unwrap();
            client_stream.shutdown().await.unwrap();
            let mut resp_bytes = Vec::new();
            BufReader::new(client_stream)
                .read_until(b'\n', &mut resp_bytes)
                .await
                .unwrap();
            let parsed: Value = serde_json::from_slice(&resp_bytes).unwrap();
            assert_eq!(parsed["ok"], false);
            assert_eq!(parsed["error"]["code"], "invalid_request");
            assert!(!server.await.unwrap());

            // 4. Symlinked lock path is refused
            let lock_tmp = tempfile::tempdir().unwrap();
            let decoy = lock_tmp.path().join("decoy.lock");
            std::fs::write(&decoy, b"untouched").unwrap();
            let symlink_lock = lock_tmp.path().join("package-service.lock");
            std::os::unix::fs::symlink(&decoy, &symlink_lock).unwrap();
            let lock_err = match acquire_instance_lock(&symlink_lock) {
                Ok(_) => panic!("symlinked lock file must be refused"),
                Err(error) => error,
            };
            assert!(lock_err.to_string().contains("symlinked"));

            service.shutdown().await.unwrap();
        }
    }
}

#[cfg(unix)]
#[tokio::main]
async fn main() {
    if let Err(error) = unix_service::main().await {
        eprintln!("mai-package-service: {error:#}");
        std::process::exit(1);
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("mai-package-service is supported only on Unix/Linux hosts");
    std::process::exit(1);
}
