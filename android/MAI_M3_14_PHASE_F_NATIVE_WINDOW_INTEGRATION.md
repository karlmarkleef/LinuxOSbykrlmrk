# MAI M3.14 Phase F — Native Window Integration Design

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs how Android application surfaces are associated with independent Linux windows via Wayland/Hyprland. The goal is for each Android application to appear as an independent desktop window, not as part of a single Android desktop window.

## 2. Architecture Overview

### 2.1 Target Experience

Each Android application appears as an independent Linux window managed by Hyprland:

```
Android App 1 (com.example.app1)    Android App 2 (com.example.app2)
    ↓                                    ↓
AHardwareBuffer                  AHardwareBuffer
    ↓                                    ↓
MAI Agent (per app)                MAI Agent (per app)
    ↓                                    ↓
SCM_RIGHTS FD                     SCM_RIGHTS FD
    ↓                                    ↓
MAI Host Listener                MAI Host Listener
    ↓                                    ↓
GraphicsService                    GraphicsService
    ↓                                    ↓
wl_buffer 1                       wl_buffer 2
    ↓                                    ↓
wl_surface 1                     wl_surface 2
    ↓                                    ↓
Hyprland Window 1               Hyprland Window 2
    ↓                                    ↓
Independent Window              Independent Window
```

## 2. Wayland Architecture

### 2.1 Wayland Protocol Flow

```
Android App
    ↓
AHardwareBuffer (via AImageReader)
    ↓
MAI Agent → SCM_RIGHTS fd → Host Listener
    ↓
GraphicsService::present_dmabuf()
    ↓
WaylandSurface::new_dmabuf()
    ↓
zwp_linux_dmabuf_v1.create_params()
    ↓
params.add(fd, plane_idx=0, offset=0, stride, modifier_hi, modifier_lo)
    ↓
params.create_immed() → wl_buffer
    ↓
wl_surface.attach(wl_buffer, 0, 0)
    ↓
wl_surface.commit()
    ↓
Hyprland composites and displays
```

### 2.2 wl_surface per App

Each Android application gets its own `wl_surface`:
- Independent buffer management
- Independent damage tracking
- Independent commit timing
- Independent release tracking

## 3. Wayland Protocol Details

### 3.1 DMA-BUF Import

The `zwp_linux_dmabuf_v1` protocol is used:

```
zwp_linux_dmabuf_v1.create_params(queue_handle) → params
params.add(fd, plane_idx=0, offset=0, stride, modifier_hi, modifier_lo)
params.create_immed(width, height, format, flags, queue_handle, user_data) → wl_buffer
params.destroy()
```

### 3.2 Surface Lifecycle

```
wl_surface.create() → wl_surface
wl_surface.attach(wl_buffer, 0, 0)
wl_surface.commit()
wl_surface.destroy() (on app stop)
```

### 3.3 Buffer Release Tracking

`wl_buffer.release` event is critical:
1. Compositor sends `release` when done with buffer
2. MAI can then reuse or destroy the buffer
3. Prevents use-after-free of DMA-BUF fd

## 4. Window Management

### 4.1 Per-App Wayland Surface

Each Android application gets:
- Independent `wl_surface`
- Independent `wl_buffer` per frame
- Independent commit timing
- Independent buffer lifecycle

### 4.2 Surface Mapping

| Android App | Wayland Surface | Hyprland Window |
|-------------|-----------------|-----------------|
| com.example.app1 | wl_surface_1 | Window 1 |
| com.example.app2 | wl_surface_2 | Window 2 |
| com.example.app3 | wl_surface_3 | Window 3 |

## 5. Window Management Integration

### 5.1 Hyprland IPC

MAI can communicate with Hyprland via Hyprland IPC socket:

```
/run/user/$UID/hypr/$INSTANCE/socket
```

Capabilities:
- Query window rules
- Get active window
- Get workspace information
- Send commands (focus, close, etc.)

### 5.2 Window Management Decisions

MAI decides:
- Which Wayland surface corresponds to which Android app
- When to create/destroy surfaces
- Buffer attachment timing
- Damage region settings

## 6. Buffer Lifecycle

### 6.1 Buffer Lifecycle Diagram

```
Android App renders frame
    ↓
AImageReader queues buffer
    ↓
MAI Agent acquires AImage
    ↓
AImage_getHardwareBuffer → AHardwareBuffer
    ↓
AHardwareBuffer_getNativeHandle → native_handle_t
    ↓
dup(handle->data[0]) → DMA-BUF fd
    ↓
SCM_RIGHTS send to MAI host
    ↓
MAI Host Listener receives fd
    ↓
GraphicsService::present_dmabuf()
    ↓
WaylandSurface::new_dmabuf() → wl_buffer
    ↓
wl_surface.attach() + commit()
    ↓
Compositor displays frame
    ↓
wl_buffer.release (compositor done)
    ↓
MAI Agent releases AImage
    ↓
Buffer can be reused
```

### 6.2 Buffer Reuse

1. Compositor sends `wl_buffer.release`
2. MAI Agent's `AImage` is released
3. DMA-BUF fd can be reused for next frame
4. No pixel copy needed

## 7. Files Created

- `android/MAI_M3_14_PHASE_F_NATIVE_WINDOW_INTEGRATION.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.14-G — Graphics Architecture, to design the complete graphics pipeline from Android app to physical display.
