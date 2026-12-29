//! Waydroid CLI Interface

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::time::timeout;
use tracing::{debug, warn};

use crate::broker::{
    BROKER_SOCKET_ENV, BrokerClient, DEFAULT_BROKER_SOCKET_PATH, is_broker_get_prop_allowlisted,
};
use crate::error::WaydroidAdapterError;
use crate::model::*;
use mai_core::AppId;

/// Host Binder character device nodes probed directly on Linux.
const HOST_BINDER_NODES: &[&str] = &[
    "/dev/anbox-binder",
    "/dev/binderfs/anbox-binder",
    "/dev/binderfs/binder-control",
    "/dev/binder",
];

/// Probe host Binder kernel character device nodes directly via `stat(2)`.
pub(crate) fn probe_host_binder_ready() -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        HOST_BINDER_NODES.iter().any(|path| {
            std::fs::metadata(path)
                .map(|meta| meta.file_type().is_char_device())
                .unwrap_or(false)
        })
    }
    #[cfg(not(unix))]
    {
        false
    }
}

enum SilentCliFailure {
    SessionStopped(String),
    ErrorOutput(String),
}

/// Detect silent exit-0 failures emitted by Waydroid CLI to stdout/stderr.
fn detect_silent_cli_failure(stdout: &str, stderr: &str) -> Option<SilentCliFailure> {
    let combined = match (stdout.trim(), stderr.trim()) {
        ("", "") => return None,
        (out, "") => out.to_string(),
        ("", err) => err.to_string(),
        (out, err) => format!("{out}\n{err}"),
    };
    let lower = combined.to_ascii_lowercase();
    if lower.contains("waydroid session is stopped") || lower.contains("session is stopped") {
        return Some(SilentCliFailure::SessionStopped(combined));
    }
    if combined.contains("ERROR:") {
        return Some(SilentCliFailure::ErrorOutput(combined));
    }
    None
}

/// Waydroid CLI trait for abstraction and testing
#[async_trait]
pub trait WaydroidCli: Send + Sync {
    async fn is_available(&self) -> bool;
    async fn get_version(&self) -> Result<VersionInfo, WaydroidAdapterError>;
    async fn session_start(&self) -> Result<(), WaydroidAdapterError>;
    async fn session_stop(&self) -> Result<(), WaydroidAdapterError>;
    async fn session_status(&self) -> Result<SessionStatus, WaydroidAdapterError>;
    fn session(&self) -> Arc<dyn SessionManagerTrait>;
    async fn install_apk(&self, apk_path: &Path) -> Result<InstallResult, WaydroidAdapterError>;
    async fn remove_app(&self, package_name: &str) -> Result<(), WaydroidAdapterError>;
    async fn launch_app(&self, app_id: &AppId) -> Result<LaunchResult, WaydroidAdapterError>;
    async fn show_full_ui(&self) -> Result<(), WaydroidAdapterError>;
    async fn list_apps(&self) -> Result<Vec<AppInfo>, WaydroidAdapterError>;
    async fn get_app_info(
        &self,
        package_name: &str,
    ) -> Result<Option<AppInfo>, WaydroidAdapterError>;
    async fn query_installed_package(
        &self,
        package_name: &str,
    ) -> Result<Option<InstalledPackage>, WaydroidAdapterError>;
    async fn list_installed_packages(&self) -> Result<Vec<InstalledPackage>, WaydroidAdapterError>;
    async fn list_launcher_activities(&self)
    -> Result<Vec<LauncherActivity>, WaydroidAdapterError>;
    async fn get_prop(&self, key: &str) -> Result<Option<String>, WaydroidAdapterError>;
    async fn set_prop(&self, key: &str, value: &str) -> Result<(), WaydroidAdapterError>;

    /// Return `true` when privileged container queries are routed via `mark-waydroid-brokerd`.
    fn uses_broker(&self) -> bool {
        false
    }

    /// Query the signing certificate SHA-256 of an installed Android package.
    async fn query_package_signer(
        &self,
        _package: &str,
    ) -> Result<Option<String>, WaydroidAdapterError> {
        Ok(None)
    }

