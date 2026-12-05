# MAI M3.3 — Wayland Presentation Report

**Date:** 2026-11-18  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Component:** `mai-graphics-bridge`, `mai-window-bridge`  
**Status:** IMPLEMENTED (code), NOT VALIDATED (no Wayland compositor in WSL2)

## 1. Wayland Architecture

```
Android App                          MAI Graphics Bridge              Hyprland
┌─────────┐                          ┌──────────────────┐       ┌──────────┐
│ Surface │  DMA-BUF fd              │ WaylandSurface   │       │          │
│  (App)  │  ───────────────────────►│ (wl_surface)     │──────►│  wl_     │
│         │                          │   + wl_buffer    │       │   surface│
└─────────┘   zwp_linux_dmabuf_v1    └──────────────────┘       └──────────┘
                                                      │                    │
                                                      │  wl_surface.commit │
                                                      │  wl_surface.damage │
                                                      ▼                    ▼
                                              ┌──────────────┐       ┌──────────┐
                                              │ GraphicsBridge │       │ Display  │
                                              │ (lifecycle mgmt) │       │          │
                                              └──────────────┘       └──────────┘
```

## 2. Wayland Protocols Used

### 2.1 `zwp_linux_dmabuf_v1` (version 4)

**Interface:** `zwp_linux_dmabuf_v1` (factory for creating dmabuf-based wl_buffers)

**Flow:**
1. `zwp_linux_dmabuf_v1.create_params(queue_handle, user_data)` → `zwp_linux_buffer_params_v1`
2. `zwp_linux_buffer_params_v1.add(fd, plane_idx, offset, stride, modifier_hi, modifier_lo)`
3. `zwp_linux_buffer_params_v1.create_immed(queue_handle, user_data, width, height, format, flags)` → `wl_buffer`
4. `zwp_linux_buffer_params_v1.destroy()`

**Implemented in:** `wayland_surface.rs::WaylandSurface::new_dmabuf()`

### 2.2 `wl_surface`

**Interface:** Core Wayland protocol

**Operations:**
- `wl_surface.attach(buffer, x, y)` — attach buffer to surface
- `wl_surface.commit()` — commit surface state
- `wl_surface.damage(x, y, width, height)` — mark damage region

**Implemented in:** `wayland_surface.rs::attach_buffer()`, `set_damage()`

### 2.3 `wl_buffer`

**Interface:** Core Wayland protocol

**Operations:**
- `wl_buffer.destroy()` — destroy buffer (auto on Drop)

**Implemented in:** WaylandSurface Drop impl

## 3. WaylandSurface Structure

```rust
pub struct WaylandSurface {
    surface: WlSurface,
    wl_buffer: Option<WlBuffer>,
    android_surface: Option<AndroidSurface>,
    uses_dmabuf: bool,
}
```

**RAII semantics:**
- `WlSurface` and `WlBuffer` are wayland-client proxies (reference-counted handles)
- Dropped automatically when `WaylandSurface` is dropped
- `android_surface` DMA-BUF fd is closed in `AndroidSurface::Drop`

## 4. Surface Lifecycle Management (GraphicsBridge)

Added to `lib.rs`:

| Method | Description |
|--------|-------------|
| `set_wayland_globals()` | Set `zwp_linux_dmabuf_v1` global and `QueueHandle` |
| `create_wayland_surface_for_app()` | Create Wayland surface from AndroidSurface |
| `destroy_wayland_surface_for_app()` | Destroy Wayland surface (Drop) |
| `attach_buffer_to_surface()` | Attach buffer and commit |
| `set_surface_damage()` | Set damage region |
| `submit_frame()` | Full frame submission (attach + damage) |

Surfaces are stored in `HashMap<u64, WaylandSurface>` keyed by app surface ID.

## 5. Per-App Independent Surfaces

Each Android application gets:
- Independent `wl_surface` (isolated from other apps)
- Independent `wl_buffer` (DMA-BUF buffer per frame)
- Independent surface ID (tracked in `AppProcessInfo::graphics_surface_id`)
- Independent damage tracking
- Independent lifecycle (destroyed when app stops)

## 6. Frame Submission Flow

```
submit_frame(surface_id, frame) →
  1. Verify surface exists in wayland_surfaces map
  2. attach_buffer_to_surface(surface_id)
     → wl_surface.attach(wl_buffer, 0, 0)
     → wl_surface.commit()
  3. set_surface_damage(surface_id, damage.x, damage.y, ...)
     → wl_surface.damage(...)
```

## 7. Resize Handling

Window resize is handled by `mai-window-bridge::WindowBridge::resize_window()` which:
1. Updates window config size
2. Schedules resize via `SurfaceSyncManager`

Graphics surface resize requires creating a new DMA-BUF buffer with new dimensions and attaching it to the surface. Not yet implemented (requires new DMA-BUF fd from container).

## 8. Visibility and Focus

Visibility and focus are managed by `mai-window-bridge`:
- `set_visible()` → SurfaceSyncManager
- `focus_window()` → Hyprland IPC `focuswindow`
- `minimize_window()` / `maximize_window()` → Window state changes

Graphics surface pauses rendering when hidden (damage not submitted).

## 9. Surface Destruction

When an Android app stops:
1. `AndroidRuntime::stop_app_inner()` is called
2. Graphics surface ID is retrieved from `AppProcessInfo`
3. `GraphicsBridge::destroy_wayland_surface_for_app()` is called
4. `WaylandSurface` is dropped, which drops `wl_buffer` and `wl_surface`
5. DMA-BUF fd is closed via `AndroidSurface::Drop`

## 10. WSL2 Limitations

| Resource | Status | Reason |
|----------|--------|--------|
| Wayland display (`wayland-0`) | Exists | Socket present but no compositor |
| Hyprland | Not installed | Cannot test presentation |
| `zwp_linux_dmabuf_v1` | Code compiles | Cannot bind global without compositor |
| `wl_compositor` | Not available | Cannot create `wl_surface` |

**Code compiles and unit-tests cleanly without a Wayland compositor.** Runtime surface creation will fail gracefully with `ConfigError` when no compositor is available.

## 11. Files

| File | Purpose |
|------|---------|
| `android/mai-graphics-bridge/src/wayland_surface.rs` | Real Wayland DMA-BUF surface implementation |
| `android/mai-graphics-bridge/src/lib.rs` | Surface lifecycle management in GraphicsBridge |
| `android/mai-window-bridge/src/window_manager.rs` | Window management (existing, M2) |
| `android/mai-window-bridge/src/surface_sync.rs` | Surface sync (existing, M2) |
