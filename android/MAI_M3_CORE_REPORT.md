# MAI M3 — Core Runtime Report

## Executive Summary

This report documents the Milestone 3 (Android Runtime & Desktop Integration) core
runtime implementation: the new `mai-android-runtime` crate and its integration
with `mai-core`.

**Status: IMPLEMENTED — COMPILATION VALIDATED — UNIT TESTS PASSING — PHYSICAL VALIDATION PENDING**

The core runtime binds `mai-core`'s application lifecycle state machine to real
Android processes (ART) running inside a Waydroid/LXC container, and routes each
app's audio (PipeWire) and input (uinput) to the M2 bridges.

## 1. New Crate: `mai-android-runtime`

**Location:** `android/mai-android-runtime/`  
**Members:** `src/lib.rs`, `Cargo.toml`

### 1.1 `AndroidRuntimeDriver` trait (defined in `mai-core`)

To avoid a circular dependency between `mai-core` and `mai-android-runtime`, the
driver contract lives in `mai-core/src/runtime_driver.rs` and is re-exported
from `mai-core`:

```rust
#[async_trait::async_trait]
pub trait AndroidRuntimeDriver: Send + Sync {
    async fn launch_app(&self, app_id: &AppId) -> MaiResult<u32>;
    async fn stop_app(&self, app_id: &AppId) -> MaiResult<()>;
    async fn pause_app(&self, app_id: &AppId) -> MaiResult<()>;
    async fn resume_app(&self, app_id: &AppId) -> MaiResult<()>;
    async fn app_pid(&self, app_id: &AppId) -> MaiResult<Option<u32>>;
}
```

`MaiRuntime` gained:
- `runtime_driver: Arc<ParkingRwLock<Option<Arc<dyn AndroidRuntimeDriver>>>>`
- `set_runtime_driver(driver: Arc<dyn AndroidRuntimeDriver>)`
- `StartApp`/`StopApp`/`PauseApp`/`ResumeApp` commands now drive the driver when
  present, otherwise transition the state machine and log a warning (graceful
  degradation — no fake launch).

### 1.2 `AndroidRuntime` (concrete driver)

- Launches apps via `am start <package>/<activity>` inside the container
  (`lxc-attach`), parses the PID from output (best effort).
- Stops apps via `am force-stop <package>`.
- Creates a PipeWire playback stream (`Audio/Sink`, F32LE stereo, 48kHz) per
  app via `PipeWireBackend::open_stream`.
- Associates the uinput device with the app (input route).
- Creates a per-app Wayland window via `WindowBridge::create_app_window`.
- Tracks `app_id → AppProcessInfo` (pid, state, window_id, audio/input routes,
  started/stopped timestamps).

### 1.3 Graceful degradation

When no container driver is configured:
- `launch_app` returns `ResourceUnavailable("Android container not available")`.
- `stop_app` returns `AppNotFound` (unregistered) or `AppNotRunning`.
- `MaiRuntime::send_command(StartApp)` transitions state and logs a warning —
  never fabricates a process.

### 1.4 Thread safety

- `apps` map uses `tokio::sync::RwLock` (held only across non-await sections;
  guards dropped before any `.await` on `Command::output()` or bridge calls).
- Container name captured once at construction; no cross-await lock holding.

## 2. `mai-core` Changes

| File | Change |
|------|--------|
| `src/runtime_driver.rs` | **New**: `AndroidRuntimeDriver` trait + `NoopDriver` test |
| `src/lib.rs` | Added `pub mod runtime_driver`, `pub use AndroidRuntimeDriver`, `runtime_driver` field, `set_runtime_driver`, `StartApp`/`StopApp`/`PauseApp`/`ResumeApp` driver dispatch, `ProcessLaunchFailed`/`ProcessStopFailed` error variants |

## 3. Test Results

| Test | Result |
|------|--------|
| `android_runtime_constructs_without_container` | PASS |
| `app_process_info_default` | PASS |
| `event_translator_default_constructs` | PASS |
| `parse_pid_from_am_output_works` | PASS |
| `parse_pid_from_am_output_missing` | PASS |
| `launch_app_without_container_is_resource_unavailable` | PASS |
| `stop_app_without_container_is_resource_unavailable` | PASS |
| `app_pid_without_app_is_not_found` | PASS |
| `cargo check --workspace` | Green |
| `cargo clippy --workspace --all-targets` | 0 errors |

## 4. Dependencies Added

None beyond existing workspace deps. `mai-android-runtime` depends on:
`mai-core`, `mai-window-bridge`, `mai-input-bridge`, `mai-audio-bridge`,
`mai-android-platform` (all workspace path crates).

## 5. Known Limitations

- Real process launch requires LXC/Waydroid container + `am` binary — not
  available in WSL2; tests that exercise it skip/fail gracefully with
  `ResourceUnavailable`.
- PipeWire/uinput route creation is best-effort: failures are logged, not fatal
  (app still launches).
- `pause_app`/`resume_app` currently only transition state (container-level
  pause/resume via `am` is deferred future work).

## 6. Next Steps

- APK management (`mark-apk-install` building on `mark-apk-inspect`).
- Window bridge real integration (Hyprland IPC).
- Clipboard + notifications real backends.
- Physical hardware validation on native Linux.

---

*Report generated: 2026-11-18*  
*MAI M3 Core Runtime Report*