    /// Launch a specific Android package/activity component, returning a
    /// confirmed Android process PID when verifiable (e.g. via broker `am_start` + `pidof`).
    async fn launch_component(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> Result<Option<u32>, WaydroidAdapterError> {
        let app_id = AppId::new(
            package.to_string(),
            activity.unwrap_or_default().to_string(),
        );
        let launched = self.launch_app(&app_id).await?;
        Ok(launched.pid)
    }

    /// Query optional container/binder runtime telemetry via broker.
    async fn query_runtime_telemetry(
        &self,
    ) -> Result<Option<serde_json::Value>, WaydroidAdapterError> {
        Ok(None)
    }
}

/// Session manager trait for lifecycle operations
#[async_trait]
pub trait SessionManagerTrait: Send + Sync {
    async fn start_session(&self) -> Result<(), WaydroidAdapterError>;
    async fn stop(&self) -> Result<(), WaydroidAdapterError>;
}

/// Session manager adapter for RealCli
pub struct RealSessionAdapter {
    cli_path: PathBuf,
    default_timeout: Duration,
}

impl RealSessionAdapter {
    async fn run(&self, action: &str) -> Result<std::process::Output, WaydroidAdapterError> {
        let command = format!("waydroid session {action}");
        let output = timeout(
            self.default_timeout,
            Command::new(&self.cli_path)
                .args(["session", action])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| WaydroidAdapterError::CommandTimeout {
            command: command.clone(),
            timeout_secs: self.default_timeout.as_secs(),
        })?
        .map_err(|error| WaydroidAdapterError::CommandFailed {
            command,
            reason: error.to_string(),
        })?;
        Ok(output)
    }
}

/// Spawn `waydroid session start` without killing the long-running session
/// daemon on timeout.
///
/// Upstream `waydroid session start` remains in the foreground for the
/// lifetime of the session until `waydroid session stop` terminates it. We
/// wait briefly to surface immediate startup failures; if the child stays
/// running, we hand it to a background reaper that drains stderr so pipe
/// buffers never block and no zombie process is left behind.
async fn spawn_waydroid_session_start(cli_path: &Path) -> Result<(), WaydroidAdapterError> {
    let mut child = Command::new(cli_path)
        .args(["session", "start"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(false)
        .spawn()
        .map_err(|error| WaydroidAdapterError::SessionStartFailed(error.to_string()))?;

    let stderr = child.stderr.take();
    match timeout(Duration::from_millis(300), child.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(Ok(status)) => {
            let mut err_bytes = Vec::new();
            if let Some(pipe) = stderr {
                let _ = timeout(
                    Duration::from_secs(2),
                    pipe.take(4096).read_to_end(&mut err_bytes),
                )
                .await;
            }
            let detail = String::from_utf8_lossy(&err_bytes).trim().to_string();
            let reason = if detail.is_empty() {
                format!("waydroid session start exited with status {status}")
            } else {
                detail
            };
            Err(WaydroidAdapterError::SessionStartFailed(reason))
        }
        Ok(Err(error)) => Err(WaydroidAdapterError::SessionStartFailed(error.to_string())),
        Err(_) => {
            tokio::spawn(async move {
                if let Some(pipe) = stderr {
                    let mut lines = BufReader::new(pipe).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        debug!("waydroid session start: {line}");
                    }
                }
                match child.wait().await {
                    Ok(status) => debug!("waydroid session process exited with {status}"),
                    Err(error) => warn!("failed waiting on waydroid session process: {error}"),
                }
            });
            Ok(())
        }
    }
}

#[async_trait]
impl SessionManagerTrait for RealSessionAdapter {
    async fn start_session(&self) -> Result<(), WaydroidAdapterError> {
        spawn_waydroid_session_start(&self.cli_path).await
    }

    async fn stop(&self) -> Result<(), WaydroidAdapterError> {
        let output = self.run("stop").await?;
        if !output.status.success() {
            return Err(WaydroidAdapterError::SessionStopFailed(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }
        Ok(())
    }
}

/// Real Waydroid CLI implementation
pub struct RealCli {
    cli_path: PathBuf,
    default_timeout: Duration,
    broker_socket_override: Option<PathBuf>,
}

impl RealCli {
    pub fn new(config: crate::WaydroidAdapterConfig) -> Result<Self, WaydroidAdapterError> {
        let cli_path = if config.cli_path.is_absolute() {
            config.cli_path.clone()
        } else {
            which::which(&config.cli_path).map_err(|_| WaydroidAdapterError::NotInstalled)?
        };

        if !cli_path.exists() {
            return Err(WaydroidAdapterError::NotInstalled);
        }

        Ok(Self {
            cli_path,
            default_timeout: config.default_timeout,
            broker_socket_override: None,
        })
    }

    /// Explicitly configure the broker socket path for this CLI instance.
    pub fn with_broker_socket(mut self, socket_path: PathBuf) -> Self {
        self.broker_socket_override = Some(socket_path);
        self
    }

    /// Resolve an active `BrokerClient` according to the mock/E2E safety rule:
    /// route privileged queries through `mark-waydroid-brokerd` ONLY when:
    /// 1. an explicit override or non-empty `MAI_WAYDROID_BROKER_SOCK` is set, OR
    /// 2. `self.cli_path == Path::new("/usr/bin/waydroid")` AND
    ///    `/run/mark-waydroid-broker/broker.sock` exists.
    fn broker_client(&self) -> Option<BrokerClient> {
        if let Some(ref path) = self.broker_socket_override {
            return Some(BrokerClient::new(path.clone()));
        }
        if let Some(env_path) = std::env::var_os(BROKER_SOCKET_ENV).filter(|v| !v.is_empty()) {
            return Some(BrokerClient::new(PathBuf::from(env_path)));
        }
        if self.cli_path == Path::new("/usr/bin/waydroid")
            && Path::new(DEFAULT_BROKER_SOCKET_PATH).exists()
        {
            return Some(BrokerClient::new(PathBuf::from(DEFAULT_BROKER_SOCKET_PATH)));
        }
        None
    }

    async fn run_command(&self, args: &[&str]) -> Result<CommandOutput, WaydroidAdapterError> {
        let cmd_str = format!("{} {}", self.cli_path.display(), args.join(" "));
        debug!("Executing: {}", cmd_str);

        let mut command = Command::new(&self.cli_path);
        command
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let output = timeout(self.default_timeout, command.output())
            .await
            .map_err(|_| WaydroidAdapterError::CommandTimeout {
                command: cmd_str.clone(),
                timeout_secs: self.default_timeout.as_secs(),
            })?
            .map_err(|e| WaydroidAdapterError::CommandFailed {
                command: cmd_str.clone(),
                reason: e.to_string(),
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            warn!("Command failed: {} - stderr: {}", cmd_str, stderr);
        }

        Ok(CommandOutput {
            success: output.status.success(),
            stdout,
            stderr,
            exit_code: output.status.code(),
        })
    }
}

#[derive(Debug)]
struct CommandOutput {
    success: bool,
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
}

#[async_trait]
impl WaydroidCli for RealCli {
    async fn is_available(&self) -> bool {
        matches!(
            self.run_command(&["--version"]).await,
            Ok(output) if output.success
        )
    }

    async fn get_version(&self) -> Result<VersionInfo, WaydroidAdapterError> {
        let output = self.run_command(&["--version"]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::CommandFailed {
                command: "waydroid --version".to_string(),
                reason: output.stderr,
            });
        }
        parse_version_output(&output.stdout)
    }

    async fn session_start(&self) -> Result<(), WaydroidAdapterError> {
        spawn_waydroid_session_start(&self.cli_path).await
    }

    async fn session_stop(&self) -> Result<(), WaydroidAdapterError> {
        let output = self.run_command(&["session", "stop"]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::SessionStopFailed(output.stderr));
        }
        Ok(())
    }

    async fn session_status(&self) -> Result<SessionStatus, WaydroidAdapterError> {
        let output = self.run_command(&["status"]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::CommandFailed {
                command: "waydroid status".to_string(),
                reason: output.stderr,
            });
        }
        let mut status = parse_session_status(&output.stdout)?;
        // Always probe host Binder nodes directly (even when session is stopped).
        status.binder_ready = Some(probe_host_binder_ready());

        match status.state {
            SessionState::Running => {
                if let Some(broker) = self.broker_client() {
                    match broker.probe_runtime().await {
                        Ok(probe) => {
                            status.binder_ready = Some(probe.binder_ready);
                            status.container_pid = probe.container_pid;
                            if probe.container_running {
                                status.container_state = Some("RUNNING".to_string());
                            }
                            status.android_booted = Some(probe.android_booted);
                            status.surfaceflinger_ready = Some(probe.surfaceflinger_ready);
                            status.package_manager_ready = Some(probe.package_manager_ready);
                        }
                        Err(error) => {
                            warn!("Waydroid broker probe_runtime failed: {error}");
                        }
                    }
                }
            }
            SessionState::Stopped => {
                status.android_booted = Some(false);
                status.surfaceflinger_ready = Some(false);
                status.package_manager_ready = Some(false);
            }
            _ => {}
        }

        Ok(status)
    }

    fn session(&self) -> Arc<dyn SessionManagerTrait> {
        Arc::new(RealSessionAdapter {
            cli_path: self.cli_path.clone(),
            default_timeout: self.default_timeout,
        })
    }

    async fn install_apk(&self, apk_path: &Path) -> Result<InstallResult, WaydroidAdapterError> {
        let output = self
            .run_command(&["app", "install", &apk_path.to_string_lossy()])
            .await?;
        if !output.success {
            return Err(WaydroidAdapterError::InstallFailed(output.stderr));
        }
        if let Some(failure) = detect_silent_cli_failure(&output.stdout, &output.stderr) {
            return Err(match failure {
                SilentCliFailure::SessionStopped(detail) => {
                    WaydroidAdapterError::SessionNotRunning(detail)
                }
                SilentCliFailure::ErrorOutput(detail) => {
                    WaydroidAdapterError::InstallFailed(detail)
                }
            });
        }
        Err(WaydroidAdapterError::OperationUnconfirmed {
            operation: "APK installation".to_string(),
            detail: "Waydroid may log Package Manager failures without a failing exit status; query Android Package Manager before confirming installation".to_string(),
        })
    }

    async fn remove_app(&self, package_name: &str) -> Result<(), WaydroidAdapterError> {
        let output = self.run_command(&["app", "remove", package_name]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::RemoveFailed(output.stderr));
        }
        if let Some(failure) = detect_silent_cli_failure(&output.stdout, &output.stderr) {
            return Err(match failure {
                SilentCliFailure::SessionStopped(detail) => {
                    WaydroidAdapterError::SessionNotRunning(detail)
                }
                SilentCliFailure::ErrorOutput(detail) => WaydroidAdapterError::RemoveFailed(detail),
            });
        }
        Err(WaydroidAdapterError::OperationUnconfirmed {
            operation: format!("removal of {package_name}"),
            detail: "Waydroid does not provide a reliable result contract; reconcile against Android Package Manager".to_string(),
        })
    }

    async fn launch_app(&self, app_id: &AppId) -> Result<LaunchResult, WaydroidAdapterError> {
        let output = self
            .run_command(&["app", "launch", app_id.package_name()])
            .await?;
        if !output.success {
            return Err(WaydroidAdapterError::LaunchFailed(output.stderr));
        }
        if let Some(failure) = detect_silent_cli_failure(&output.stdout, &output.stderr) {
            return Err(match failure {
                SilentCliFailure::SessionStopped(detail) => {
                    WaydroidAdapterError::SessionNotRunning(detail)
                }
                SilentCliFailure::ErrorOutput(detail) => WaydroidAdapterError::LaunchFailed(detail),
            });
        }
        Err(WaydroidAdapterError::OperationUnconfirmed {
            operation: format!("launch of {}", app_id.package_name()),
            detail: "Waydroid logs launch failures without a documented machine-readable result"
                .to_string(),
        })
    }

    async fn show_full_ui(&self) -> Result<(), WaydroidAdapterError> {
        let output = self.run_command(&["show-full-ui"]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::LaunchFailed(output.stderr));
        }
        if let Some(failure) = detect_silent_cli_failure(&output.stdout, &output.stderr) {
            return Err(match failure {
                SilentCliFailure::SessionStopped(detail) => {
                    WaydroidAdapterError::SessionNotRunning(detail)
                }
                SilentCliFailure::ErrorOutput(detail) => WaydroidAdapterError::LaunchFailed(detail),
            });
        }
        Err(WaydroidAdapterError::OperationUnconfirmed {
            operation: "full Android launcher UI".to_string(),
            detail: "Waydroid accepted show-full-ui without confirming window creation".to_string(),
        })
    }

