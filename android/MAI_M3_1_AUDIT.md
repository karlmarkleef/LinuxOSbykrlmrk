# MAI M3.1 — Deep Codebase Audit Report

**Date:** 2026-11-18  
**Milestone:** M3.1 — Full Android Desktop Integration  
**Scope:** All workspace crates relevant to M3.1  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Executive Summary

The MAI codebase contains substantial foundational components for M3.1, but several
critical subsystems are missing or stubbed. The existing M2.1 (input via uinput)
and M2.2 (audio via PipeWire) backends are complete and validated. The M3
runtime (`mai-android-runtime`) binds app lifecycle to Android processes but
lacks APK management, real Hyprland IPC, process crash monitoring, clipboard,
and notification integration.

**Overall status: PARTIALLY IMPLEMENTED — FOUNDATION COMPLETE, KEY SUBSYSTEMS MISSING**

## 2. Component-by-Component Audit

### 2.1 `mai-core` — Application Lifecycle Core

**File:** `android/mai-core/src/lib.rs`, `app_lifecycle.rs`, `app_state.rs`, `ipc.rs`, `metadata.rs`, `runtime_driver.rs`

**Status:** COMPLETE (well-designed foundation)

**Components:**
- `AppState` state machine with validated transitions (Stopped→Starting→Running→Paused→Resuming→Stopping→Suspended→Restoring→Crashed)
- `AppHandle` — per-app command channel (`AppCommand`), state RwLock, runtime info, window ID association
- `MaiRuntime` — central registry of `AppHandle`s, IPC command/event channels (`RuntimeCommand`/`RuntimeEvent`)
- `AndroidRuntimeDriver` trait — process lifecycle contract (`launch_app`, `stop_app`, `pause_app`, `resume_app`, `app_pid`)
- `AppMetadata`, `AppConfig`, `ResourceLimits`, `RestartPolicy`

**Gaps:**
- No process monitoring/crash detection (state transitions but no OS-level process observation)
- No APK registration flow (apps register manually via `AppConfig`)

### 2.2 `mai-android-runtime` — Android Runtime Driver

**File:** `android/mai-android-runtime/src/lib.rs`

**Status:** IMPLEMENTED

**Components:**
- `AndroidRuntime` implements `AndroidRuntimeDriver`
- `launch_app()` — `am start` via `lxc-attach`, creates PipeWire stream, uinput association, Wayland window
- `stop_app()` — `am force-stop`, closes audio stream and window
- `pause_app()`/`resume_app()` — state transition only
- `AppProcessInfo` — tracks pid, state, window_id, audio_route, input_route

**Gaps:**
- No APK installation/removal
- No crash detection (relies on `am force-stop` succeeding)
- `pause_app`/`resume_app` only transition state (no actual `am` calls)

### 2.3 `mai-android-platform` — Container Management

**File:** `android/mai-android-platform/src/lib.rs` (+ container, image, network, properties, storage)

**Status:** IMPLEMENTED (LXC/Waydroid container foundation)

**Components:**
- `AndroidContainerManager` — initialize, create/start/stop/destroy containers
- `ContainerState` — Created, Starting, Running, Paused, Stopping, Stopped, Failed, Destroyed
- `NetworkManager` — bridge creation, veth pairs
- `StorageManager` — overlayfs/btrfs/zfs storage
- `ImageManager` — image pull/build (stubbed)

**Gaps:**
- `ImageManager` methods are stubs
- No per-app installation within container

### 2.4 `mai-window-bridge` — Window Management

**File:** `android/mai-window-bridge/src/lib.rs`, `window_manager.rs`, `surface_control.rs`, `surface_sync.rs`, `wayland_foreign.rs`

**Status:** PARTIALLY IMPLEMENTED

**Components:**
- `WindowBridge` — create_app_window, resize, move, close, minimize, maximize, focus
- `WindowManager` — in-memory window/surface state, `hyprland_socket` field **stored but never used**
- `SurfaceControlManager` — in-memory `AndroidSurface` registry (stub)
- `WaylandForeignManager` — **explicit stub** ("minimal stub implementation for compilation purposes")

**Critical gaps:**
- `hyprland_socket` is stored but **never used** for real Hyprland IPC
- `WaylandForeignManager` does not implement `wp_foreign_dynamic`/`wl_surface`
- No real surface buffer allocation or presentation

### 2.5 `mai-input-bridge` — Input (M2.1)

**Status:** COMPLETE — real uinput backend

**Components:**
- `AndroidInputHandler` — RAII `OwnedFd`, `UI_DEV_CREATE`/`UI_DEV_DESTROY`, `write(struct input_event)`
- Keyboard, pointer, scroll, touch, multitouch injection
- Android→Linux keycode translation, pressed-key tracking

