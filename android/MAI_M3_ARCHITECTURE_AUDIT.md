# MAI M3 — Architecture Audit Report

**Date:** 2026-11-18  
**Milestone:** M3 — Android Runtime & Desktop Integration  
**Scope:** Workspace crates relevant to M3 (mai-core, mai-android-platform, mai-window-bridge, mai-notification-bridge, mai-clipboard-bridge, apk-installer, mai-input-bridge, mai-audio-bridge)  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Executive Summary

The MAI codebase already contains substantial foundational components for M3:

- **mai-core**: Complete app lifecycle state machine (`AppState`), `AppHandle`, `MaiRuntime` with IPC command channels, `AppMetadata`, `AppConfig`, resource limits.
- **mai-android-platform**: Container management (LXC-based), networking, storage, image management with `AndroidContainerManager`.
- **mai-window-bridge**: `WindowBridge`, `WindowManager`, `SurfaceControlManager`, `AndroidSurface`, Hyprland socket integration, `WaylandForeignManager` (stub).
- **mai-notification-bridge**: `AndroidNotification` (full data model), `NotificationBridgeError` (D-Bus via zbus), `NotificationConfig`.
- **mai-clipboard-bridge**: `ClipboardBridge`, `ClipboardContent`, `ClipboardFormat`, `SyncManager` (stub backends).
- **apk-installer**: `mark-apk-inspect` — pure-Rust APK inspector (ABI detection, validation).
- **mai-input-bridge** (M2.1): Real uinput backend, Android↔Linux key translation, pressed-key tracking.
- **mai-audio-bridge** (M2.2): Real PipeWire backend, retained stream objects, registry enumeration, buffer I/O.

**Critical gaps** that prevent M3 from being functional:

| # | Gap | Severity |
|---|-----|----------|
| 1 | No `mai-android-runtime` crate — no crate that ties app lifecycle (mai-core) to actual Android process execution | High |
| 2 | No APK *installation* — only APK *inspection* (apk-installer) exists | High |
| 3 | No application *launch* binding — mai-core has state machine but no path to start an actual Android process/ART runtime | High |
| 4 | `WaylandForeignManager` is a stub — no real foreign-surface protocol integration | High |
| 5 | Clipboard backends (`WaylandClipboard`, `AndroidClipboard`) are stubs — `sync_once()` is a no-op | High |
| 6 | Notification backends are stubs — no D-Bus listener service, no Wayland notification emission | High |
| 7 | No integration between `mai-core` (app lifecycle) and `mai-window-bridge` (windows) — window lifecycle is not synchronized with app lifecycle | High |
| 8 | No integration between `mai-core`/`mai-android-platform` and M2 bridges (input/audio) — Android app audio/input not routed to PipeWire/uinput | High |
| 9 | No `mpris`/`layer-shell` or Hyprland IPC integration in window manager — `hyprland_socket` is stored but never used | Medium |

## 2. Existing Component Analysis

### 2.1 mai-core (Android App Lifecycle)

**File:** `android/mai-core/src/lib.rs`, `app_lifecycle.rs`, `app_state.rs`, `ipc.rs`, `metadata.rs`

**Status:** Well-designed foundation. Contains:

- `AppState` state machine with validated transitions (Stopped→Starting→Running→Paused→Resuming→Stopping→Suspended→Restoring→Crashed).
- `AppHandle` — per-app command channel (`AppCommand`), state RwLock, runtime info, window ID association.
- `MaiRuntime` — central registry of `AppHandle`s, IPC command/event channels, `RuntimeCommand`/`RuntimeEvent`.
- `AppLifecycleManager` — app create/get/remove/list, window ID allocation.
- `AppMetadata` — package name, activity, label, version, icon, permissions, ABI support flags, ARM translation flag.
- `AppConfig` — window config, resource limits, restart policy.
- `ResourceLimits` — memory, CPU, GPU memory, FD limits.

**Gap:** The state machine transitions app state but never actually starts/stops an Android process. `AppCommand::Start` sets state to `Starting` but nothing launches ART or binds to an Android activity.

### 2.2 mai-android-platform (Container Management)

**File:** `android/mai-android-platform/src/lib.rs` (+ container, image, network, properties, storage)