    async fn list_apps(&self) -> Result<Vec<AppInfo>, WaydroidAdapterError> {
        let output = self.run_command(&["app", "list"]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::CommandFailed {
                command: "waydroid app list".to_string(),
                reason: output.stderr,
            });
        }
        parse_app_list(&output.stdout)
    }

    async fn get_app_info(
        &self,
        package_name: &str,
    ) -> Result<Option<AppInfo>, WaydroidAdapterError> {
        Ok(self
            .list_apps()
            .await?
            .into_iter()
            .find(|app| app.package_name == package_name))
    }

    async fn query_installed_package(
        &self,
        package_name: &str,
    ) -> Result<Option<InstalledPackage>, WaydroidAdapterError> {
        if !is_valid_package_name(package_name) {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "invalid Android package name: {package_name}"
            )));
        }

        Ok(self
            .list_installed_packages()
            .await?
            .into_iter()
            .find(|package| package.package_name == package_name))
    }

    async fn list_installed_packages(&self) -> Result<Vec<InstalledPackage>, WaydroidAdapterError> {
        if let Some(broker) = self.broker_client() {
            let response = broker.pm_list_packages().await?;
            return parse_package_list(&response.stdout);
        }

        let output = self
            .run_command(&[
                "shell",
                "--",
                "pm",
                "list",
                "packages",
                "--user",
                "0",
                "--show-versioncode",
            ])
            .await?;
        if !output.success {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "Android Package Manager query failed (exit {:?}): {}{}",
                output.exit_code,
                output.stdout.trim(),
                output.stderr.trim()
            )));
        }
        if !output.stderr.trim().is_empty() {
            warn!(
                stderr = %output.stderr.trim(),
                "waydroid shell pm list packages emitted stderr on exit 0; validating stdout"
            );
        }
        parse_package_list(&output.stdout).map_err(|parse_error| {
            if output.stderr.trim().is_empty() {
                parse_error
            } else {
                WaydroidAdapterError::ContractUnverified(format!(
                    "{parse_error} (stderr: {})",
                    output.stderr.trim()
                ))
            }
        })
    }

    async fn list_launcher_activities(
        &self,
    ) -> Result<Vec<LauncherActivity>, WaydroidAdapterError> {
        if let Some(broker) = self.broker_client() {
            let response = broker.pm_list_launcher_activities().await?;
            return parse_launcher_activity_list(&response.stdout);
        }

        let output = self
            .run_command(&[
                "shell",
                "--",
                "pm",
                "query-activities",
                "--components",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
            ])
            .await?;
        if !output.success {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "Android launcher activity query failed (exit {:?}): {}{}",
                output.exit_code,
                output.stdout.trim(),
                output.stderr.trim()
            )));
        }
        if !output.stderr.trim().is_empty() {
            warn!(
                stderr = %output.stderr.trim(),
                "waydroid shell pm query-activities emitted stderr on exit 0; validating stdout"
            );
        }
        parse_launcher_activity_list(&output.stdout).map_err(|parse_error| {
            if output.stderr.trim().is_empty() {
                parse_error
            } else {
                WaydroidAdapterError::ContractUnverified(format!(
                    "{parse_error} (stderr: {})",
                    output.stderr.trim()
                ))
            }
        })
    }

    async fn get_prop(&self, key: &str) -> Result<Option<String>, WaydroidAdapterError> {
        if let Some(broker) = self.broker_client()
            && is_broker_get_prop_allowlisted(key)
        {
            match broker.get_prop(key).await {
                Ok(Some(value)) => return Ok(Some(value)),
                Ok(None) if !key.starts_with("persist.waydroid.") => return Ok(None),
                Ok(None) => {}
                Err(WaydroidAdapterError::PropNotFound(_)) => return Ok(None),
                Err(WaydroidAdapterError::InvalidArgument(reason)) => {
                    warn!(key = %key, %reason, "broker rejected get_prop key; falling back to CLI");
                }
                Err(error) => return Err(error),
            }
        }

        let output = self.run_command(&["prop", "get", key]).await?;
        if !output.success {
            if output.stderr.contains("not found") || output.stderr.contains("does not exist") {
                return Ok(None);
            }
            return Err(WaydroidAdapterError::PropNotFound(output.stderr));
        }
        let value = output.stdout.trim();
        if value.is_empty() {
            Ok(None)
        } else {
            Ok(Some(value.to_string()))
        }
    }

    async fn set_prop(&self, key: &str, value: &str) -> Result<(), WaydroidAdapterError> {
        let output = self.run_command(&["prop", "set", key, value]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::PropSetFailed(output.stderr));
        }
        Ok(())
    }

    fn uses_broker(&self) -> bool {
        self.broker_client().is_some()
    }

    async fn query_package_signer(
        &self,
        package: &str,
    ) -> Result<Option<String>, WaydroidAdapterError> {
        if !is_valid_pm_package_name(package) {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "invalid Android package name: {package}"
            )));
        }
        let Some(broker) = self.broker_client() else {
            return Ok(None);
        };
        let response = broker.pm_package_signer(package).await?;
        Ok(response.signer_sha256)
    }

    async fn launch_component(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> Result<Option<u32>, WaydroidAdapterError> {
        if !is_valid_pm_package_name(package) {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "invalid Android package name: {package}"
            )));
        }
        let clean_activity = activity.map(str::trim).filter(|a| !a.is_empty());
        if let Some(act) = clean_activity
            && !is_valid_component_class_name(act)
        {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "invalid Android activity class name: {act}"
            )));
        }

        if let Some(broker) = self.broker_client() {
            let started = broker.am_start(package, clean_activity).await?;
            if !started.launched {
                return Err(WaydroidAdapterError::LaunchFailed(format!(
                    "am_start did not confirm launch of {package}: {}",
                    started.stdout.trim()
                )));
            }
            if let Some(pid) = started.pid.filter(|pid| *pid > 0) {
                return Ok(Some(pid));
            }
            for attempt in 0..3 {
                if attempt > 0 {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                }
                match broker.pidof(package).await {
                    Ok(resp) => {
                        if let Some(pid) = resp.pids.into_iter().find(|pid| *pid > 0) {
                            return Ok(Some(pid));
                        }
                    }
                    Err(error) => {
                        warn!(package = %package, "broker pidof confirmation failed: {error}");
                        break;
                    }
                }
            }
            return Ok(None);
        }

        let output = self.run_command(&["app", "launch", package]).await?;
        if !output.success {
            return Err(WaydroidAdapterError::LaunchFailed(output.stderr));
        }
        if let Some(failure) = detect_silent_cli_failure(&output.stdout, &output.stderr) {
            return Err(match failure {
                SilentCliFailure::SessionStopped(detail) => {
                    WaydroidAdapterError::SessionNotRunning(detail)
                }
                SilentCliFailure::ErrorOutput(detail) => WaydroidAdapterError::LaunchFailed(detail),
            });
        }
        Ok(None)
    }

    async fn query_runtime_telemetry(
        &self,
    ) -> Result<Option<serde_json::Value>, WaydroidAdapterError> {
        let Some(broker) = self.broker_client() else {
            return Ok(None);
        };
        let cgroup = broker.cgroup_stats().await;
        let binder = broker.binder_stats().await;
        if let (Err(cgroup_err), Err(_)) = (&cgroup, &binder) {
            return Err(WaydroidAdapterError::CommandFailed {
                command: "broker:telemetry".to_string(),
                reason: cgroup_err.to_string(),
            });
        }
        Ok(Some(serde_json::json!({
            "cgroup": cgroup.ok(),
            "binder": binder.ok(),
        })))
    }
}

