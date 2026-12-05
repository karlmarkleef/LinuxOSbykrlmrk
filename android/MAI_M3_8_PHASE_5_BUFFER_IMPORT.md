# MAI M3.8 Phase 5 — Buffer Import Integration

**Status:** DESIGNED — HOST SIDE IMPLEMENTED (M3.7)  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** No Android container, no compositor with `zwp_linux_dmabuf_v1` (see Phase 0 audit).

## 1. Scope

Connect real Android buffers to the existing `GraphicsService`. Verify the complete pipeline:

Android Graphics Buffer
    ↓
DMA-BUF export (agent, `AHardwareBuffer_getNativeHandle` + `dup`)
    ↓
SCM_RIGHTS (agent → host listener)
    ↓
AndroidListener (SO_PEERCRED, validation, routing)
    ↓
GraphicsService (dedicated thread, `present_dmabuf`)
    ↓
Wayland DMA-BUF import (`zwp_linux_dmabuf_v1` / `zwp_linux_buffer_params_v1`)
    ↓
`wl_buffer` creation
    ↓
`wl_surface.attach()` + `wl_surface.commit()`
    ↓
Compositor presentation

## 2. Existing Host-Side Implementation (M3.7)

All host-side pipeline components are already implemented:

| Component | File | Status |
|-----------|------|--------|
| Socket listener | `android_listener.rs` | IMPLEMENTED, UNIT TESTED |
| `SO_PEERCRED` verification | `android_dmabuf.rs` | IMPLEMENTED, UNIT TESTED |
| FD validation (exactly one fd) | `android_dmabuf.rs` | IMPLEMENTED, UNIT TESTED |
| Graphics service thread | `service.rs` | IMPLEMENTED, UNIT TESTED |
| `present_dmabuf()` | `service.rs` | IMPLEMENTED |
| DMA-BUF import | `wayland_surface.rs::new_dmabuf()` | IMPLEMENTED |
| `wl_buffer` release tracking | `wayland_surface.rs` | IMPLEMENTED |
| `wl_surface.attach` + `commit` | `wayland_surface.rs::attach_buffer()` | IMPLEMENTED |
| Surface lifecycle | `lib.rs::present_android_buffer()` | IMPLEMENTED |
| Stride validation | `android_dmabuf.rs`, `wayland_surface.rs` | IMPLEMENTED |
| Acquisition metrics | `service.rs`, `android_listener.rs` | IMPLEMENTED |

## 3. Buffer Import Verification Checklist

| Check | Method | Status |
|-------|--------|--------|
| Actual FD validity | `fcntl(F_GETFD)` on received fd | IMPLEMENTED in `validate_surface_inputs` |
| Buffer metadata | 48-byte header parse + validate | IMPLEMENTED in `android_dmabuf.rs` |
| Format compatibility | `DrmFormat::from_fourcc()` + `is_valid_drm_format()` | IMPLEMENTED |
| Modifier compatibility | Modifier split into hi/lo 32-bit fields | IMPLEMENTED |
| Synchronization | `wl_buffer.release` tracking | IMPLEMENTED |
| Import errors | Explicit `WaylandProtocolError` on failure | IMPLEMENTED |
| Buffer release | `AndroidSurface::Drop` closes fd | IMPLEMENTED |
| Surface lifecycle | `present_android_buffer()` create-on-first-frame | IMPLEMENTED |

## 4. Stride Validation (M3.7 fix)

Added `DrmFormat::bytes_per_pixel()` and linear-buffer minimum stride check:

```rust
if modifier == 0 {
    let minimum = width * bytes_per_pixel();
    if stride < minimum {
        return Err(...);  // stride too small for linear buffer
    }
}
```

Tiled/compressed modifiers are exempt from the linear minimum.

## 5. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No DMA-BUF fd from Android agent | No container | Cannot test real import |
| No `zwp_linux_dmabuf_v1` | WSLg Weston: `has_linux_dmabuf=false` | Cannot test compositor import |
| No real Android buffer source | No container | Cannot test end-to-end |

## 6. Files Changed / Created

- `android/MAI_M3_8_PHASE_5_BUFFER_IMPORT.md` — this document

No source code changes in this phase.

## 7. Next Steps

When an Android container and a compositor with `zwp_linux_dmabuf_v1` are available:

1. Run the agent to send a real DMA-BUF fd to the host listener
2. Verify the host receives the fd, validates metadata, and routes to `GraphicsService`
3. Verify `zwp_linux_dmabuf_v1` import succeeds
4. Verify `wl_buffer.release` tracking works
5. Verify the frame is presented by the compositor
