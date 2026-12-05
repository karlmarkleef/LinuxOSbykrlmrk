# MAI M3.4 — Phase 4: Android DMA-BUF Acquisition Report

**Date:** 2026-11-19  
M**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 4 — Android DMA-BUF Acquisition  
**Component:** MAI Graphics Bridge, Android runtime

---

## 1. Objective

Investigate the real source of Android graphics buffers (actual DMA-BUF file
descriptors) and verify MAI's ability to consume them.

## 2. Investigated Mechanism

- Android path: app renders via EGL/GLES/Vulkan → `AHardwareBuffer` (BufferQueue /
  SurfaceFlinger) → `AHardwareBuffer_getNativeHandle()` → DMA-BUF fd.
- MAI side: `AndroidSurface { dma_buf_fd, format, width, height, stride, modifier,
  timestamp }` → `to_buffer_handle()` → `GraphicsBridge::create_wayland_surface_for_app`.

## 3. Environment Findings (Phase 0 + Phase 1 inputs)

- Waydroid / LXC / ADB not installed in WSL2 → no Android runtime, no real DMA-BUF.
- `/dev/uinput`, `/dev/snd`, PipeWire daemon, compositor: unavailable.

## 4. Assessment

- **Acquisition interface in MAI:** REAL and implemented (`AndroidSurface` RAII fd
  ownership, `validate_dmabuf_params`).
- **Actual fd source:** BLOCKED in current environment; requires Waydroid/LXC with a
  debuggable Android build, or equivalent container boundary exposing DMA-BUF.
- **Format/modifier negotiation:** real validation exists (`validate_dmabuf_params`,
  `is_valid_drm_format`, GBM modifier handling); NVIDIA linear-modifier caveats
  documented.

## 5. Phase 4 Status

- **DMA-BUF acquisition infrastructure:** REAL (implemented M2.2/M3.2/M3.3).
- **Live acquisition validation:** NOT PERFORMED (blocked by missing Android container).

## 6. Next Phase

Proceed to **Phase 5 — End-to-End Integration** (`MAI_M3_4_PHASE5_INTEGRATION.md`).