fn is_valid_version_token(token: &str) -> bool {
    let mut parts = token.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    !first.is_empty()
        && first.bytes().all(|b| b.is_ascii_digit())
        && parts.clone().count() >= 1
        && parts.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

fn parse_version_output(output: &str) -> Result<VersionInfo, WaydroidAdapterError> {
    let output = output.trim();
    let mut tokens = output.split_whitespace();
    let first = tokens
        .next()
        .ok_or_else(|| WaydroidAdapterError::VersionParseError("No version found".to_string()))?;
    let raw_version = if first.eq_ignore_ascii_case("waydroid") {
        tokens.next().ok_or_else(|| {
            WaydroidAdapterError::VersionParseError("No version found".to_string())
        })?
    } else {
        first
    };
    let version = raw_version
        .strip_prefix('v')
        .unwrap_or(raw_version)
        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    if !is_valid_version_token(version) {
        return Err(WaydroidAdapterError::VersionParseError(format!(
            "unrecognized Waydroid version output: {output}"
        )));
    }
    let version = version.to_string();
    let android_version = output
        .split("Android ")
        .nth(1)
        .and_then(|s| s.split(',').next())
        .unwrap_or("unknown")
        .trim()
        .to_string();
    let lineageos_version = output
        .split("LineageOS ")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .map(|s| s.trim().to_string());
    Ok(VersionInfo {
        version,
        android_version,
        lineageos_version,
        build_date: None,
        git_commit: None,
    })
}

fn parse_session_status(output: &str) -> Result<SessionStatus, WaydroidAdapterError> {
    let session = output
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case("Session")
                .then(|| value.trim())
        })
        .ok_or_else(|| {
            WaydroidAdapterError::ContractUnverified(
                "waydroid status did not contain a Session field".to_string(),
            )
        })?;
    let state = match session.to_ascii_uppercase().as_str() {
        "RUNNING" => SessionState::Running,
        "STOPPED" => SessionState::Stopped,
        _ => {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "unrecognized Waydroid session state: {session}"
            )));
        }
    };
    let container_state = output
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case("Container")
                .then(|| value.trim())
        })
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok(SessionStatus {
        state,
        container_state,
        container_name: None,
        container_pid: None,
        started_at: None,
        // `waydroid status` does not report Android service readiness.
        binder_ready: None,
        android_booted: None,
        surfaceflinger_ready: None,
        package_manager_ready: None,
    })
}

