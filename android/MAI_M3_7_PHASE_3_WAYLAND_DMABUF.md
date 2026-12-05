# MAI M3.7 Phase 3 — Hyprland / Linux DMA-BUF

**Status:** CODE COMPLETE — BLOCKED BY ENVIRONMENT  
**Date:** 2026-11-20  
**Classification:** BLOCKED BY ENVIRONMENT

## 1. Objective

Verify DMA-BUF presentation through a real Wayland compositor:
- Detect compositor capability (`zwp_linux_dmabuf_v1` advertisement)
- Verify supported formats and modifiers
- Import DMA-BUF into compositor
- Track buffer release
- Present surface

## 2. Current Environment State

| Component | Status | Evidence |
|-----------|--------|----------|
| Wayland display | Available | `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir` |
| Compositor | WSLg Weston | 21 globals discovered |
| `wl_compositor` | v4 advertised | `wl_surface` create/destroy OK |
| `zwp_linux_dmabuf_v1` | NOT advertised | `has_linux_dmabuf=false`, `dmabuf_format_count=0` |
| DRM render node | `/dev/dri/renderD128` | `faux_driver`, no real GPU |
| Hyprland | Not installed | Not available in WSL2 |

## 3. Implementation Status

The M3.6 Wayland DMA-BUF path is fully implemented:
- `WaylandConnection::connect()` performs registry roundtrip, binds `wl_compositor` v4 and `zwp_linux_dmabuf_v1` v3
- `WaylandCaps::from_globals()` reports `has_linux_dmabuf` only when the global is actually advertised
- `WaylandSurface::new_dmabuf()` imports via `zwp_linux_buffer_params_v1` + `create_immed`
- `WaylandSurface::submit_dmabuf()` retires old buffers until `wl_buffer.release`
- `GraphicsBridge::present_android_buffer()` creates surface on first frame, submits subsequent frames
- Capabilities are never fabricated: if `zwp_linux_dmabuf_v1` is not advertised, presentation fails explicitly

## 4. Why DMA-BUF Cannot Be Live-Tested

The compositor (WSLg Weston) does not advertise `zwp_linux_dmabuf_v1`. Per the MAI requirements:
- DMA-BUF must **never** be marked supported when the compositor lacks `zwp_linux_dmabuf_v1`
- No hardcoded compatibility assumptions

Therefore all DMA-BUF import/presentation code paths return explicit errors (`WaylandProtocolError: compositor does not advertise zwp_linux_dmabuf_v1`) rather than falling back to fake behavior.

## 5. Files

No new source files for Phase 3. All code lives in:
- `android/mai-graphics-bridge/src/wayland_connection.rs`
- `android/mai-graphics-bridge/src/wayland_surface.rs`
- `android/mai-graphics-bridge/src/lib.rs`
- `android/mai-graphics-bridge/src/graphics_capabilities.rs`

## 6. Tests

`wayland_connection::tests::wayland_connection_state_is_consistent` — verifies that when a compositor is reachable, capabilities are real; when not, the error is explicit.

## 7. Next Steps (when Hyprland/Linux available)

1. Install Hyprland on a real Linux machine
2. Run `wayland_probe.rs` example to verify `zwp_linux_dmabuf_v1` advertisement
3. Verify advertised formats/modifiers include ARGB8888/XRGB8888 with linear or compatible modifiers
4. Execute a real DMA-BUF import and commit
5. Verify `wl_buffer.release` tracking
6. Issue classification: **LIVE COMPOSITOR TESTED** (if successful)