**Status:** Solid LXC/Waydroid container foundation. Contains:

- `AndroidContainerManager` — initialize, create/start/stop/destroy containers, exec commands, snapshots.
- `ContainerState` — Created, Starting, Running, Paused, Stopping, Stopped, Failed, Destroyed.
- `NetworkManager` — bridge creation, veth pairs.
- `StorageManager` — overlayfs/btrfs/zfs storage.
- `ImageManager` — image pull/build (stubbed).
- Uses `lxc-create`/`lxc-start`/`lxc-stop`/`lxc-attach` CLI tools.

**Gap:** This manages the *container* (the whole Android system), not individual *applications* within it. M3 needs per-application launch within the container.

### 2.3 mai-window-bridge (Hyplaland/Wayland Windows)

**File:** `android/mai-window-bridge/src/lib.rs`, `window_manager.rs`, `surface_control.rs`, `surface_sync.rs`, `wayland_foreign.rs`

**Status:** Partial implementation. Contains:

- `WindowBridge` — create_app_window, resize, move, close, minimize, maximize, focus, damage_region.
- `WindowManager` — in-memory window/surface state, `hyprland_socket` field (unused).
- `SurfaceControlManager` — in-memory AndroidSurface registry (stub).
- `AndroidSurface` — surface_id, app_id, config, damage region, frame tracking.
- `WaylandForeignManager` — **explicit stub** ("minimal stub implementation for compilation purposes").
- `SurfaceSyncManager` — sync config, damage scheduling.

**Gap:** `WaylandForeignManager` does not implement the actual `wp_foreign_dynamic` / `wl_surface` protocol. `hyprland_socket` is stored but never used for Hyprland IPC. No real surface buffer allocation or presentation.

### 2.4 mai-notification-bridge

**File:** `android/mai-notification-bridge/src/lib.rs` (+ android_listener, notification_manager, wayland_notifications)

**Status:** Complete data model (`AndroidNotification`, `NotificationChannel`, `NotificationAction`, etc.), `NotificationBridgeError` uses `zbus` (D-Bus). Backend modules exist but were not fully reviewed.

**Gap:** No actual D-Bus `NotificationListenerService` binding, no Wayland notification emission (no `layer-shell` / `xdg_toplevel` notification surface).

### 2.5 mai-clipboard-bridge

**File:** `android/mai-clipboard-bridge/src/lib.rs` (+ android_clipboard, sync, wayland_clipboard)

**Status:** Complete data model (`ClipboardContent`, `ClipboardFormat`, `ClipboardSource`), `ClipboardBridge` with start/stop/sync loop. Backends (`WaylandClipboard`, `AndroidClipboard`) are stubs returning `None`/`Ok(())`. `SyncManager::sync_once()` is a no-op.

**Gap:** No real Wayland data-device or Android clipboard-service integration.

### 2.6 apk-installer (mark-apk-inspect)

**File:** `android/apk-installer/src/main.rs`, `src/apk.rs`

**Status:** Working pure-Rust APK inspector. Validates APK, detects ABIs (arm64-v8a, armeabi-v7a, x86_64, x86), determines ARM translation need.

**Gap:** Inspection only — no installation, no package manager integration, no launch.

### 2.7 M2 Bridges (input/audio)

**Status:** Both complete (M2.1/M2.2). `mai-input-bridge` provides uinput injection; `mai-audio-bridge` provides PipeWire playback/capture.

**Gap:** Neither is integrated with `mai-core` (app lifecycle) or `mai-android-platform` (container). Android app audio/input is not routed to PipeWire/uinput.

## 3. Missing Components (M3 Scope)

| Component | Status | Required for M3 |
|-----------|--------|-----------------|
| `mai-android-runtime` crate | **Missing** | App → ART process binding, per-app lifecycle execution |
| APK installation | Missing (inspection only) | `mark-apk-install` binary + package manager |
| Application launch | Missing | Bind `AppCommand::Start` to actual Android process start |
| Wayland foreign surface | Stub | Real `wp_foreign_dynamic` / `wl_surface` integration |
| Clipboard backends | Stub | Wayland data device + Android clipboard service |
| Notification backends | Stub | D-Bus listener + Wayland notification emission |
| Hyprland IPC | Socket stored, unused | `hyprctl`/IPC for window rules, focus, workspace |
| App↔Window integration | Missing | Window created/destroyed with app start/stop |
| App↔Input/Audio integration | Missing | Route app input/audio to uinput/PipeWire |

