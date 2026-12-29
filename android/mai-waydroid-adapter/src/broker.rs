//! Async Unix-socket client for `mark-waydroid-brokerd`.
//!
//! `mark-waydroid-brokerd` mediates privileged Waydroid container queries
//! and window/task controls (`pm`, `am`, `wm`, `settings`, `getprop`,
//! cgroup/binder probes) over an allowlisted line-delimited JSON protocol
//! on `/run/mark-waydroid-broker/broker.sock`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::time::timeout;

use crate::error::WaydroidAdapterError;

/// Default production Unix socket path for `mark-waydroid-brokerd`.
pub const DEFAULT_BROKER_SOCKET_PATH: &str = "/run/mark-waydroid-broker/broker.sock";

/// Environment variable overriding the broker socket path.
pub const BROKER_SOCKET_ENV: &str = "MAI_WAYDROID_BROKER_SOCK";

/// Upper bound on any single broker response line (2 MiB).
pub const MAX_BROKER_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// Default request timeout for broker operations (exceeds broker worst-case
/// 29s probe_runtime / 60s pm_* budgets so the client does not abandon in-flight
/// requests prematurely under slow emulation).
pub const DEFAULT_BROKER_TIMEOUT: Duration = Duration::from_secs(75);

/// Extended timeout for `am_start` component launches (exceeds broker 60s
/// launch + pidof polling budget under cold software rendering).
pub const AM_START_BROKER_TIMEOUT: Duration = Duration::from_secs(75);

/// Android/Waydroid properties allowlisted for broker `get_prop` queries.
/// Must stay strictly synchronized with `ALLOWED_PROPS` in
/// `os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd`.
pub const BROKER_GET_PROP_ALLOWLIST: &[&str] = &[
    "sys.boot_completed",
    "dev.bootcomplete",
    "ro.build.version.sdk",
    "ro.build.version.release",
    "ro.product.cpu.abi",
    "ro.product.cpu.abilist",
    "ro.product.cpu.abilist32",
    "ro.product.cpu.abilist64",
    "ro.system.product.cpu.abilist",
    "ro.system.product.cpu.abilist32",
    "ro.system.product.cpu.abilist64",
    "ro.vendor.product.cpu.abilist",
    "ro.vendor.product.cpu.abilist32",
    "ro.vendor.product.cpu.abilist64",
    "ro.odm.product.cpu.abilist",
    "ro.odm.product.cpu.abilist32",
    "ro.odm.product.cpu.abilist64",
    "ro.dalvik.vm.native.bridge",
    "ro.ndk_translation.version",
    "ro.enable.native.bridge.exec",
    "ro.enable.native.bridge.exec64",
    "ro.vendor.enable.native.bridge.exec",
    "ro.vendor.enable.native.bridge.exec64",
    "ro.dalvik.vm.isa.arm",
    "ro.dalvik.vm.isa.arm64",
    "persist.sys.nativebridge",
    "ndk_translation.mode",
    "ro.berberis.flags",
    "ro.product.model",
    "ro.product.device",
    "ro.hardware.gralloc",
    "ro.hardware.egl",
    "ro.hardware.vulkan",
    "gralloc.gbm.device",
    "init.svc.surfaceflinger",
    "init.svc.zygote",
    "init.svc.bootanim",
    "persist.waydroid.multi_windows",
    "persist.waydroid.width",
    "persist.waydroid.height",
    "persist.waydroid.cursor_on_subsurface",
    "persist.waydroid.uevent",
    "persist.waydroid.suspend",
    "persist.waydroid.fake_touch",
    "persist.waydroid.fake_wifi",
    "persist.waydroid.height_padding",
    "persist.waydroid.width_padding",
];

/// Return `true` when `key` is allowlisted for broker `get_prop` queries.
pub fn is_broker_get_prop_allowlisted(key: &str) -> bool {
    BROKER_GET_PROP_ALLOWLIST.contains(&key)
}

/// Complete allowlist of all 21 operations supported by `mark-waydroid-brokerd`.
/// Must stay strictly synchronized with `ALLOWED_OPS` in
/// `os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd`.
pub const BROKER_ALLOWED_OPS: &[&str] = &[
    "pm_list_packages",
    "pm_list_launcher_activities",
    "pm_package_signer",
    "probe_runtime",
    "get_prop",
    "am_start",
    "pidof",
    "force_stop",
    "cgroup_stats",
    "binder_stats",
    "wm_size_get",
    "wm_size_set",
    "wm_size_reset",
    "wm_density_get",
    "wm_density_set",
    "wm_density_reset",
    "multi_window_status",
    "multi_window_enable",
    "task_list",
    "task_resize",
    "task_focus",
];

/// Output from broker command ops (`pm_list_packages`, `pm_list_launcher_activities`,
/// `wm_size_get`, `wm_size_reset`, `wm_density_get`, `wm_density_reset`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerCommandOutput {
    pub stdout: String,
    pub exit_code: i32,
}

/// Response from broker `pm_package_signer`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrokerPackageSigner {
    pub package: String,
    #[serde(default)]
    pub signer_sha256: Option<String>,
    #[serde(default)]
    pub version_code: Option<i64>,
}

/// Response from broker `probe_runtime`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrokerRuntimeProbe {
    pub binder_ready: bool,
    #[serde(default)]
    pub binder_logs_available: bool,
    pub container_running: bool,
    #[serde(default)]
    pub container_pid: Option<u32>,
    pub android_booted: bool,
    pub surfaceflinger_ready: bool,
    pub package_manager_ready: bool,
}