fn parse_app_list(output: &str) -> Result<Vec<AppInfo>, WaydroidAdapterError> {
    if output.trim().is_empty() {
        return Err(WaydroidAdapterError::ContractUnverified(
            "waydroid app list returned empty output; installed state cannot be confirmed"
                .to_string(),
        ));
    }
    let mut apps = Vec::new();
    let mut name: Option<String> = None;
    let mut package_name: Option<String> = None;
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        } else if let Some(value) = line.strip_prefix("Name: ") {
            if name.is_some() || package_name.is_some() {
                push_app_entry(&mut apps, &mut name, &mut package_name)?;
            }
            name = Some(value.to_string());
        } else if let Some(value) = line.strip_prefix("packageName: ") {
            package_name = Some(value.to_string());
        }
    }
    push_app_entry(&mut apps, &mut name, &mut package_name)?;
    if apps.is_empty() && !output.trim().is_empty() {
        return Err(WaydroidAdapterError::ContractUnverified(
            "waydroid app list output contained no recognized entries".to_string(),
        ));
    }
    Ok(apps)
}

fn push_app_entry(
    apps: &mut Vec<AppInfo>,
    name: &mut Option<String>,
    package_name: &mut Option<String>,
) -> Result<(), WaydroidAdapterError> {
    match (name.take(), package_name.take()) {
        (Some(label), Some(package_name)) => apps.push(AppInfo {
            package_name,
            label,
            version_name: String::new(),
            version_code: 0,
            installed: true,
            icon_path: None,
            permissions: Vec::new(),
            native_abi: Vec::new(),
            min_sdk_version: None,
            target_sdk_version: None,
        }),
        (None, None) => {}
        _ => {
            return Err(WaydroidAdapterError::ContractUnverified(
                "incomplete app entry in waydroid app list".to_string(),
            ));
        }
    }
    Ok(())
}

