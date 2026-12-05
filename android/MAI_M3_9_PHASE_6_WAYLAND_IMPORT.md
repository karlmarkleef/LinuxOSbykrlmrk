# MAI M3.9 Phase 6 — Wayland DMA-BUF Import

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.8):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Test the real Android buffer (DMA-BUF fd received via SCM_RIGHTS) with the existing MAI graphics bridge. Verify DMA-BUF import into a Wayland compositor that actually advertises `zwp_linux_dmabuf_v1`.

## 2. Existing Host-Side Import Path (M3.6/M3.7)

| Component | File | Status |
|-----------|------|--------|
| DMA-BUF import | `wayland_surface.rs::new_dmabuf()` | IMPLEMENTED |
| `zwp_linux_buffer_params_v1::add()` | `wayland_surface.rs` | IMPLEMENTED |
| `create_immed()` | `wayland_surface.rs` | IMPLEMENTED |
| `wl_buffer.release` tracking | `wayland_surface.rs` | IMPLEMENTED |
| `wl_surface.attach()` + `commit()` | `wayland_surface.rs::attach_buffer()` | IMPLEMENTED |
| Surface lifecycle | `lib.rs::present_android_buffer()` | IMPLEMENTED |
| Compositor connection | `wayland_connection.rs::connect()` | IMPLEMENTED |
| Capability detection | `graphics_capabilities.rs::WaylandCaps` | IMPLEMENTED |

## 3. Compositor Requirements

**Critical:** The compositor MUST advertise `zwp_linux_dmabuf_v1` for DMA-BUF import to work. MAI never fabricates DMA-BUF support.

| Requirement | Status (current environment) |
|-------------|------------------------------|
| Wayland compositor running | WSLg Weston present (remote) |
| `wl_compositor` advertised | Yes (v4) |
| `zwp_linux_dmabuf_v1` advertised | **NO** (`has_linux_dmabuf=false`) |
| DMA-BUF formats advertised | 0 |
| DMA-BUF modifiers advertised | 0 |
| Hyprland available | **NO** |

## 4. Import Verification Checklist

| # | Check | Method | Expected Result |
|---|-------|--------|-----------------|
| 1 | linux-dmabuf available | `WaylandConnection::connect()` discovers global | Global found |
| 2 | Format support | `zwp_linux_dmabuf_v1` format events | ARGB8888/XRGB8888 advertised |
| 3 | Modifier support | `zwp_linux_dmabuf_v1` modifier events | Compatible modifier advertised |
| 4 | Plane metadata | `params.add(fd, plane_idx, offset, stride, hi, lo)` | Correct values passed |
| 5 | Import success | `create_immed()` returns valid `wl_buffer` | Non-NULL buffer |
| 6 | Synchronization | `wl_buffer.release` event tracking | Release flag set |
| 7 | Buffer release | Surface destroyed → fd closed | `AndroidSurface::Drop` closes fd |
| 8 | Surface commit | `wl_surface.attach()` + `commit()` | Commit sent to compositor |
| 9 | Format/modifier mismatch | Import with unsupported format | Explicit error, no fake fallback |

## 5. DMA-BUF Import Flow

```
Android DMA-BUF fd (received via SCM_RIGHTS)
        │
        ▼
GraphicsService::present_dmabuf(surface_id, descriptor, fd)
        │
        ▼
WaylandSurface::new_dmabuf(queue_handle, connection, dmabuf_global, wl_surface, android_surface)
        │
        ├── validate_surface_inputs() — fd valid, stride OK, format supported
        │
        ▼
zwp_linux_dmabuf_v1.create_params()
        │
        ▼
params.add(fd, 0, 0, stride, modifier_hi, modifier_lo)
        │
        ▼
params.create_immed(width, height, format, flags, queue_handle, user_data)
        │
        ├── Success → wl_buffer created, params destroyed, flush
        │
        ▼
wl_surface.attach(wl_buffer, 0, 0)
wl_surface.damage(0, 0, width, height)
wl_surface.commit()
connection.flush()
        │
        ▼
Compositor imports DMA-BUF, displays frame
wl_buffer.release → buffer can be reused
```

## 6. Stride and Modifier Handling

### 6.1 Stride Validation (M3.7 fix)

For linear buffers (modifier == 0):
```rust
let minimum = width * bytes_per_pixel();
if stride < minimum {
    return Err(...);  // stride too small
}
```

Tiled/compressed modifiers are exempt from the linear minimum.

### 6.2 Modifier Split

The 64-bit DRM modifier is split into two 32-bit fields for `params.add()`:
```rust
let modifier_hi = (modifier >> 32) as u32;
let modifier_lo = (modifier & 0xFFFF_FFFF) as u32;
```

## 7. Blockers

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No `zwp_linux_dmabuf_v1` | WSLg: `has_linux_dmabuf=false` | Cannot test DMA-BUF import |
| No Hyprland/local compositor | `which hyprland` not found | No import target |
| No real DMA-BUF fd | No Android agent execution | Cannot test with real buffer |
| No DRM GPU driver | `renderD128` is `faux_driver` | No hardware DMA-BUF export |

## 8. Files Changed / Created

- `android/MAI_M3_9_PHASE_6_WAYLAND_IMPORT.md` — this document

No source code changes in this phase.

## 9. Next Steps

When a compositor with `zwp_linux_dmabuf_v1` and a real DMA-BUF fd are available:

1. Verify compositor advertises compatible format (ARGB8888/XRGB8888)
2. Verify modifier compatibility (linear or device-specific)
3. Send DMA-BUF fd from agent to host listener
4. Call `present_android_buffer()` → `new_dmabuf()` → import
5. Verify `wl_buffer` created and committed
6. Verify `wl_buffer.release` tracking
7. Verify frame displayed by compositor
