# MAI M3.7 Phase 5 — First Real Android Frame

**Status:** BLOCKED BY ENVIRONMENT  
**Date:** 2026-11-20  
**Classification:** BLOCKED BY ENVIRONMENT

## 1. Objective

Demonstrate the complete frame pipeline:
1. Android Application creates a real graphics buffer
2. Android Acquisition Agent acquires the `AHardwareBuffer`
3. Agent extracts exactly one DMA-BUF fd via `AHardwareBuffer_getNativeHandle()`
4. Agent sends 48-byte MAI header + one fd via `SCM_RIGHTS` over Unix socket
5. MAI Socket Listener receives, verifies `SO_PEERCRED`, validates header/fd
6. Listener routes frame to `GraphicsService`
7. `GraphicsService` imports DMA-BUF into Wayland compositor via `zwp_linux_dmabuf_v1`
8. `wl_buffer` created, attached to `wl_surface`, committed
9. Compositor displays the frame

All steps must be proven with real logs — no static images or test patterns.

## 2. Pipeline Implementation Status

| Stage | Implementation | Status |
|-------|---------------|--------|
| Android app buffer | `AHardwareBuffer_allocate` / `AImage_getHardwareBuffer` | Agent source not written |
| Agent acquisition | `AHardwareBuffer_getNativeHandle()` + fd extraction | Not written |
| fd transfer | `SCM_RIGHTS` send on Unix socket | Not written |
| MAI listener | `android_listener.rs` — bind, accept, `SO_PEERCRED`, recv | IMPLEMENTED, UNIT TESTED |
| fd routing | `GraphicsServiceConsumer` → `GraphicsService::present_dmabuf()` | IMPLEMENTED |
| DMA-BUF import | `WaylandSurface::new_dmabuf()` via `zwp_linux_dmabuf_v1` | IMPLEMENTED, not live-tested |
| wl_buffer attach/commit | `WaylandSurface::attach_buffer()` / `submit_dmabuf()` | IMPLEMENTED, not live-tested |
| Compositor display | Hyprland / real Wayland compositor | NOT AVAILABLE |

## 3. Blockers

| Blocker | Evidence |
|---------|----------|
| No Android container | No `adb`, `waydroid`, `lxc` |
| No real Android app | No SurfaceFlinger app producing buffers |
| No `zwp_linux_dmabuf_v1` | WSLg Weston: `has_linux_dmabuf=false`, 0 formats |
| No Hyprland | Not installed in WSL2 |

Per the MAI requirements, the first-frame criterion cannot be claimed without:
- A real Android app buffer (not synthetic)
- Real fd receipt
- Successful compositor import
- `wl_surface.attach()` + `commit()`
- Visible frame on physical display

## 4. Files

No new source files for Phase 5. All pipeline code exists in:
- `android/mai-graphics-bridge/src/android_listener.rs` (listener)
- `android/mai-graphics-bridge/src/service.rs` (graphics service)
- `android/mai-graphics-bridge/src/wayland_surface.rs` (import/commit)
- `android/mai-graphics-bridge/src/wayland_connection.rs` (compositor connection)
- `android/mai-android-runtime/src/lib.rs` (runtime present API)

## 5. Next Steps (when environment available)

1. Deploy Android agent to container
2. Launch real Android app producing buffers
3. Verify agent receives buffer and extracts DMA-BUF fd
4. Verify host listener receives fd and routes to GraphicsService
5. Verify compositor imports DMA-BUF and commits surface
6. Verify visible frame on display
7. Issue classification: **LIVE COMPOSITOR TESTED** / **HARDWARE VALIDATED**