fn is_valid_package_name(package_name: &str) -> bool {
    let valid_part = |part: &str| {
        let mut chars = part.chars();
        matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    package_name.split('.').count() >= 2 && package_name.split('.').all(valid_part)
}

fn is_valid_pm_package_name(package_name: &str) -> bool {
    let valid_part = |part: &str| {
        let mut chars = part.chars();
        matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    !package_name.is_empty() && package_name.split('.').all(valid_part)
}

/// Parse Android 13's `pm list packages --user 0 --show-versioncode` response.
fn parse_package_list(output: &str) -> Result<Vec<InstalledPackage>, WaydroidAdapterError> {
    let mut packages = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let record = line.strip_prefix("package:").ok_or_else(|| {
            WaydroidAdapterError::ContractUnverified(format!(
                "unexpected Android Package Manager output: {line}"
            ))
        })?;
        let (package_name, version_code) = record.split_once(" versionCode:").ok_or_else(|| {
            WaydroidAdapterError::ContractUnverified(format!(
                "missing versionCode in Package Manager output: {line}"
            ))
        })?;
        if !is_valid_pm_package_name(package_name) {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "invalid package name in Package Manager output: {package_name}"
            )));
        }
        let version_code = version_code.parse::<i64>().map_err(|_| {
            WaydroidAdapterError::ContractUnverified(format!(
                "invalid versionCode in Package Manager output: {line}"
            ))
        })?;
        if packages
            .iter()
            .any(|package: &InstalledPackage| package.package_name == package_name)
        {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "Package Manager returned duplicate record for {package_name}"
            )));
        }
        packages.push(InstalledPackage {
            package_name: package_name.to_string(),
            version_code: Some(version_code),
        });
    }
    if packages.is_empty() {
        return Err(WaydroidAdapterError::ContractUnverified(
            "Android Package Manager returned no records; readiness/empty state is ambiguous"
                .to_string(),
        ));
    }
    Ok(packages)
}

