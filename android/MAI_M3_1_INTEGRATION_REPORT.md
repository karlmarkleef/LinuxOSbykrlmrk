# MAI M3.1 — Integration Report

## Executive Summary

This report documents the integration of M3.1 components with each other and
with the existing M2 bridges (input/audio).

**Status: PARTIALLY IMPLEMENTED — CORE RUNTIME INTEGRATED — OTHER INTEGRATIONS PLANNED**

## 1. Integration Architecture

```
Android Application (in Waydroid/LXC container)
        |
        v
APK Manager (mai-package-manager)
        |  apk install/remove via pm
        v
ART / Android Process (per-app)
        |
        v
mai-android-runtime (AndroidRuntimeDriver)
        |  launch_app / stop_app / pause_app / resume_app
        v
mai-core (MaiRuntime, AppHandle, AppState)
        |
        +--> mai-window-bridge (WindowBridge + Hyprland IPC)
        +--> mai-input-bridge (uinput)
        +--> mai-audio-bridge (PipeWire)
        +--> mai-clipboard-bridge (STUB)
        +--> mai-notification-bridge (STUB)
        |
        v
mai-android-platform (AndroidContainerManager)
        |
        v
Waydroid / LXC container
        |
        v
Linux Kernel / PipeWire / Wayland / Hyprland
```

## 2. Completed Integrations

### 2.1 `mai-core` ↔ `mai-android-runtime`

**Files modified:**
- `android/mai-core/src/lib.rs` — `runtime_driver` field, `set_runtime_driver()`, `StartApp`/`StopApp`/`PauseApp`/`ResumeApp` driver dispatch
- `android/mai-core/src/runtime_driver.rs` — `AndroidRuntimeDriver` trait
- `android/mai-android-runtime/src/lib.rs` — `AndroidRuntime` implements `AndroidRuntimeDriver`; `wire_mai_runtime()` helper

**Integration points:**
- `MaiRuntime::send_command(StartApp(app_id))` → `driver.launch_app(app_id)` → real `am start` in container
- `MaiRuntime::send_command(StopApp(app_id))` → `driver.stop_app(app_id)` → real `am force-stop`
- `PauseApp`/`ResumeApp` → driver `pause_app`/`resume_app` (state transition only)
- When no driver is set: state machine transitions with warning log (graceful degradation)

### 2.2 `mai-android-runtime` ↔ M2 Bridges

| Bridge | Integration Point | Status |
|--------|----------------|--------|
| `mai-input-bridge` (`AndroidInputHandler`) | `with_input_handler()` — uinput device per app | Implemented |
| `mai-audio-bridge` (`PipeWireBackend`) | `with_audio_backend()` — PipeWire stream per app | Implemented |
| `mai-window-bridge` (`WindowBridge`) | `with_window_bridge()` — per-app Wayland window | Implemented (UI only, Hyprland IPC for commands) |

**Integration points:**
- `launch_app` creates PipeWire `Audio/Sink` stream per app
- `stop_app` closes stream and releases uinput association
- `launch_app` creates Wayland window via `WindowBridge::create_app_window`
- `stop_app` closes window via `WindowBridge::close_window`

### 2.3 `mai-android-runtime` ↔ `mai-android-platform`

**Integration points:**
- `with_container_manager()` accepts `Arc<AndroidContainerManager>`
- Container name captured for `lxc-attach -n <name> -- am start/force-stop`
- `container_name()` getter added to `AndroidContainerManager`

### 2.4 `mai-android-runtime` ↔ `mai-package-manager`

**Integration points:**
- `ApkInstaller::with_container_name()` accepts container name
- `install_apk()` validates APK via `mark-apk-inspector`, copies to container, runs `pm install`
- `remove_package()` runs `pm uninstall`
- `list_installed_packages()` runs `pm list packages`

## 3. Planned Integrations (Not Yet Implemented)

| Integration | Status | Blocker |
|-------------|--------|---------|
| `mai-core` ↔ `mai-window-bridge` real Hyprland IPC | PARTIAL — IPC client implemented, window address mapping not yet connected | Wayland foreign surface not yet bound to Hyprland window |
| `mai-clipboard-bridge` real Wayland/Android backends | STUB | Stub backends return no-op |
| `mai-notification-bridge` real D-Bus/Wayland backends | STUB | Stub backends |
| APK installation → `MaiRuntime.register_app` | PLANNED | `mark-apk-install` binary not yet built |
| App crash detection → `AppState::Crashed` | PLANNED | No container process exit monitoring |

## 4. Workspace Validation

| Command | Result |
|---------|--------|
| `cargo check --workspace` | Green (0 errors) |
| `cargo test --workspace` | 0 failures |
| `cargo fmt --all -- --check` | Clean |
| `cargo clippy --workspace --all-targets` | 0 errors |

**No regressions introduced.** M2.1 and M2.2 components untouched.

## 5. Test Results by Component

| Component | Unit Tests | Integration Tests | Total | Hardware-gated |
|-----------|-----------|-------------------|-------|----------------|
| `mai-android-runtime` | 8 passed | 0 | 8 | Yes (container) |
| `mai-audio-bridge` | 9 passed | 3 passed | 12 | Yes (PipeWire daemon) |
| `mai-input-bridge` | 13 passed | 5 passed | 18 | Yes (`/dev/uinput`) |
| `mai-package-manager` | 7 passed | 0 | 7 | No |
| `mai-window-bridge` | 7 passed | 0 | 7 | Yes (Hyprland) |
| `mai-core` | 4 passed | 0 | 4 | No |
| Other crates | 0 | 0 | 0 | — |
| **Total** | **48** | **8** | **56** | — |

## 6. Known Integration Limitations

- Window lifecycle ↔ app lifecycle is wired at the `AndroidRuntime` level, but real Hyprland window rules/focus are not yet applied
- Clipboard and notifications bridges remain stubs (no real data transfer)
- APK installation not yet integrated with `MaiRuntime.register_app`
- No container process exit monitoring (crash detection)

## 7. Files Modified / Created

### Created:
- `android/mai-android-runtime/Cargo.toml`
- `android/mai-android-runtime/src/lib.rs`
- `android/mai-core/src/runtime_driver.rs`
- `android/mai-window-bridge/src/hyprland_ipc.rs`
- `android/apk-installer/src/lib.rs`

### Modified:
- `android/Cargo.toml` — added `mai-android-runtime`, `apk-installer` as workspace members; added path deps
- `android/mai-core/src/lib.rs` — `runtime_driver` module, `runtime_driver` field, `set_runtime_driver`, driver dispatch, `ProcessLaunchFailed`/`ProcessStopFailed` errors
- `android/mai-core/src/runtime_driver.rs` — **NEW** — `AndroidRuntimeDriver` trait
- `android/mai-android-platform/src/lib.rs` — added `container_name()` getter
- `android/mai-window-bridge/src/hyprland_ipc.rs` — **NEW** — Real PipeWire backend
- `android/mai-window-bridge/src/window_manager.rs` — Hyprland IPC integration
- `android/mai-window-bridge/src/lib.rs` — Added `pub mod hyprland_ipc`
- `android/mai-package-manager/src/apk_installer.rs` — Real APK install/remove via `pm`
- `android/mai-package-manager/Cargo.toml` — Added `mark-apk-inspector` dep
- `android/apk-installer/src/lib.rs` — **NEW** — Library entry point
- `android/apk-installer/src/main.rs` — Use library module instead of private copy
- `android/apk-installer/Cargo.toml` — Added `[lib]` section

---

*Report generated: 2026-11-18*  
*MAI M3.1 Integration Report*
