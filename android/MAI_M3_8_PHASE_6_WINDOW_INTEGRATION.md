# MAI M3.8 Phase 6 — Window Integration

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** No Hyprland, no Android container (see Phase 0 audit).

## 1. Scope

Investigate how to associate Android application surfaces with independent Linux windows. Target experience: each Android application appears as an independent window managed by Hyprland.

## 2. Existing Infrastructure

| Component | File | Status |
|-----------|------|--------|
| Window bridge | `mai-window-bridge` | IMPLEMENTED (Hyprland IPC, surface management) |
| Hyprland IPC client | `mai-window-bridge/src/hyprland_ipc.rs` | IMPLEMENTED |
| Per-app Wayland windows | `mai-android-runtime::launch_app_inner()` | IMPLEMENTED (creates window via window bridge) |
| Graphics surface ID reservation | `mai-android-runtime` | IMPLEMENTED |
| `present_android_buffer()` | `mai-android-runtime` | IMPLEMENTED |

## 3. Window Integration Design

### 3.1 Application → Window Mapping

Each Android application gets:
- A unique `graphics_surface_id` (monotonic counter in `AndroidRuntime`)
- A `WindowId` from the window bridge (Hyprland window)
- A `wl_surface` on the graphics service thread

### 3.2 Window Lifecycle

| Event | Action |
|-------|--------|
| App launch | `launch_app_inner()` → reserve graphics surface ID, create window |
| Buffer produced | Agent sends DMA-BUF fd → `present_android_buffer()` → create/import `wl_buffer`, attach, commit |
| App stop | `stop_app_inner()` → destroy `wl_surface`, close window |
| Buffer release | `wl_buffer.release` → retire old buffer, close fd when safe |

### 3.3 Multiple Simultaneous Applications

Each app has an independent `wl_surface` and `WindowId`. The graphics service thread manages all surfaces keyed by `surface_id`.

## 4. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Hyprland | `which hyprland` returns nothing | Cannot test window management |
| No Android container | No waydroid, lxc, adb | Cannot launch real Android apps |
| No `zwp_linux_dmabuf_v1` | WSLg Weston lacks it | Cannot import DMA-BUF into compositor |

## 5. Files Changed / Created

- `android/MAI_M3_8_PHASE_6_WINDOW_INTEGRATION.md` — this document

No source code changes in this phase.

## 6. Next Steps

When Hyprland and an Android container are available:

1. Launch a real Android app inside the container
2. Verify the agent acquires its buffer
3. Verify the host imports the DMA-BUF and creates a `wl_surface`
4. Verify Hyprland displays the app as an independent window
5. Verify window lifecycle (resize, close, multiple apps)