fn is_valid_component_class_name(class_name: &str) -> bool {
    if class_name.is_empty() || class_name.len() > 255 {
        return false;
    }
    let valid_part = |part: &str| {
        let mut chars = part.chars();
        matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
    };
    class_name.split('.').count() >= 2 && class_name.split('.').all(valid_part)
}

/// Parse Android 13 `pm query-activities --components` launcher output.
fn parse_launcher_activity_list(
    output: &str,
) -> Result<Vec<LauncherActivity>, WaydroidAdapterError> {
    if output.trim() == "No activities found" {
        return Ok(Vec::new());
    }
    if output.trim().is_empty() {
        return Err(WaydroidAdapterError::ContractUnverified(
            "Android Package Manager returned empty launcher-query output".to_string(),
        ));
    }

    let mut activities = Vec::new();
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let (package_name, class_name) = line.split_once('/').ok_or_else(|| {
            WaydroidAdapterError::ContractUnverified(format!(
                "invalid Android component in launcher-query output: {line}"
            ))
        })?;
        if !is_valid_pm_package_name(package_name) || class_name.is_empty() {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "invalid Android component in launcher-query output: {line}"
            )));
        }
        let activity_name = if class_name.starts_with('.') {
            format!("{package_name}{class_name}")
        } else {
            class_name.to_string()
        };
        if !is_valid_component_class_name(&activity_name) {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "invalid Android launcher activity class name: {activity_name}"
            )));
        }
        let activity = LauncherActivity {
            package_name: package_name.to_string(),
            activity_name,
        };
        if !activities.iter().any(|existing: &LauncherActivity| {
            existing.package_name == activity.package_name
                && existing.activity_name == activity.activity_name
        }) {
            activities.push(activity);
        }
    }
    if activities.is_empty() {
        return Err(WaydroidAdapterError::ContractUnverified(
            "Android launcher-query output contained no recognized components".to_string(),
        ));
    }
    activities.sort_by(|left, right| {
        left.package_name
            .cmp(&right.package_name)
            .then_with(|| left.activity_name.cmp(&right.activity_name))
    });
    Ok(activities)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_version_output() {
        let output = "Waydroid 1.6.3 (Android 13, LineageOS 20)";
        let version = parse_version_output(output).unwrap();
        assert_eq!(version.version, "1.6.3");
        assert_eq!(version.android_version, "13");
        assert_eq!(version.lineageos_version, Some("20".to_string()));
    }

    #[test]
    fn test_parse_version_output_minimal() {
        let output = "Waydroid 1.5.0";
        let version = parse_version_output(output).unwrap();
        assert_eq!(version.version, "1.5.0");
        assert_eq!(version.android_version, "unknown");
        assert_eq!(version.lineageos_version, None);
    }

    #[test]
    fn test_parse_version_output_single_token_and_rejects_garbage() {
        let plain = parse_version_output("1.4.3\n").unwrap();
        assert_eq!(plain.version, "1.4.3");
        let prefixed = parse_version_output("v1.6.1").unwrap();
        assert_eq!(prefixed.version, "1.6.1");
        assert!(parse_version_output("error: unknown option").is_err());
        assert!(parse_version_output("").is_err());
    }

    #[test]
    fn test_parse_session_status() {
        let output = "Session:\tRUNNING\nContainer:\tRUNNING\nVendor type:\tMAINLINE";
        let status = parse_session_status(output).unwrap();
        assert_eq!(status.state, SessionState::Running);
        assert_eq!(status.container_state.as_deref(), Some("RUNNING"));
        assert_eq!(status.binder_ready, None);
        assert_eq!(status.android_booted, None);
        assert_eq!(status.surfaceflinger_ready, None);
    }

    #[test]
    fn status_parser_rejects_unrecognized_contract() {
        assert!(parse_session_status("Waydroid is running").is_err());
    }

    #[test]
    fn test_parse_app_list() {
        let output = "Name: Example App\npackageName: com.example.app\ncategories:\n\tTools\nName: Other App\npackageName: com.other.app\ncategories:\n\tTools";
        let apps = parse_app_list(output).unwrap();
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].package_name, "com.example.app");
        assert_eq!(apps[0].label, "Example App");
    }

    #[test]
    fn parses_android_pm_package_records_and_versions() {
        let packages = parse_package_list(
            "package:android versionCode:33\npackage:com.example.app versionCode:42\n",
        )
        .unwrap();
        assert_eq!(packages.len(), 2);
        assert_eq!(packages[1].package_name, "com.example.app");
        assert_eq!(packages[1].version_code, Some(42));
    }

    #[test]
    fn rejects_empty_or_unrecognized_pm_output() {
        assert!(parse_package_list("").is_err());
        assert!(parse_package_list("Error: container stopped\n").is_err());
        assert!(parse_package_list("package:com.example.app\n").is_err());
    }

    #[test]
    fn parses_launcher_components_and_expands_short_class_names() {
        let activities = parse_launcher_activity_list(
            "com.example.app/.MainActivity\norg.mozilla.firefox/org.mozilla.gecko.LauncherActivity\ncom.other.app/com.other.app.Launcher$Entry\n",
        )
        .unwrap();
        assert_eq!(activities.len(), 3);
        assert_eq!(activities[0].package_name, "com.example.app");
        assert_eq!(activities[0].activity_name, "com.example.app.MainActivity");
        assert_eq!(activities[1].package_name, "com.other.app");
        assert_eq!(activities[1].activity_name, "com.other.app.Launcher$Entry");
        assert_eq!(activities[2].package_name, "org.mozilla.firefox");
        assert_eq!(
            activities[2].activity_name,
            "org.mozilla.gecko.LauncherActivity"
        );
        assert!(parse_launcher_activity_list("").is_err());
        assert!(parse_launcher_activity_list("not-a-component").is_err());
        assert!(parse_launcher_activity_list("com.example.app/bad class").is_err());
        assert!(
            parse_launcher_activity_list("No activities found")
                .unwrap()
                .is_empty()
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn real_cli_uses_waydroid_shell_and_parses_pm_state() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let args_path = temp.path().join("args.txt");
        let script_path = temp.path().join("waydroid-fixture");
        std::fs::write(
            &script_path,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\ncase \"$1\" in\nshell) printf 'package:android versionCode:33\\npackage:com.example.app versionCode:42\\n' ;;\n*) exit 2 ;;\nesac\n",
                args_path.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700)).unwrap();

        let cli = RealCli::new(crate::WaydroidAdapterConfig {
            cli_path: script_path,
            ..Default::default()
        })
        .unwrap();
        let package = cli
            .query_installed_package("com.example.app")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(package.package_name, "com.example.app");
        assert_eq!(package.version_code, Some(42));
        assert_eq!(
            std::fs::read_to_string(args_path).unwrap(),
            "shell\n--\npm\nlist\npackages\n--user\n0\n--show-versioncode\n"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn real_cli_queries_android_launcher_components() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let args_path = temp.path().join("args.txt");
        let script_path = temp.path().join("waydroid-fixture");
        std::fs::write(
            &script_path,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\nprintf 'com.example.app/.MainActivity\\n'\n",
                args_path.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let cli = RealCli::new(crate::WaydroidAdapterConfig {
            cli_path: script_path,
            ..Default::default()
        })
        .unwrap();

        let activities = cli.list_launcher_activities().await.unwrap();
        assert_eq!(activities.len(), 1);
        assert_eq!(activities[0].package_name, "com.example.app");
        assert_eq!(activities[0].activity_name, "com.example.app.MainActivity");
        assert_eq!(
            std::fs::read_to_string(args_path).unwrap(),
            concat!(
                "shell\n--\npm\nquery-activities\n--components\n--user\n0\n",
                "-a\nandroid.intent.action.MAIN\n-c\nandroid.intent.category.LAUNCHER\n"
            )
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn real_cli_session_start_allows_foreground_daemon_and_surfaces_failure() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let failing_script = temp.path().join("waydroid-fail");
        std::fs::write(
            &failing_script,
            "#!/bin/sh\necho 'container stopped' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&failing_script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let cli = RealCli::new(crate::WaydroidAdapterConfig {
            cli_path: failing_script,
            ..Default::default()
        })
        .unwrap();
        let error = cli
            .session_start()
            .await
            .expect_err("early non-zero exit must fail");
        assert!(error.to_string().contains("container stopped"));

        let daemon_script = temp.path().join("waydroid-daemon");
        std::fs::write(&daemon_script, "#!/bin/sh\nsleep 1\n").unwrap();
        std::fs::set_permissions(&daemon_script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let cli = RealCli::new(crate::WaydroidAdapterConfig {
            cli_path: daemon_script,
            ..Default::default()
        })
        .unwrap();
        cli.session_start()
            .await
            .expect("foreground session daemon must not time out");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn real_cli_show_full_ui_reports_unconfirmed_on_zero_exit() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let script_path = temp.path().join("waydroid-full-ui");
        std::fs::write(&script_path, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let cli = RealCli::new(crate::WaydroidAdapterConfig {
            cli_path: script_path,
            ..Default::default()
        })
        .unwrap();
        let error = cli
            .show_full_ui()
            .await
            .expect_err("show-full-ui must not claim window confirmation");
        assert!(matches!(
            error,
            WaydroidAdapterError::OperationUnconfirmed { .. }
        ));
    }
}