### 2.6 `mai-audio-bridge` — Audio (M2.2)

**Status:** COMPLETE — real PipeWire backend

**Components:**
- `PipeWireBackend` — retained `ThreadLoopRc`/`ContextRc`/`CoreRc`/`RegistryRc`/`StreamRc`
- Registry-based device enumeration, spa format Pod building
- Buffer I/O via `dequeue_buffer()`/`datas_mut()`

### 2.7 `mai-clipboard-bridge` — Clipboard

**Status:** STUBBED

**Components:**
- `ClipboardBridge` — start/stop/sync loop (data model complete)
- `WaylandClipboard`, `AndroidClipboard` — **stubs** (return `None`/`Ok(())`)
- `SyncManager::sync_once()` — **no-op**

### 2.8 `mai-notification-bridge` — Notifications

**Status:** STUBBED

**Components:**
- `AndroidNotification` — complete data model
- `NotificationBridgeError` — uses `zbus::Error` (D-Bus)
- Backend modules (`android_listener`, `notification_manager`, `wayland_notifications`) exist but unimplemented

### 2.9 `apk-installer` — APK Inspection

**File:** `android/apk-installer/src/main.rs`, `src/apk.rs`

**Status:** IMPLEMENTED (inspection only)

**Components:**
- `mark-apk-inspect` — validates APK, detects ABIs, determines ARM translation need
- Pure-Rust ZIP central directory reader (no external crates)
- **No installation or removal capability**

## 3. Missing Components (M3.1 Scope)

| Component | Status | Required For |
|-----------|--------|--------------|
| APK install/remove | Missing (inspection only) | Phase 2 |
| Real Hyprland IPC | Socket stored, unused | Phase 3 |
| Process crash monitoring | Missing | Phase 4 |
| Clipboard backends | Stub | Phase 5 |
| Notification backends | Stub | Phase 6 |
| Runtime integration of new subsystems | Missing | Phase 7 |

## 4. Recommended M3.1 Architecture

```
Android Application (in Waydroid/LXC container)
        |
        v
APK Manager (mai-apk-manager)  <-- install/remove via pm install/pm uninstall
        |
        v
ART / Android Process (per-app)
        |
        v
Process Monitor (mai-android-runtime extension)  <-- am start/force-stop + crash detection
        |
        v
mai-core (AppHandle, AppState, MaiRuntime)
        |
        +--> Window Bridge (Hyprland IPC + Wayland foreign surface)
        +--> Input Bridge (uinput)
        +--> Audio Bridge (PipeWire)
        +--> Clipboard Bridge (Wayland + Android)
        +--> Notification Bridge (D-Bus + Wayland)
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

## 5. Dependencies

No new external crates strictly required for core integration. Existing workspace deps
(tokio, anyhow, thiserror, serde, uuid, zbus for notifications) are sufficient.

Potential additions:
- `zbus` — already a dependency of mai-notification-bridge (D-Bus for NotificationListenerService)
- `wayland-client` / `smithay-client-toolkit` — already workspace deps (for real foreign surface)

## 6. WSL2 Limitations

- Waydroid/LXC containers require kernel modules and privileges not available in WSL2
- No Hyprland compositor → window bridge tests skip
- No PipeWire daemon → audio integration tests skip
- No `/dev/uinput` → input integration tests skip
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without hardware

## 7. Files to Create / Modify

### Create:
- `android/mai-apk-manager/Cargo.toml`
- `android/mai-apk-manager/src/lib.rs`
- `android/mai-apk-manager/src/install.rs`
- `android/mai-apk-manager/src/remove.rs`

### Modify:
- `android/Cargo.toml` — add `mai-apk-manager` to workspace members
- `android/mai-window-bridge/src/window_manager.rs` — real Hyprland IPC
- `android/mai-window-bridge/src/lib.rs` — wire Hyprland IPC
- `android/mai-android-runtime/src/lib.rs` — process monitoring, clipboard/notification integration
- `android/mai-clipboard-bridge/src/*.rs` — real backends
- `android/mai-notification-bridge/src/*.rs` — real backends

### Reports:
- `android/MAI_M3_1_AUDIT.md` (this file)
- `android/MAI_M3_1_APK_REPORT.md`
- `android/MAI_M3_1_HYPRLAND_REPORT.md`
- `android/MAI_M3_1_PROCESS_MONITOR_REPORT.md`
- `android/MAI_M3_1_CLIPBOARD_REPORT.md`
- `android/MAI_M3_1_NOTIFICATION_REPORT.md`
- `android/MAI_M3_1_INTEGRATION_REPORT.md`
- `android/MAI_M3_1_TEST_REPORT.md`

---

*Audit generated: 2026-11-18*  
*MAI M3.1 Deep Codebase Audit*
