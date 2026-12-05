# MAI M3.4 — Phase 1: Technical Feasibility Report

**Date:** 2026-11-19  
M**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 1 — Technical Feasibility Analysis  
**Component:** MAI Graphics Bridge, Wayland, NVIDIA, Android

---

## 1. Feasibility Question

Can an Android application surface (rendered to an `AHardwareBuffer` backed by
DMA-BUF) be presented as a native Wayland surface managed by Hyprland through
the existing MAI Graphics Bridge, on Linux with NVIDIA hardware?

## 2. Component Feasibility Assessment

### 2.1 Linux DMA-BUF

- **Feasible:** Linux DMA-BUF subsystem (since kernel 3.x) provides universal
  buffer sharing; required for Android `AHardwareBuffer` ↔ Linux import.
- **Status in MAI code:** REAL (M3.2/M3.3) — `AndroidSurface` (fd + RAII),
  `DrmGbmBackend::import_dmabuf`, `validate_dmabuf_params`.
- **Unresolved requirement:** an actual valid DMA-BUF fd must exist; WSL2 has
  none (no Android container).

### 2.2 Wayland `zwp_linux_dmabuf_v1`

- **Feasible:** protocol `wp_linux_dmabuf` version 4 (`zwp_linux_dmabuf_v1`) with
  `zwp_linux_buffer_params_v1` (`create_immed`) is implemented in MAI code
  (M3.2/M3.3) using `wayland-protocols` 0.30.
- **Requirement:** compositor must advertise the global
  `zwp_linux_dmabuf` version >= 1; Hyprland does.
- **Unresolved requirement:** live compositor connection (none in WSL2).

### 2.3 Hyprland

- **Feasible:** Hyprland supports `zwp_linux_dmabuf_v1` and scanout via DRM/KMS.
- **Unresolved requirement:** Hyprland binary/install not present in WSL2; must be
  installed on native Linux.

### 2.4 NVIDIA proprietary driver (RTX 2060 Super, 8 GB VRAM)

- **Feasible with caveats:**
  - DMA-BUF import: NVIDIA proprietary driver supports importing buffers; linear
    modifier (`DRM_FORMAT_MOD_LINEAR`) commonly required; tiled/compressed modifiers
    may be rejected.
  - DRM/KMS: `nvidia-drm.ko` requires `modeset=1` for modesetting path.
  - GBM path: NVIDIA + GBM integration exists for linear scanout buffers.
- **Unresolved:** native Linux driver runtime state (not testable in WSL2; `nvidia-smi`
  works but under WSL2 virtualization).

### 2.5 Waydroid / Android graphics allocator

- **Not feasible in current environment** (no Waydroid/LXC installed).
- `AHardwareBuffer_getNativeHandle()` is Android-NDK-only; fd crosses container
  boundary via `lxc-attach`/socket.

### 2.6 EGL / GLES / Vulkan

- Real context creation not implemented in MAI (stub-level managers) — M3.4 Phase 3
  explicitly avoids building these.

### 2.7 Synchronization

- `SyncFd` (Linux sync_file via poll) — real, implemented (M3.2).
- `SyncObj` (DRM syncobj ioctls) — real, implemented (M3.2).
- Wayland implicit sync via sync_file is used by `create_immed`; explicit sync
  via `linux_explicit_synchronization` remains future work (documented).

### 2.8 Buffer ownership / lifetime

- `AndroidSurface.dma_buf_fd` owned (RAII close on Drop).
- Wayland buffer release via proxy destruction; sync_file fence ownership documented.

## 3. Feasibility Conclusion

**Overall feasibility: FEASIBLE in principle, BLOCKED in current environment.**

- Software path (DMA-BUF + Wayland + sync primitives): implemented and compiles.
- Runtime validity (real fd, real compositor, real NVIDIA) requires native Linux +
  Hyprland + Waydroid: not available in WSL2.
- No fundamental protocol incompatibility identified in the implemented path.

## 4. Risks

| Risk | Mitigation |
|------|-----------|
| NVIDIA rejects imported modifier | Use linear; explicit error handling |
| Compositor version lacks dmabuf | Capability detection + graceful error |
| Explicit sync needed | `linux_explicit_synchronization` future work |
| Buffer lifetime mismatch | RAII + fence ownership (documented) |

## 5. Phase 1 Conclusion

Feasibility analysis complete. Proceed to Phase 2 — Native Linux Environment Guide.