/// Response from broker `get_prop`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrokerPropResponse {
    pub key: String,
    #[serde(default)]
    pub value: Option<String>,
}

/// Response from broker `am_start`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrokerAmStartResponse {
    pub launched: bool,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub stdout: String,
}

/// Response from broker `pidof`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrokerPidofResponse {
    pub package: String,
    #[serde(default)]
    pub pids: Vec<u32>,
}

/// Response from broker `force_stop`.
#[derive(Debug, Clone, Deserialize)]
pub struct BrokerForceStopResponse {
    pub package: String,
}

/// Response from broker `cgroup_stats`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerCgroupStats {
    pub cgroup_path: String,
    #[serde(default)]
    pub memory_current_bytes: Option<u64>,
    #[serde(default)]
    pub memory_peak_bytes: Option<u64>,
    #[serde(default)]
    pub memory_high_bytes: Option<u64>,
    #[serde(default)]
    pub memory_max_bytes: Option<u64>,
    #[serde(default)]
    pub pids_current: Option<u64>,
    #[serde(default)]
    pub pids_max: Option<u64>,
    #[serde(default)]
    pub memory_pressure: Option<String>,
}

/// Response from broker `binder_stats`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerBinderStats {
    pub mount_count: u32,
    pub binder_logs_available: bool,
    #[serde(default)]
    pub nodes: Vec<Value>,
    #[serde(default)]
    pub stats_summary: Option<String>,
}

/// Request payload for broker `wm_size_set`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerWmSizeSetRequest {
    pub width: u32,
    pub height: u32,
}

/// Response from broker `wm_size_set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerWmSizeSetResponse {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub exit_code: i32,
}

/// Request payload for broker `wm_density_set`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerWmDensitySetRequest {
    pub density: u32,
}

/// Response from broker `wm_density_set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerWmDensitySetResponse {
    pub density: u32,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub exit_code: i32,
}

/// Response from broker `multi_window_status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerMultiWindowStatus {
    pub multi_windows: bool,
    pub freeform_support: bool,
    pub force_resizable_activities: bool,
}

/// Response from broker `multi_window_enable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerMultiWindowEnableResponse {
    pub freeform_support: bool,
    pub force_resizable_activities: bool,
    pub non_resizable_multi_window: bool,
}

/// Bounding rectangle (`left`, `top`, `right`, `bottom`) used by broker task ops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskBounds {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl BrokerTaskBounds {
    /// Convert desktop [`crate::multitasking::WindowBounds`] (`left, top, width, height`)
    /// into Android `am task resize` coordinates (`left, top, right, bottom`).
    pub fn from_window_bounds(bounds: crate::multitasking::WindowBounds) -> Self {
        Self {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right(),
            bottom: bounds.bottom(),
        }
    }

    /// Convert Android task coordinates into even-aligned [`crate::multitasking::WindowBounds`].
    pub fn to_window_bounds(self) -> crate::multitasking::WindowBounds {
        crate::multitasking::WindowBounds::new(
            self.left,
            self.top,
            self.right.saturating_sub(self.left),
            self.bottom.saturating_sub(self.top),
        )
    }
}

/// Single Android task record returned by broker `task_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskEntry {
    pub task_id: u32,
    pub package: String,
    #[serde(default)]
    pub activity: Option<String>,
    #[serde(default)]
    pub bounds: Option<BrokerTaskBounds>,
    #[serde(default)]
    pub visible: bool,
}

/// Response from broker `task_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskListResponse {
    #[serde(default)]
    pub tasks: Vec<BrokerTaskEntry>,
    #[serde(default)]
    pub raw_lines: usize,
}

/// Request payload for broker `task_resize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskResizeRequest {
    pub task_id: u32,
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl BrokerTaskResizeRequest {
    /// Construct a `task_resize` request from a task ID and [`BrokerTaskBounds`].
    pub const fn from_bounds(task_id: u32, bounds: BrokerTaskBounds) -> Self {
        Self {
            task_id,
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        }
    }
}

/// Response from broker `task_resize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskResizeResponse {
    pub task_id: u32,
    pub bounds: BrokerTaskBounds,
}

/// Request payload for broker `task_focus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskFocusRequest {
    pub task_id: u32,
}

/// Response from broker `task_focus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerTaskFocusResponse {
    pub task_id: u32,
}

#[derive(Debug, Serialize)]
struct BrokerOpOnlyRequest<'a> {
    op: &'a str,
}

#[derive(Debug, Serialize)]
struct BrokerOpEnvelope<'a, P: Serialize> {
    op: &'a str,
    #[serde(flatten)]
    payload: &'a P,
}

/// Async client for communicating with `mark-waydroid-brokerd`.
#[derive(Debug, Clone)]
pub struct BrokerClient {
    socket_path: PathBuf,
    default_timeout: Duration,
    am_start_timeout: Duration,
}

impl BrokerClient {
    /// Construct a client targeting `socket_path`.
    pub fn new(socket_path: PathBuf) -> Self {
        Self {
            socket_path,
            default_timeout: DEFAULT_BROKER_TIMEOUT,
            am_start_timeout: AM_START_BROKER_TIMEOUT,
        }
    }

