# Waydroid Adapter Contract

## Interface Overview

The Waydroid Adapter (`mai-waydroid-adapter`) provides a clean abstraction over Waydroid's CLI and DBus interfaces. All Waydroid interaction is contained within this crate.

## WaydroidAdapterTrait

```rust
#[async_trait]
pub trait WaydroidAdapterTrait: Send + Sync {
    async fn initialize(&self) -> WaydroidResult<()>;
    async fn is_available(&self) -> bool;
    async fn version_info(&self) -> Option<VersionInfo>;
    async fn install_apk(&self, apk_path: &PathBuf) -> WaydroidResult<InstallResult>;
    async fn remove_app(&self, package_name: &str) -> WaydroidResult<()>;
    async fn launch_app(&self, app_id: &AppId) -> WaydroidResult<LaunchResult>;
    async fn list_apps(&self) -> WaydroidResult<Vec<AppInfo>>;
    async fn get_app_info(&self, package_name: &str) -> WaydroidResult<Option<AppInfo>>;
    async fn get_prop(&self, key: &str) -> WaydroidResult<Option<String>>;
    async fn set_prop(&self, key: &str, value: &str) -> WaydroidResult<()>;
    async fn runtime_status(&self) -> WaydroidResult<RuntimeStatus>;
    async fn start_session(&self) -> WaydroidResult<()>;
    async fn stop_session(&self) -> WaydroidResult<()>;
    async fn shutdown(&self, stop_session: bool) -> WaydroidResult<()>;
}
```

## SessionManagerTrait

```rust
#[async_trait]
pub trait SessionManagerTrait: Send + Sync {
    async fn start_session(&self) -> WaydroidResult<()>;
    async fn stop(&self) -> WaydroidResult<()>;
}
```

## Data Models

### VersionInfo
- `version`: String (e.g., "1.6.3")
- `android_version`: String (e.g., "13")
- `lineageos_version`: Option<String>
- `build_date`: Option<String>
- `git_commit`: Option<String>

### SessionStatus
- `state`: SessionState (Stopped/Starting/Running/Stopping/Failed/Unknown)
- `container_name`: Option<String>
- `container_pid`: Option<u32>
- `started_at`: Option<SystemTime>
- `binder_ready`: bool
- `android_booted`: bool
- `surfaceflinger_ready`: bool
- `package_manager_ready`: bool

### AppInfo
- `package_name`: String
- `label`: String
- `version_name`: String
- `version_code`: i32
- `installed`: bool
- `icon_path`: Option<String>
- `permissions`: Vec<String>
- `native_abi`: Vec<String>
- `min_sdk_version`: Option<i32>
- `target_sdk_version`: Option<i32>

### InstallResult
- `success`: bool
- `package_name`: String
- `version_name`: Option<String>
- `version_code`: Option<i32>
- `is_update`: bool
- `output`: String

### LaunchResult
- `success`: bool
- `package_name`: String
- `activity_name`: String
- `pid`: Option<u32>
- `window_id`: Option<u64>
- `output`: String

### RuntimeStatus
- `version`: Option<VersionInfo>
- `session`: SessionStatus
- `health`: HealthStatus
- `timestamp`: SystemTime

## Mock Backend

For offline testing, `WaydroidAdapterConfig { use_mock: true, mock_config: Some(...) }` provides a simulated Waydroid that:
- Reports version "1.6.3", Android 13, LineageOS 20
- Simulates session start/stop lifecycle
- Tracks installed apps in memory
- Supports injecting command failures
- Returns mock property values

**Important**: Mock tests verify logic only. They do NOT verify Waydroid runtime behavior.

## Version Compatibility

- Minimum supported: Waydroid 1.4.0
- Recommended: Waydroid 1.6.3
- Known good: 1.6.x, 1.5.x
- Known bad: 1.3.x and earlier

## Error Handling

All Waydroid-specific errors are normalized to `WaydroidAdapterError`:
- `NotInstalled` — waydroid CLI not found
- `IncompatibleVersion` — version too old
- `NotInitialized` — adapter not initialized
- `SessionNotRunning` — session not active
- `SessionStartFailed` / `SessionStopFailed` — lifecycle errors
- `CommandFailed` / `CommandTimeout` — CLI execution errors
- `InstallFailed` / `RemoveFailed` / `LaunchFailed` — operation errors
- `AppNotFound` — package not installed
- `PropNotFound` / `PropSetFailed` — property errors
- `HealthCheckFailed` — runtime unhealthy
- `UnsupportedVersion` — version below minimum
- `ConcurrencyError` — concurrent operation conflict
- `BinderUnavailable` / `GraphicsUnavailable` — subsystem unavailable

## Design Constraints

1. **No LXC Management** — Waydroid owns the container; adapter only uses Waydroid APIs
2. **No direct CLI calls from other crates** — all Waydroid interaction goes through the adapter
3. **Mock for testing** — mock backend enables offline unit testing without Waydroid installed
4. **Fail-closed** — errors are reported, never silently ignored
5. **Version-aware** — explicit version detection and compatibility checking
