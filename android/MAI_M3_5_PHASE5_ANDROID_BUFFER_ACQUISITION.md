# MAI M3.5 — Phase 5: Android DMA-BUF Acquisition

**Date:** 2026-11-19  
**Milestone:** M3.5 — Native Linux Hardware Presentation Validation  
**Phase:** 5 — Android DMA-BUF Acquisition  
**Component:** MAI Android runtime, Waydroid, Android graphics allocator  

---

## 1. Objective

Investigate the real source of Android graphics buffers and the DMA-BUF fd
acquisition path into the MAI Graphics Bridge.

## 2. Investigated Path

```
Android app (EGL/GLES/Vulkan → AHardwareBuffer → AHardwareBuffer_getNativeHandle → DMA-BUF fd)
        ↓
Waydroid container boundary (lxc / socket / shared memory)
        ↓
MAI AndroidSurface { dma_buf_fd, format, width, height, stride, modifier, timestamp }
        ↓
GraphicsBridge::create_wayland_surface_for_app → WaylandSurface::new_dmabuf → zwp_linux_dmabuf_v1
```

## 3. Current State

- `AndroidSurface` (real wrapper; RAII fd close via Drop; metadata mapping) ✅ REAL
  at wrapper level; fd source (Android native handle → host fd) **NOT YET WIRED**;
  Waydroid not installed (Phase 1).

- MAI-side acquisition interface: REAL (`AndroidSurface`, `to_buffer_handle`,
  `to_buffer_config`, `validate_dmabuf_params`, `is_valid_drm_format`).

- Container boundary (`lxc-attach` / fd passing / shared mem): NOT AVAILABLE in
  current environment (Waydroid/LXC absent).

## 4. Open Questions

1. Does the target Waydroid configuration expose DMA-BUF fds to the host side?
2. Is the buffer single-planar (RGB) or multi-planar (NV12/YUV420)?
3. What modifier does the Android allocator use (linear vs. vendor)?

## 5. Fallback Options (documented, not yet selected)

- Direct DMA-BUF sharing (preferred).
- GPU-mediated copy (Vulkan/EGL interop).
- CPU-mediated copy (fallback, performance impact documented).

## 6. Phase 5 Conclusion

- Acquisition interface implemented at MAI level; **live acquisition not yet
  performed** (requires Waydroid/native hardware).
- No invention of APIs; no fake fds.

## 7. Next Phase

Proceed to **Phase 6 — Real End-to-End Presentation**
(`MAI_M3_5_PHASE6_HARDWARE_VALIDATION.md`).
