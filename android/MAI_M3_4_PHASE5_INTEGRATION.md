# MAI M3.4 — Phase 5: End-to-End Integration Report

**Date:** 2026-11-19  
M**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 5 — End-to-End Integration  
**Component:** MAI runtime + graphics bridge

---

## 1. Integrated Pipeline Target

```
Android Application
→ Android Graphics Runtime (EGL/GLES/Vulkan → AHardwareBuffer)
→ DMA-BUF (AHardwareBuffer_getNativeHandle → fd)
→ AndroidSurface (MAI, RAII fd)
→ GraphicsBridge::create_wayland_surface_for_app
→ WaylandSurface::new_dmabuf (zwp_linux_dmabuf_v1 / zwp_linux_buffer_params_v1)
→ submit_frame (damage → attach → commit)
→ Hyprland wl_surface → scanout
→ SyncFd/SyncObj fence wait (render → compositor)
```

## 2. Current Integration Wiring State (as of Phase 3 completion)

| Link | Status |
|------|--------|
| AndroidSurface → GraphicsBridge buffer handle | REAL (M3.2/M3.3) |
| GraphicsBridge → WaylandSurface (DMA-BUF) | REAL (M3.2/M3.3) |
| Frame submission ordering (damage → attach → commit) | FIXED (M3.3 Phase 3) |
| Surface teardown (stop / destroy-all) | FIXED (M3.3 Phase 3) |
| Wayland connection acquisition | REAL (M3.4 Phase 3, just implemented) |
| AndroidRuntime → graphics surface ID reservation | FIXED (M3.3 Phase 3) |
| AndroidRuntime → Wayland globals / connection → surface creation | PARTIAL (requires live connection + compositor; helper added) |
| AndroidRuntime → audio / input bridges | REAL (M2.1/M2.2 complete) |

## 3. End-to-End Gap Summary

The full integration chain is real at the component level but cannot be executed
in the current environment because:

1. No Wayland compositor is running (`wayland-0` socket exists, no listener).
2. No Android container exists (no real DMA-BUF source).
3. No native Linux NVIDIA hardware session exists (WSL2 virtualized GPU).

## 4. Phase 5 Status

- Integration code: partially wired (connection helper added in Phase 3; runtime
  surface reservation fixed in M3.3 Phase 3).
- Live end-to-end execution: BLOCKED (environment).

## 5. Next Phase

Proceed to **Phase 6 — Hardware Validation** (`MAI_M3_4_PHASE6_HARDWARE_VALIDATION.md`).
