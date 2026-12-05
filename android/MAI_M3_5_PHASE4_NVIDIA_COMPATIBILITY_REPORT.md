# MAI M3.5 — Phase 4: NVIDIA Graphics Compatibility Report

**Date:** 2026-11-19  
**Milestone:** M3.5 — Native Linux Hardware Presentation Validation  
**Phase:** 4 — NVIDIA Graphics Compatibility  
**Component:** NVIDIA RTX 2060 Super, DRM/GBM, Wayland, DMA-BUF  

---

## 1. Objective

Verify NVIDIA graphics-stack compatibility relevant to Android DMA-BUF → Wayland
presentation on the RTX 2060 Super (8 GB VRAM).

## 2. Fresh Hardware / Driver Evidence (2026-11-19, WSL2 virtualized)

```
nvidia-smi
NVIDIA-SMI 620.70.03
KMD Version: 621.14
CUDA UMD Version: 13.5

GPU 0: NVIDIA GeForce RTX 2060 ...
    Persistence-M: On, Bus-Id: 00000000:08:00.0, Disp.A: On, Volatile Uncorr. ECC
    Memory-Usage: 2485MiB / 8192MiB
    GPU-Util: 17%, Pwr: 62W / 198W

/dev/dri: card0, renderD128
lspci 3D controller: Microsoft Corporation Basic Render Driver (dxgkrnl)
```

## 3. Compatibility Assessment

### 3.1 NVIDIA proprietary driver + DRM/KMS

- NVIDIA requires `nvidia-drm.modeset=1` kernel module parameter for modesetting /
  DRM render node path. ⚠ Must be configured on native Linux before scanout path.

### 3.2 NVIDIA + DMA-BUF import

- NVIDIA proprietary driver supports importing DMA-BUFs via the NVIDIA DRM driver
  (gbm/DMA-BUF path). ⚠ Hardware validation required; no live import performed.
- Likely requirement: linear modifier (`DRM_FORMAT_MOD_LINEAR`) for import on first
  implementation; tiled/compressed modifiers may be rejected.

### 3.3 Wayland presentation

- NVIDIA supports `zwp_linux_dmabuf_v1` (linux-dmabuf) for Wayland compositors that
  use DMA-BUF scanout. Hyprland supports linux-dmabuf. ⚠ Runtime verification pending.

### 3.4 RTX 2060 Super (Turing, 8 GB VRAM)

- 8 GB VRAM sufficient for Android app textures + scanout. ⚠ Not yet validated.

### 3.5 EGL / Vulkan

- EGL/GLES context creation in MAI remains stub-level (M3.4 scope). ⚠

## 4. Phase 4 Conclusion

- NVIDIA stack present and visible; virtualized in WSL2.
- No incompatibility ruled out at code level; no live presentation validated.

## 5. Next Phase

Proceed to **Phase 5 — Android DMA-BUF Acquisition**
(`MAI_M3_5_PHASE5_ANDROID_BUFFER_ACQUISITION.md`).