## 4. Recommended M3 Architecture

```
Android Application (in Waydroid container)
        |
        v
ART / Android Process (per-app)
        |
        v
mai-android-runtime (NEW)  <-- binds app lifecycle to process
        |  AppCommand (start/stop/pause/resume)
        v
mai-core (AppHandle, AppState, MaiRuntime)
        |
        +--> mai-window-bridge (WindowBridge)  <-- per-app Wayland window
        |       +--> WaylandForeignManager (wp_foreign_dynamic)
        |       +--> Hyprland IPC (hyprland socket)
        |
        +--> mai-input-bridge (uinput)  <-- app input events
        +--> mai-audio-bridge (PipeWire)  <-- app audio streams
        +--> mai-clipboard-bridge (Wayland + Android)
        +--> mai-notification-bridge (D-Bus + Wayland)
        |
        v
mai-android-platform (AndroidContainerManager)  <-- container host
        |
        v
Waydroid / LXC container  <-- Android system
        |
        v
Linux Kernel (uinput, PipeWire, Wayland, Hyprland)
```

### 4.1 New crate: `mai-android-runtime`

**Purpose:** Bridge between `mai-core` (app lifecycle state machine) and the actual Android runtime (ART) inside the container. Responsible for:

- Binding `AppCommand::Start` → launching the Android activity/process inside the container via `am start` (over `lxc-attach` or adb).
- Binding `AppCommand::Stop` → `am force-stop` or process kill.
- Tracking per-app PID, window ID, runtime info.
- Routing app audio input/output to `mai-audio-bridge` PipeWire streams.
- Routing app input events to `mai-input-bridge` uinput device.
- Emitting `RuntimeEvent` (AppStarted, AppStopped, AppCrashed).

### 4.2 Integration approach (least disruptive)

- Do **not** modify `mai-core` types (AppState, AppHandle, AppCommand are well-designed).
- Add `mai-android-runtime` as a new workspace member that depends on `mai-core`, `mai-window-bridge`, `mai-input-bridge`, `mai-audio-bridge`, `mai-android-platform`.
- `MaiRuntime` gains a method to set an `AndroidRuntime` driver that handles the actual process lifecycle.

## 5. Dependencies

No new external crates strictly required for the core integration. Existing workspace deps (tokio, anyhow, thiserror, serde, uuid, zbus for notifications) are sufficient.

Potential additions (justify per use):
- `zbus` — already a dependency of mai-notification-bridge (D-Bus for NotificationListenerService).
- `wayland-client` / `smithay-client-toolkit` — already workspace deps (for real foreign surface).
- `libnotify` or `dbus` — for desktop notifications (may use existing zbus).

## 6. WSL2 Limitations

- Waydroid/LXC containers require kernel modules and privileges not available in WSL2 → container tests skip.
- No Hyprland compositor → window bridge tests skip (honest failure).
- No PipeWire daemon → audio integration tests skip (already handled in M2.2).
- No `/dev/uinput` → input integration tests skip (already handled in M2.1).
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without hardware.

## 7. Files to Create / Modify

### Create:
- `android/mai-android-runtime/Cargo.toml`
- `android/mai-android-runtime/src/lib.rs`
- `android/mai-android-runtime/src/process.rs`
- `android/mai-android-runtime/src/audio_routing.rs`
- `android/mai-android-runtime/src/input_routing.rs`

### Modify:
- `android/mai-core/src/lib.rs` — add `set_runtime_driver` / `AndroidRuntimeDriver` trait (minimal, non-breaking)
- `android/Cargo.toml` — add `mai-android-runtime` to workspace members

### Reports:
- `android/MAI_M3_ARCHITECTURE_AUDIT.md` (this file)
- `android/MAI_M3_IMPLEMENTATION_PLAN.md`

---

*Audit generated: 2026-11-18*  
*MAI M3 Architecture Audit*