    /// Override timeouts (useful for tests).
    pub fn with_timeouts(mut self, default_timeout: Duration, am_start_timeout: Duration) -> Self {
        self.default_timeout = default_timeout;
        self.am_start_timeout = am_start_timeout;
        self
    }

    /// Return the configured broker socket path.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Query installed Android packages via `pm_list_packages`.
    pub async fn pm_list_packages(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        let output: BrokerCommandOutput = self
            .call(
                "pm_list_packages",
                &json!({"op": "pm_list_packages"}),
                self.default_timeout,
            )
            .await?;
        if output.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker pm_list_packages failed with exit code {}: {}",
                output.exit_code,
                output.stdout.trim()
            )));
        }
        Ok(output)
    }

    /// Query Android launcher activities via `pm_list_launcher_activities`.
    pub async fn pm_list_launcher_activities(
        &self,
    ) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        let output: BrokerCommandOutput = self
            .call(
                "pm_list_launcher_activities",
                &json!({"op": "pm_list_launcher_activities"}),
                self.default_timeout,
            )
            .await?;
        if output.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker pm_list_launcher_activities failed with exit code {}: {}",
                output.exit_code,
                output.stdout.trim()
            )));
        }
        Ok(output)
    }

    /// Query the signing certificate SHA-256 and version code of an installed package.
    pub async fn pm_package_signer(
        &self,
        package: &str,
    ) -> Result<BrokerPackageSigner, WaydroidAdapterError> {
        let response: BrokerPackageSigner = self
            .call(
                "pm_package_signer",
                &json!({"op": "pm_package_signer", "package": package}),
                self.default_timeout,
            )
            .await?;
        if response.package != package {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker pm_package_signer returned package '{}' for requested '{}'",
                response.package, package
            )));
        }
        if let Some(ref signer) = response.signer_sha256
            && !is_sha256_hex(signer)
        {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker pm_package_signer returned malformed signer SHA-256 for {package}"
            )));
        }
        Ok(response)
    }

    /// Probe container, binder, Android boot, SurfaceFlinger, and Package Manager readiness.
    pub async fn probe_runtime(&self) -> Result<BrokerRuntimeProbe, WaydroidAdapterError> {
        self.call(
            "probe_runtime",
            &json!({"op": "probe_runtime"}),
            self.default_timeout,
        )
        .await
    }

    /// Query an allowlisted Android/Waydroid property inside the container.
    pub async fn get_prop(&self, key: &str) -> Result<Option<String>, WaydroidAdapterError> {
        let response: BrokerPropResponse = self
            .call(
                "get_prop",
                &json!({"op": "get_prop", "key": key}),
                self.default_timeout,
            )
            .await?;
        if response.key != key {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker get_prop returned key '{}' for requested '{}'",
                response.key, key
            )));
        }
        Ok(response
            .value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()))
    }

    /// Start an Android component via `am_start`.
    pub async fn am_start(
        &self,
        package: &str,
        activity: Option<&str>,
    ) -> Result<BrokerAmStartResponse, WaydroidAdapterError> {
        let request = match activity.filter(|a| !a.is_empty()) {
            Some(act) => json!({"op": "am_start", "package": package, "activity": act}),
            None => json!({"op": "am_start", "package": package}),
        };
        self.call("am_start", &request, self.am_start_timeout).await
    }

    /// Query running Android process IDs for `package`.
    pub async fn pidof(&self, package: &str) -> Result<BrokerPidofResponse, WaydroidAdapterError> {
        let mut response: BrokerPidofResponse = self
            .call(
                "pidof",
                &json!({"op": "pidof", "package": package}),
                self.default_timeout,
            )
            .await?;
        if response.package != package {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker pidof returned package '{}' for requested '{}'",
                response.package, package
            )));
        }
        response.pids.retain(|pid| *pid > 0);
        Ok(response)
    }

    /// Force-stop a running Android package inside the container.
    pub async fn force_stop(
        &self,
        package: &str,
    ) -> Result<BrokerForceStopResponse, WaydroidAdapterError> {
        let response: BrokerForceStopResponse = self
            .call(
                "force_stop",
                &json!({"op": "force_stop", "package": package}),
                self.default_timeout,
            )
            .await?;
        if response.package != package {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker force_stop returned package '{}' for requested '{}'",
                response.package, package
            )));
        }
        Ok(response)
    }

    /// Query Waydroid container cgroup telemetry.
    pub async fn cgroup_stats(&self) -> Result<BrokerCgroupStats, WaydroidAdapterError> {
        self.call(
            "cgroup_stats",
            &json!({"op": "cgroup_stats"}),
            self.default_timeout,
        )
        .await
    }

    /// Query host Binder mount and node telemetry.
    pub async fn binder_stats(&self) -> Result<BrokerBinderStats, WaydroidAdapterError> {
        self.call(
            "binder_stats",
            &json!({"op": "binder_stats"}),
            self.default_timeout,
        )
        .await
    }

    /// Query current Android display size via `wm_size_get`.
    pub async fn wm_size_get(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        let output: BrokerCommandOutput = self
            .call_serializable(
                "wm_size_get",
                &BrokerOpOnlyRequest { op: "wm_size_get" },
                self.default_timeout,
            )
            .await?;
        if output.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_size_get failed with exit code {}: {}",
                output.exit_code,
                output.stdout.trim()
            )));
        }
        Ok(output)
    }

    /// Set Android display size via `wm_size_set` (even-aligned by the broker).
    pub async fn wm_size_set(
        &self,
        width: u32,
        height: u32,
    ) -> Result<BrokerWmSizeSetResponse, WaydroidAdapterError> {
        let req = BrokerWmSizeSetRequest { width, height };
        let response: BrokerWmSizeSetResponse = self
            .call_serializable(
                "wm_size_set",
                &BrokerOpEnvelope {
                    op: "wm_size_set",
                    payload: &req,
                },
                self.default_timeout,
            )
            .await?;
        if response.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_size_set failed with exit code {}: {}",
                response.exit_code,
                response.stdout.trim()
            )));
        }
        let expected_w = width & !1;
        let expected_h = height & !1;
        if response.width != expected_w || response.height != expected_h {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_size_set returned {}x{} for requested {}x{} (aligned {}x{})",
                response.width, response.height, width, height, expected_w, expected_h
            )));
        }
        Ok(response)
    }

    /// Reset Android display size override via `wm_size_reset`.
    pub async fn wm_size_reset(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        let output: BrokerCommandOutput = self
            .call_serializable(
                "wm_size_reset",
                &BrokerOpOnlyRequest {
                    op: "wm_size_reset",
                },
                self.default_timeout,
            )
            .await?;
        if output.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_size_reset failed with exit code {}: {}",
                output.exit_code,
                output.stdout.trim()
            )));
        }
        Ok(output)
    }

    /// Query current Android display density via `wm_density_get`.
    pub async fn wm_density_get(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        let output: BrokerCommandOutput = self
            .call_serializable(
                "wm_density_get",
                &BrokerOpOnlyRequest {
                    op: "wm_density_get",
                },
                self.default_timeout,
            )
            .await?;
        if output.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_density_get failed with exit code {}: {}",
                output.exit_code,
                output.stdout.trim()
            )));
        }
        Ok(output)
    }

    /// Set Android display density (DPI) via `wm_density_set`.
    pub async fn wm_density_set(
        &self,
        density: u32,
    ) -> Result<BrokerWmDensitySetResponse, WaydroidAdapterError> {
        let req = BrokerWmDensitySetRequest { density };
        let response: BrokerWmDensitySetResponse = self
            .call_serializable(
                "wm_density_set",
                &BrokerOpEnvelope {
                    op: "wm_density_set",
                    payload: &req,
                },
                self.default_timeout,
            )
            .await?;
        if response.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_density_set failed with exit code {}: {}",
                response.exit_code,
                response.stdout.trim()
            )));
        }
        if response.density != density {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_density_set returned density {} for requested {}",
                response.density, density
            )));
        }
        Ok(response)
    }

    /// Reset Android display density override via `wm_density_reset`.
    pub async fn wm_density_reset(&self) -> Result<BrokerCommandOutput, WaydroidAdapterError> {
        let output: BrokerCommandOutput = self
            .call_serializable(
                "wm_density_reset",
                &BrokerOpOnlyRequest {
                    op: "wm_density_reset",
                },
                self.default_timeout,
            )
            .await?;
        if output.exit_code != 0 {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker wm_density_reset failed with exit code {}: {}",
                output.exit_code,
                output.stdout.trim()
            )));
        }
        Ok(output)
    }

    /// Query Waydroid/Android multi-window and freeform readiness via `multi_window_status`.
    pub async fn multi_window_status(
        &self,
    ) -> Result<BrokerMultiWindowStatus, WaydroidAdapterError> {
        self.call_serializable(
            "multi_window_status",
            &BrokerOpOnlyRequest {
                op: "multi_window_status",
            },
            self.default_timeout,
        )
        .await
    }

    /// Enable Android global freeform / resizable multi-window flags via `multi_window_enable`.
    pub async fn multi_window_enable(
        &self,
    ) -> Result<BrokerMultiWindowEnableResponse, WaydroidAdapterError> {
        self.call_serializable(
            "multi_window_enable",
            &BrokerOpOnlyRequest {
                op: "multi_window_enable",
            },
            self.default_timeout,
        )
        .await
    }

    /// List active Android tasks via `task_list`.
    pub async fn task_list(&self) -> Result<BrokerTaskListResponse, WaydroidAdapterError> {
        self.call_serializable(
            "task_list",
            &BrokerOpOnlyRequest { op: "task_list" },
            self.default_timeout,
        )
        .await
    }

    /// Resize an Android task via `task_resize`.
    pub async fn task_resize(
        &self,
        task_id: u32,
        bounds: BrokerTaskBounds,
    ) -> Result<BrokerTaskResizeResponse, WaydroidAdapterError> {
        let req = BrokerTaskResizeRequest::from_bounds(task_id, bounds);
        let response: BrokerTaskResizeResponse = self
            .call_serializable(
                "task_resize",
                &BrokerOpEnvelope {
                    op: "task_resize",
                    payload: &req,
                },
                self.default_timeout,
            )
            .await?;
        if response.task_id != task_id {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker task_resize returned task_id {} for requested {}",
                response.task_id, task_id
            )));
        }
        if response.bounds.left != bounds.left
            || response.bounds.top != bounds.top
            || response.bounds.right <= response.bounds.left
            || response.bounds.bottom <= response.bounds.top
        {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker task_resize returned invalid bounds {:?} for task {}",
                response.bounds, task_id
            )));
        }
        Ok(response)
    }

    /// Focus an Android task via `task_focus`.
    pub async fn task_focus(
        &self,
        task_id: u32,
    ) -> Result<BrokerTaskFocusResponse, WaydroidAdapterError> {
        let req = BrokerTaskFocusRequest { task_id };
        let response: BrokerTaskFocusResponse = self
            .call_serializable(
                "task_focus",
                &BrokerOpEnvelope {
                    op: "task_focus",
                    payload: &req,
                },
                self.default_timeout,
            )
            .await?;
        if response.task_id != task_id {
            return Err(WaydroidAdapterError::ContractUnverified(format!(
                "broker task_focus returned task_id {} for requested {}",
                response.task_id, task_id
            )));
        }
        Ok(response)
    }

    async fn call<T: for<'de> Deserialize<'de>>(
        &self,
        op: &str,
        request: &Value,
        op_timeout: Duration,
    ) -> Result<T, WaydroidAdapterError> {
        self.call_serializable(op, request, op_timeout).await
    }

    async fn call_serializable<Req: Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        op: &str,
        request: &Req,
        op_timeout: Duration,
    ) -> Result<T, WaydroidAdapterError> {
        let mut encoded = serde_json::to_vec(request)?;
        if encoded.contains(&b'\n') {
            return Err(WaydroidAdapterError::InvalidArgument(format!(
                "broker request for '{op}' must be single-line JSON"
            )));
        }
        encoded.push(b'\n');

        let fut = async {
            let mut stream = connect_unix_socket(&self.socket_path).await?;
            stream.write_all(&encoded).await?;
            stream.flush().await?;

            let mut reader = BufReader::new(stream).take((MAX_BROKER_RESPONSE_BYTES + 1) as u64);
            let mut line = Vec::new();
            reader.read_until(b'\n', &mut line).await?;

            decode_broker_response::<T>(op, &line, op_timeout)
        };

        timeout(op_timeout, fut)
            .await
            .map_err(|_| WaydroidAdapterError::CommandTimeout {
                command: format!("broker:{op}"),
                timeout_secs: op_timeout.as_secs(),
            })?
    }
}

