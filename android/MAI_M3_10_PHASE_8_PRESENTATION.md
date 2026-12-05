# MAI M3.10 Phase 8 — Real DMA-BUF Presentation

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the real DMA-BUF presentation test connecting the Android buffer to the MAI graphics pipeline through Hyprland.

No DMA-BUF presentation was performed during this phase — no Hyprland, no Waydroid, no DMA-BUF fd source is available yet.

## 2. Expected Presentation Pipeline

```
Android Application
    ↓
ANativeWindow / Surface (ImageReader producer)
    ↓
AImageReader (queues buffers)
    ↓
MAI Android Agent (ImageReaderBufferSource)
    ↓
AImage_acquireNextImage → AImage_getHardwareBuffer
    ↓
AHardwareBuffer_getNativeHandle → native_handle_t
    ↓
dup(handle->data[0]) → DMA-BUF fd
    ↓
48-byte MAI header (magic 0x4D414942, version 1)
    ↓
SCM_RIGHTS send over Unix socket
    ↓
MAI AndroidListener (Rust host)
    ↓
SO_PEERCRED verification
    ↓
GraphicsServiceConsumer → GraphicsService::present_dmabuf()
    ↓
WaylandSurface::new_dmabuf() → zwp_linux_buffer_params_v1 import
    ↓
wl_buffer created
    ↓
wl_surface.attach() + wl_surface.commit()
    ↓
Hyprland (Wayland compositor)
    ↓
Physical Display
```

## 3. Existing Host-Side Components (M3.6/M3.7)

| Component | File | Status |
|-----------|------|--------|
| Socket listener | `android_listener.rs` | IMPLEMENTED, UNIT TESTED |
| SO_PEERCRED verification | `android_dmabuf.rs` | IMPLEMENTED, UNIT TESTED |
| FD validation (exactly one fd) | `android_dmabuf.rs` | IMPLEMENTED, UNIT TESTED |
| Graphics service thread | `service.rs` | IMPLEMENTED, UNIT TESTED |
| `present_dmabuf()` | `service.rs` | IMPLEMENTED |
| DMA-BUF import | `wayland_surface.rs::new_dmabuf()` | IMPLEMENTED |
| `wl_buffer` release tracking | `wayland_surface.rs` | IMPLEMENTED |
| `wl_surface.attach` + `commit` | `wayland_surface.rs::attach_buffer()` | IMPLEMENTED |
| Surface lifecycle | `lib.rs::present_android_buffer()` | IMPLEMENTED |
| Stride validation | `android_dmabuf.rs`, `wayland_surface.rs` | IMPLEMENTED |
| Acquisition metrics | `service.rs`, `android_listener.rs` | IMPLEMENTED |

## 4. DMA-BUF Import Verification Checklist

| # | Check | Method | Expected Result |
|---|-------|--------|-----------------|
| 1 | Buffer acquisition | Agent acquires buffer via ImageReader | Valid AImage* |
| 2 | FD export | `AHardwareBuffer_getNativeHandle()` + `dup()` | Valid DMA-BUF fd |
| 3 | FD transfer | `SCM_RIGHTS` via Unix socket | Host receives fd |
| 4 | FD validity | `fcntl(F_GETFD)` on received fd | Succeeds |
| 5 | FD identity | `fstat()` dev/ino match source | Same DMA-BUF object |
| 6 | GraphicsService receives | `present_dmabuf()` called | Success |
| 7 | Wayland import | `zwp_linux_buffer_params_v1::add()` + `create_immed()` | `wl_buffer` created |
| 8 | Format compatibility | `DrmFormat::from_fourcc()` succeeds | Format recognized |
| 9 | Modifier compatibility | Modifier split into hi/lo fields | Correct values passed |
| 10 | Stride validation | Linear stride >= width * bytes_per_pixel | Passes |
| 11 | wl_buffer created | Non-NULL wl_buffer | Success |
| 12 | wl_surface attach | `wl_surface.attach(wl_buffer, 0, 0)` | Attach sent |
| 13 | wl_surface commit | `wl_surface.commit()` | Commit sent |
| 14 | Buffer release tracking | `wl_buffer.release` event | Release flag set |
| 15 | Surface commit visible | Compositor displays frame | Frame visible on display |
| 16 | Buffer lifecycle | `AndroidSurface::Drop` closes fd | fd closed |

## 5. Stride and Modifier Handling

### 5.1 Stride Validation (M3.7 fix)

For linear buffers (modifier == 0):
```rust
let minimum = width * bytes_per_pixel();
if stride < minimum {
    return Err(...);
}
```

Tiled/compressed modifiers are exempt from the linear minimum.

### 5.2 Modifier Split

```rust
let modifier_hi = (modifier >> 32) as u32;
let modifier_lo = (modifier & 0xFFFF_FFFF) as u32;
params.add(fd, 0, 0, stride, modifier_hi, modifier_lo);
```

## 6. Expected Wayland Protocol Flow

```
1. zwp_linux_dmabuf_v1.create_params(queue_handle) → params
2. params.add(fd, plane_idx=0, offset=0, stride, hi, lo)
3. params.create_immed(width, height, format, flags, queue_handle, user_data) → wl_buffer
4. params.destroy()
5. connection.flush()
6. wl_surface.attach(wl_buffer, 0, 0)
7. wl_surface.damage(0, 0, width, height)
8. wl_surface.commit()
9. connection.flush()
10. Compositor imports DMA-BUF, displays frame
11. wl_buffer.release → buffer can be reused
```

## 7. Hyprland DMA-BUF Requirements

Hyprland must:
- Advertise `zwp_linux_dmabuf_v1`
- Advertise compatible formats (ARGB8888/XRGB8888)
- Advertise compatible modifiers (linear or NVIDIA-specific)
- Successfully import DMA-BUF buffers
- Send `wl_buffer.release` when done with buffer

## 8. Evidence Required

| Stage | Evidence Type | What to Capture |
|-------|--------------|-----------------|
| Android app running | Process listing | `ps` or `dumpsys activity` |
| ImageReader producing | Agent logs | "ImageReader created", frames acquired |
| Native buffer acquired | Agent logs | `getNativeHandle` success |
| DMA-BUF fd exported | Agent logs | `dup()`d fd number |
| FD transferred | Host logs | `connections_accepted=1`, `frames_received=1` |
| SO_PEERCRED passed | Host logs | UID matches `expected_uid` |
| GraphicsService receives | Service metrics | `frames_received=1` |
| Wayland import | Wayland logs | `wl_buffer` created, flush success |
| wl_surface commit | Wayland logs | attach + commit sent |
| Frame displayed | Visual confirmation | Android app window visible |
| Buffer release | Release tracking | `wl_buffer.release` received |

## 9. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Hyprland | `which hyprland` → not found | Cannot test compositor import |
| No Waydroid | No Android container | Cannot run Android agent |
| No `zwp_linux_dmabuf_v1` | WSLg: `has_linux_dmabuf=false` | Cannot import DMA-BUF |
| No real DMA-BUF fd | No Android buffer source | Cannot test end-to-end |

## 10. Files Created

- `android/MAI_M3_10_PHASE_8_PRESENTATION.md` — this document

No source code changes in this phase.

## 11. Next Steps

When Waydroid, Hyprland, and DMA-BUF compositor are available:

1. Deploy and run the Android test application
2. Deploy and run the MAI agent
3. Start the host `AndroidDmabufListener`
4. Verify each evidence item above
5. Capture logs for every stage
6. Test with a second application
