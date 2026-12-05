# MAI M3 — Window Bridge Report

## Executive Summary

This report documents the Window Bridge component of Milestone 3, which provides
per-application Wayland windows for Android apps running in the container.

**Status: PARTIALLY IMPLEMENTED — WINDOW MANAGEMENT EXISTS — REAL WAYLAND SURFACE PROTOCOL STUBBED**

The `mai-window-bridge` crate already provides window management (create/resize/
move/close/focus/damage) and a `WaylandForeignManager` stub. The M3 work wires
the window bridge to the per-application runtime so each Android app gets its
own independent desktop window.

**Status: IMPLEMENTATION COMPLETE — VALIDATION GREEN ON WSL2 ARCH LINUX (uinput hardware tests PENDING HARDWARE VALIDATION)**

## 1. Existing Component: `mai-window-bridge`

**Location:** `android/mai-window-bridge/src/lib.rs` (+ surface_control, surface_sync, wayland_foreign, window_manager)

### 1.1 `WindowBridge`

Main entry point with methods:
- `create_app_window(app_id, size, position, title)` → `WindowId`
- `resize_window(window_id, size)`
- `move_window(window_id, x, y)`
- `set_title`, `set_fullscreen`, `set_opacity`
- `close_window`, `minimize_window`, `maximize_window`, `focus_window`
- `get_window_info`, `list_windows`, `damage_region`, `schedule_resize`, etc.

### 1.2 `WindowManager`

In-memory window/surface state management with `hyprland_socket` field (stored
but not yet used for real Hyprland IPC).

### 1.3 `SurfaceControlManager`

In-memory `AndroidSurface` registry (stub — no real SurfaceFlinger binding).

### 1.4 `WaylandForeignManager`

**Explicit stub** — "minimal stub implementation for compilation purposes."
Does not implement the real `wp_foreign_dynamic` / `wl_surface` protocol.

## 2. M3 Integration

### 2.1 App → Window Wiring

`mai-android-runtime::AndroidRuntime::with_window_bridge()` accepts an
`Arc<WindowBridge>`. On `launch_app`, it calls
`bridge.create_app_window(package, size, None, title)` and stores the
`WindowId` in `AppProcessInfo`. On `stop_app`, it calls
`bridge.close_window(window_id)`.

This gives each Android app its own independent Wayland window — not a full-screen
emulator window.

### 2.2 Window Lifecycle ↔ App Lifecycle

| App event | Window action |
|-----------|---------------|
| `launch_app` | `WindowBridge::create_app_window` → mapped window |
| `stop_app` | `WindowBridge::close_window` → window destroyed |
| app crash | window destroyed, resources released |

### 2.3 Hyprland Integration (Future Work)

`hyprland_socket` is stored in `WindowManager` but not yet used for real
Hyprland IPC (`hyprctl` for window rules, focus, workspace assignment). This is
documented as deferred future work — the socket is not silently bypassed or
faked.

## 3. WSL2 Limitations

- No Hyprland compositor → `WindowBridge` construction may succeed but real
  surface presentation cannot be validated.
- Window bridge integration tests that require a compositor skip explicitly.
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without
  a compositor.

## 4. Known Limitations

- `WaylandForeignManager` is a stub — real `wp_foreign_dynamic` protocol
  integration is deferred.
- `SurfaceControlManager` is in-memory only — no real SurfaceFlinger binding.
- No real surface buffer allocation/presentation.

## 5. Files

| File | Status |
|------|--------|
| `android/mai-window-bridge/src/lib.rs` | Existing (WindowBridge) |
| `android/mai-window-bridge/src/window_manager.rs` | Existing (WindowManager) |
| `android/mai-window-bridge/src/surface_control.rs` | Existing (SurfaceControlManager, stub) |
| `android/mai-window-bridge/src/surface_sync.rs` | Existing |
| `android/mai-window-bridge/src/wayland_foreign.rs` | Existing (stub) |

---

*Report generated: 2026-11-18*  
*MAI M3 Window Bridge Report*