async fn connect_unix_socket(path: &Path) -> Result<UnixStream, WaydroidAdapterError> {
    #[cfg(target_os = "linux")]
    if let Some(raw) = path.to_str()
        && let Some(abstract_name) = raw.strip_prefix('@')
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
        .map_err(|error| WaydroidAdapterError::CommandFailed {
            command: format!("broker:connect(@{abstract_name})"),
            reason: error.to_string(),
        })??;
        return Ok(UnixStream::from_std(std_stream)?);
    }

    UnixStream::connect(path)
        .await
        .map_err(|error| WaydroidAdapterError::CommandFailed {
            command: format!("broker:connect({})", path.display()),
            reason: error.to_string(),
        })
}

fn decode_broker_response<T: for<'de> Deserialize<'de>>(
    op: &str,
    line: &[u8],
    op_timeout: Duration,
) -> Result<T, WaydroidAdapterError> {
    if line.len() > MAX_BROKER_RESPONSE_BYTES {
        return Err(WaydroidAdapterError::ContractUnverified(format!(
            "broker response for '{op}' exceeded {MAX_BROKER_RESPONSE_BYTES} byte limit"
        )));
    }
    if line.is_empty() || line.last() != Some(&b'\n') {
        return Err(WaydroidAdapterError::ContractUnverified(format!(
            "broker returned incomplete response for '{op}' (missing newline terminator)"
        )));
    }

    let value: Value = serde_json::from_slice(line).map_err(|error| {
        WaydroidAdapterError::ContractUnverified(format!(
            "broker returned invalid JSON for '{op}': {error}"
        ))
    })?;

    let ok = value.get("ok").and_then(Value::as_bool).ok_or_else(|| {
        WaydroidAdapterError::ContractUnverified(format!(
            "broker response for '{op}' is missing boolean 'ok' field"
        ))
    })?;

    if !ok {
        let code = value
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("broker_error");
        let message = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown broker error");
        return Err(map_broker_error(op, code, message, op_timeout));
    }

    serde_json::from_value(value).map_err(|error| {
        WaydroidAdapterError::ContractUnverified(format!(
            "broker response for '{op}' did not match expected schema: {error}"
        ))
    })
}

