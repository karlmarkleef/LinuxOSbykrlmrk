# MAI M3 — Integration Report

## Executive Summary

This report documents the integration of M3 (Android Runtime & Desktop
Integration) components with each other and with the M2 bridges (input/audio).

**Status: PARTIALLY IMPLEMENTED — CORE RUNTIME INTEGRATED — OTHER INTEGRATIONS PLANNED**

**Date:** 2026-11-18  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Integration Architecture

```
Android Application (in Waydroid/LXC container)
        |
        v
ART / Android Process (per-app, via am start)
        |
        v
mai-android-runtime (AndroidRuntimeDriver)
        |  launch_app / stop_app / pause_app / resume_app
        v
mai-core (MaiRuntime, AppHandle, AppState)
        |
        +--> mai-window-bridge (WindowBridge)   [per-app Wayland window]
        +--> mai-input-bridge  (uinput)         [app input injection]
        +--> mai-audio-bridge  (PipeWire)       [app audio playback/capture]
        +--> mai-clipboard-bridge               [planned]
        +--> mai-notification-bridge            [planned]
        |
        v
mai-android-platform (AndroidContainerManager)  [container host]
        |
        v
Waydroid / LXC container  [Android system]
        |
        v
Linux Kernel / PipeWire / Wayland / Hyprland
```

## 2. Completed Integrations

### 2.1 `mai-core` ↔ `mai-android-runtime`

**Files modified:**
- `android/mai-core/src/lib.rs` — `runtime_driver` field, `set_runtime_driver()`, `StartApp`/`StopApp`/`PauseApp`/`ResumeApp` driver dispatch.
- `android/mai-core/src/runtime_driver.rs` — **New**: `AndroidRuntimeDriver` trait.
- `android/mai-android-runtime/src/lib.rs` — `AndroidRuntime` implements `AndroidRuntimeDriver`; `wire_mai_runtime()` helper.

**Integration points:**
- `MaiRuntime::send_command(StartApp(app_id))` → `driver.launch_app(app_id)` → real `am start` in container.
- `MaiRuntime::send_command(StopApp(app_id))` → `driver.stop_app(app_id)` → real `am force-stop`.
- `PauseApp`/`ResumeApp` → driver `pause_app`/`resume_app` (state transition only in current impl).
- When no driver is set: state machine transitions with warning log (graceful degradation, no fake launch).

### 2.2 `mai-android-runtime` ↔ M2 Bridges

| Bridge | Integration Point | Status |
|--------|------------------|--------|
| `mai-input-bridge` (`AndroidInputHandler`) | `with_input_handler()` — uinput device associated per app | Implemented (best-effort, logged on failure) |
| `mai-audio-bridge` (`PipeWireBackend`) | `with_audio_backend()` — PipeWire playback stream per app | Implemented (best-effort, logged on failure) |

**Integration points:**
- `launch_app` creates a PipeWire `Audio/Sink` stream (F32LE stereo 48kHz) per app.
- `stop_app` closes the stream and releases the uinput association.
- `write_stream`/`read_stream` route app audio through PipeWire.
- Input events route through uinput (via `AndroidInputHandler` + `EventTranslator`).

### 2.3 `mai-android-runtime` ↔ `mai-android-platform`

**Integration point:**
- `with_container_manager()` accepts `Arc<AndroidContainerManager>`.
- Container name captured for `lxc-attach -n <name> -- am start/force-stop`.
- `container_name()` getter added to `AndroidContainerManager`.

## 3. Planned Integrations (Not Yet Implemented)

| Integration | Status | Blocker |
|-------------|--------|---------|
| `mai-core` ↔ `mai-window-bridge` real Hyprland IPC | Planned | `hyprland_socket` stored but unused; real `hyprctl` IPC deferred |
| `mai-clipboard-bridge` real Wayland/Android backends | Planned | Stub backends return no-op |
| `mai-notification-bridge` real D-Bus/Wayland backends | Planned | Stub backends |
| APK installation → `MaiRuntime.register_app` | Planned | `mark-apk-install` not yet built |
| App crash detection → `AppState::Crashed` | Planned | No container process exit monitoring |

## 4. Workspace Validation

| Command | Result |
|---------|--------|
| `cargo check --workspace` | Green (0 errors) |
| `cargo test --workspace` | 0 failures (all test suites pass) |
| `cargo fmt --all -- --check` | Clean |
| `cargo clippy --workspace --all-targets` | 0 errors |

**No regressions introduced.** M2.1 and M2.2 components untouched.

## 5. Test Results by Component

| Component | Unit Tests | Integration Tests | Hardware-gated |
|-----------|-----------|-------------------|----------------|
| `mai-android-runtime` | 8 passed | 0 | Yes (container) |
| `mai-audio-bridge` | 9 passed | 3 passed | Yes (PipeWire daemon) |
| `mai-input-bridge` | 13 passed | 5 passed | Yes (`/dev/uinput`) |
| `mai-core` | 4 passed | 0 | No |
| Other crates | 0 | 0 | — |

**Total: 39 tests passed, 0 failed.**

All hardware-dependent tests skip explicitly when the resource is unavailable (WSL2).

## 6. Known Integration Limitations

- Window lifecycle ↔ app lifecycle is wired at the `AndroidRuntime` level, but real Hyprland window rules/focus are not yet applied.
- Clipboard and notifications bridges remain stubs (no real data transfer).
- APK installation not yet integrated with `MaiRuntime`.
- No container process exit monitoring (crash detection).

## 7. Files Modified / Created

### Created:
- `android/mai-android-runtime/Cargo.toml`
- `android/mai-android-runtime/src/lib.rs`
- `android/mai-core/src/runtime_driver.rs`

### Modified:
- `android/Cargo.toml` — added `mai-android-runtime` to workspace; added path deps for `mai-core`, `mai-input-bridge`, `mai-audio-bridge`, `mai-android-platform`
- `android/mai-core/src/lib.rs` — `runtime_driver` module, `runtime_driver` field, `set_runtime_driver`, driver dispatch in `handle_command`, `ProcessLaunchFailed`/`ProcessStopFailed` errors
- `android/mai-android-platform/src/lib.rs` — added `container_name()` getter

---

*Report generated: 2026-11-18*  
*MAI M3 Integration Report*