fn map_broker_error(
    op: &str,
    code: &str,
    message: &str,
    op_timeout: Duration,
) -> WaydroidAdapterError {
    match code {
        "ERR_RUNTIME_UNAVAILABLE"
        | "session_stopped"
        | "container_not_running"
        | "container_stopped" => {
            WaydroidAdapterError::SessionNotRunning(format!("[{code}] {message}"))
        }
        "ERR_BUSY" | "busy" => {
            WaydroidAdapterError::ConcurrencyError(format!("[{code}] {message}"))
        }
        "ERR_TASK_NOT_FOUND" | "task_not_found" => {
            WaydroidAdapterError::AppNotFound(format!("[{code}] {message}"))
        }
        "ERR_INVALID_ARG"
        | "ERR_UNSUPPORTED_OP"
        | "ERR_FORBIDDEN"
        | "ERR_INVALID_JSON"
        | "ERR_PAYLOAD_TOO_LARGE"
        | "invalid_argument"
        | "invalid_package"
        | "disallowed_op"
        | "disallowed_key" => WaydroidAdapterError::InvalidArgument(format!("[{code}] {message}")),
        "not_found" | "prop_not_found" => {
            WaydroidAdapterError::PropNotFound(format!("[{code}] {message}"))
        }
        "ERR_TIMEOUT" | "timeout" => WaydroidAdapterError::CommandTimeout {
            command: format!("broker:{op}"),
            timeout_secs: op_timeout.as_secs(),
        },
        _ => WaydroidAdapterError::CommandFailed {
            command: format!("broker:{op}"),
            reason: format!("[{code}] {message}"),
        },
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) mod test_support {
    use std::os::linux::net::SocketAddrExt;
    use std::path::PathBuf;

    use serde_json::Value;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    pub(crate) fn bind_test_abstract_listener() -> (String, UnixListener) {
        let name = format!("mai-test-broker-{}", uuid::Uuid::new_v4());
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes())
            .expect("abstract socket addr");
        let std_listener =
            std::os::unix::net::UnixListener::bind_addr(&addr).expect("bind abstract listener");
        std_listener.set_nonblocking(true).expect("set nonblocking");
        let listener = UnixListener::from_std(std_listener).expect("tokio listener");
        (format!("@{name}"), listener)
    }

    pub(crate) async fn spawn_mock_broker<F>(handler: F) -> (PathBuf, tokio::task::JoinHandle<()>)
    where
        F: Fn(Value) -> Vec<u8> + Send + Sync + 'static,
    {
        let (addr, listener) = bind_test_abstract_listener();
        let handle = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut reader = BufReader::new(&mut stream);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).await.is_err() || req_line.is_empty() {
                    continue;
                }
                let req: Value = serde_json::from_str(&req_line).unwrap_or(Value::Null);
                let resp = handler(req);
                let _ = stream.write_all(&resp).await;
                let _ = stream.flush().await;
            }
        });
        (PathBuf::from(addr), handle)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::test_support::spawn_mock_broker;
    use super::*;
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    #[tokio::test]
    async fn broker_client_roundtrips_all_allowlisted_ops() {
        let signer_hex = "a".repeat(64);
        let signer_clone = signer_hex.clone();
        let seen_ops: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
        let seen_clone = Arc::clone(&seen_ops);
        let (sock, server) = spawn_mock_broker(move |req| {
            let op = req["op"].as_str().unwrap_or("");
            seen_clone.lock().unwrap().insert(op.to_string());
            let reply = match op {
                "pm_list_packages" => json!({
                    "ok": true,
                    "stdout": "package:android versionCode:33\npackage:org.example.app versionCode:5000000000\n",
                    "exit_code": 0
                }),
                "pm_list_launcher_activities" => json!({
                    "ok": true,
                    "stdout": "org.example.app/.MainActivity\n",
                    "exit_code": 0
                }),
                "pm_package_signer" => json!({
                    "ok": true,
                    "package": req["package"],
                    "signer_sha256": signer_clone,
                    "version_code": 5000000000i64
                }),
                "probe_runtime" => json!({
                    "ok": true,
                    "binder_ready": true,
                    "binder_logs_available": true,
                    "container_running": true,
                    "container_pid": 4242,
                    "android_booted": true,
                    "surfaceflinger_ready": true,
                    "package_manager_ready": true
                }),
                "get_prop" => json!({
                    "ok": true,
                    "key": req["key"],
                    "value": "33"
                }),
                "am_start" => json!({
                    "ok": true,
                    "launched": true,
                    "pid": 9001,
                    "stdout": "Status: ok"
                }),
                "pidof" => json!({
                    "ok": true,
                    "package": req["package"],
                    "pids": [9001, 0]
                }),
                "force_stop" => json!({
                    "ok": true,
                    "package": req["package"]
                }),
                "cgroup_stats" => json!({
                    "ok": true,
                    "cgroup_path": "/sys/fs/cgroup/lxc.payload.waydroid",
                    "memory_current_bytes": 536870912u64,
                    "memory_peak_bytes": 1073741824u64,
                    "memory_high_bytes": 2147483648u64,
                    "memory_max_bytes": 2684354560u64,
                    "pids_current": 140u64,
                    "pids_max": 2048u64,
                    "memory_pressure": "some avg10=0.00"
                }),
                "binder_stats" => json!({
                    "ok": true,
                    "mount_count": 1,
                    "binder_logs_available": true,
                    "nodes": ["/dev/binderfs/anbox-binder"],
                    "stats_summary": "binder stats:\nBC_TRANSACTION: 120"
                }),
                "wm_size_get" => json!({
                    "ok": true,
                    "stdout": "Physical size: 1920x1080\n",
                    "exit_code": 0
                }),
                "wm_size_set" => {
                    let w = req["width"].as_u64().unwrap() as u32 & !1;
                    let h = req["height"].as_u64().unwrap() as u32 & !1;
                    json!({
                        "ok": true,
                        "width": w,
                        "height": h,
                        "stdout": "",
                        "exit_code": 0
                    })
                }
                "wm_size_reset" => json!({
                    "ok": true,
                    "stdout": "",
                    "exit_code": 0
                }),
                "wm_density_get" => json!({
                    "ok": true,
                    "stdout": "Physical density: 240\n",
                    "exit_code": 0
                }),
                "wm_density_set" => json!({
                    "ok": true,
                    "density": req["density"],
                    "stdout": "",
                    "exit_code": 0
                }),
                "wm_density_reset" => json!({
                    "ok": true,
                    "stdout": "",
                    "exit_code": 0
                }),
                "multi_window_status" => json!({
                    "ok": true,
                    "multi_windows": true,
                    "freeform_support": true,
                    "force_resizable_activities": true
                }),
                "multi_window_enable" => json!({
                    "ok": true,
                    "freeform_support": true,
                    "force_resizable_activities": true,
                    "non_resizable_multi_window": true
                }),
                "task_list" => json!({
                    "ok": true,
                    "tasks": [
                        {
                            "task_id": 101,
                            "package": "org.fdroid.fdroid",
                            "bounds": {"left": 0, "top": 0, "right": 960, "bottom": 1080},
                            "visible": true
                        },
                        {
                            "task_id": 102,
                            "package": "org.mozilla.firefox",
                            "activity": ".App",
                            "bounds": {"left": 960, "top": 0, "right": 1920, "bottom": 1080},
                            "visible": false
                        }
                    ],
                    "raw_lines": 48
                }),
                "task_resize" => {
                    let tid = req["task_id"].as_u64().unwrap() as u32;
                    let left = req["left"].as_u64().unwrap() as u32;
                    let top = req["top"].as_u64().unwrap() as u32;
                    let right = req["right"].as_u64().unwrap() as u32;
                    let bottom = req["bottom"].as_u64().unwrap() as u32;
                    let aligned_w = (right - left) & !1;
                    let aligned_h = (bottom - top) & !1;
                    json!({
                        "ok": true,
                        "task_id": tid,
                        "bounds": {
                            "left": left,
                            "top": top,
                            "right": left + aligned_w,
                            "bottom": top + aligned_h
                        }
                    })
                }
                "task_focus" => json!({
                    "ok": true,
                    "task_id": req["task_id"]
                }),
                _ => json!({"ok": false, "code": "disallowed_op", "error": "unknown op"}),
            };
            let mut bytes = serde_json::to_vec(&reply).unwrap();
            bytes.push(b'\n');
            bytes
        })
        .await;

        let client = BrokerClient::new(sock);

        let pkgs = client.pm_list_packages().await.unwrap();
        assert_eq!(pkgs.exit_code, 0);
        assert!(pkgs.stdout.contains("org.example.app"));

        let acts = client.pm_list_launcher_activities().await.unwrap();
        assert!(acts.stdout.contains("org.example.app/.MainActivity"));

        let signer = client.pm_package_signer("org.example.app").await.unwrap();
        assert_eq!(signer.signer_sha256.as_deref(), Some(signer_hex.as_str()));
        assert_eq!(signer.version_code, Some(5_000_000_000));

        let probe = client.probe_runtime().await.unwrap();
        assert!(probe.binder_ready);
        assert!(probe.android_booted);
        assert!(probe.surfaceflinger_ready);
        assert!(probe.package_manager_ready);
        assert_eq!(probe.container_pid, Some(4242));

        let sdk = client.get_prop("ro.build.version.sdk").await.unwrap();
        assert_eq!(sdk.as_deref(), Some("33"));

        let start = client
            .am_start("org.example.app", Some("org.example.app.MainActivity"))
            .await
            .unwrap();
        assert!(start.launched);
        assert_eq!(start.pid, Some(9001));

        let pids = client.pidof("org.example.app").await.unwrap();
        assert_eq!(pids.pids, vec![9001]);

        let stopped = client.force_stop("org.example.app").await.unwrap();
        assert_eq!(stopped.package, "org.example.app");

        let cgroup = client.cgroup_stats().await.unwrap();
        assert_eq!(cgroup.pids_current, Some(140));
        assert_eq!(cgroup.memory_high_bytes, Some(2_147_483_648));
        assert_eq!(cgroup.memory_max_bytes, Some(2_684_354_560));
        assert_eq!(cgroup.pids_max, Some(2048));

        let binder = client.binder_stats().await.unwrap();
        assert_eq!(binder.mount_count, 1);
        assert_eq!(
            binder.stats_summary.as_deref(),
            Some("binder stats:\nBC_TRANSACTION: 120")
        );

        let wm_size = client.wm_size_get().await.unwrap();
        assert!(wm_size.stdout.contains("1920x1080"));

        let wm_set = client.wm_size_set(1281, 721).await.unwrap();
        assert_eq!(wm_set.width, 1280);
        assert_eq!(wm_set.height, 720);

        let wm_reset = client.wm_size_reset().await.unwrap();
        assert_eq!(wm_reset.exit_code, 0);

        let dpi_get = client.wm_density_get().await.unwrap();
        assert!(dpi_get.stdout.contains("240"));

        let dpi_set = client.wm_density_set(240).await.unwrap();
        assert_eq!(dpi_set.density, 240);

        let dpi_reset = client.wm_density_reset().await.unwrap();
        assert_eq!(dpi_reset.exit_code, 0);

        let mw_status = client.multi_window_status().await.unwrap();
        assert!(mw_status.multi_windows);
        assert!(mw_status.freeform_support);
        assert!(mw_status.force_resizable_activities);

        let mw_enable = client.multi_window_enable().await.unwrap();
        assert!(mw_enable.freeform_support);
        assert!(mw_enable.force_resizable_activities);
        assert!(mw_enable.non_resizable_multi_window);

        let tasks = client.task_list().await.unwrap();
        assert_eq!(tasks.raw_lines, 48);
        assert_eq!(tasks.tasks.len(), 2);
        assert_eq!(tasks.tasks[0].task_id, 101);
        assert_eq!(tasks.tasks[0].package, "org.fdroid.fdroid");
        assert!(tasks.tasks[0].activity.is_none());
        assert!(tasks.tasks[0].visible);
        assert_eq!(tasks.tasks[1].activity.as_deref(), Some(".App"));

        let resized = client
            .task_resize(
                101,
                BrokerTaskBounds {
                    left: 10,
                    top: 20,
                    right: 971,
                    bottom: 741,
                },
            )
            .await
            .unwrap();
        assert_eq!(resized.task_id, 101);
        assert_eq!(
            resized.bounds,
            BrokerTaskBounds {
                left: 10,
                top: 20,
                right: 970,
                bottom: 740,
            }
        );

        let focused = client.task_focus(101).await.unwrap();
        assert_eq!(focused.task_id, 101);

        // Verify all 21/21 allowlisted broker operations were exercised.
        assert_eq!(BROKER_ALLOWED_OPS.len(), 21);
        let seen = seen_ops.lock().unwrap();
        for op in BROKER_ALLOWED_OPS {
            assert!(
                seen.contains(*op),
                "expected broker op '{op}' to be round-tripped in 21/21 parity test"
            );
        }

        server.abort();
    }

    #[tokio::test]
    async fn broker_client_fails_closed_on_errors_invalid_json_and_malformed_signer() {
        let (sock, server) = spawn_mock_broker(|req| match req["op"].as_str().unwrap_or("") {
            "pm_list_packages" => {
                b"{\"ok\":false,\"code\":\"container_not_running\",\"error\":\"stopped\"}\n".to_vec()
            }
            "probe_runtime" => b"{not-valid-json\n".to_vec(),
            "pm_list_launcher_activities" => b"{\"stdout\":\"missing ok field\"}\n".to_vec(),
            "pm_package_signer" => {
                b"{\"ok\":true,\"package\":\"org.example.bad\",\"signer_sha256\":\"not-hex\",\"version_code\":1}\n".to_vec()
            }
            "get_prop" => b"{\"ok\":true,\"key\":\"ro.build.version.sdk\",\"value\":\"33\"}".to_vec(),
            "task_focus" => {
                b"{\"ok\":false,\"code\":\"ERR_TASK_NOT_FOUND\",\"error\":\"task 999 missing\"}\n".to_vec()
            }
            "task_list" => {
                b"{\"ok\":false,\"code\":\"ERR_BUSY\",\"error\":\"Broker connection limit reached\"}\n".to_vec()
            }
            "wm_density_set" => {
                b"{\"ok\":true,\"density\":160,\"stdout\":\"\",\"exit_code\":0}\n".to_vec()
            }
            "task_resize" => {
                b"{\"ok\":true,\"task_id\":999,\"bounds\":{\"left\":0,\"top\":0,\"right\":800,\"bottom\":600}}\n".to_vec()
            }
            _ => b"{\"ok\":false,\"code\":\"internal\",\"error\":\"boom\"}\n".to_vec(),
        })
        .await;

        let client = BrokerClient::new(sock);

        let err = client.pm_list_packages().await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::SessionNotRunning(_)));

        let err = client.probe_runtime().await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ContractUnverified(_)));

        let err = client.pm_list_launcher_activities().await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ContractUnverified(_)));

        let err = client
            .pm_package_signer("org.example.bad")
            .await
            .unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ContractUnverified(_)));

        let err = client.get_prop("ro.build.version.sdk").await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ContractUnverified(_)));

        let err = client.task_focus(999).await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::AppNotFound(_)));

        let err = client.task_list().await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ConcurrencyError(_)));

        let err = client.wm_density_set(240).await.unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ContractUnverified(_)));

        let err = client
            .task_resize(
                101,
                BrokerTaskBounds {
                    left: 0,
                    top: 0,
                    right: 800,
                    bottom: 600,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, WaydroidAdapterError::ContractUnverified(_)));

        server.abort();
    }

    #[test]
    fn broker_error_codes_match_python_daemon_uppercase_contract() {
        let timeout = Duration::from_secs(35);
        assert!(matches!(
            map_broker_error(
                "pm_list_packages",
                "ERR_RUNTIME_UNAVAILABLE",
                "stopped",
                timeout
            ),
            WaydroidAdapterError::SessionNotRunning(_)
        ));
        assert!(matches!(
            map_broker_error(
                "probe_runtime",
                "ERR_BUSY",
                "Broker connection limit reached",
                timeout
            ),
            WaydroidAdapterError::ConcurrencyError(_)
        ));
        assert!(matches!(
            map_broker_error(
                "task_focus",
                "ERR_TASK_NOT_FOUND",
                "task 99 not found",
                timeout
            ),
            WaydroidAdapterError::AppNotFound(_)
        ));
        assert!(matches!(
            map_broker_error("get_prop", "ERR_FORBIDDEN", "not allowed", timeout),
            WaydroidAdapterError::InvalidArgument(_)
        ));
        assert!(matches!(
            map_broker_error("get_prop", "ERR_INVALID_ARG", "bad key", timeout),
            WaydroidAdapterError::InvalidArgument(_)
        ));
        assert!(matches!(
            map_broker_error("shell", "ERR_UNSUPPORTED_OP", "nope", timeout),
            WaydroidAdapterError::InvalidArgument(_)
        ));
        assert!(matches!(
            map_broker_error("probe_runtime", "ERR_TIMEOUT", "slow", timeout),
            WaydroidAdapterError::CommandTimeout { .. }
        ));
    }
}
