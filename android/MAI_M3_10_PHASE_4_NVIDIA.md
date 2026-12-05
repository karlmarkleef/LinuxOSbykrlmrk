# MAI M3.10 Phase 4 — NVIDIA Hardware Integration

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.9):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the NVIDIA hardware integration for MAI's DMA-BUF pipeline. The target GPU is NVIDIA GeForce RTX 2060 SUPER (4 GB VRAM, driver 32.0.16.2114 on Windows). No NVIDIA driver installation or configuration was performed during this phase — all analysis is based on requirements research.

**Note:** The VRAM was previously reported as 8 GB; the actual value from Windows Device Manager is 4 GB (4,293,918,720 bytes). This affects maximum DMA-BUF buffer sizes.

## 2. NVIDIA Driver Stack

For DMA-BUF support on NVIDIA, the following components are required:

| Component | Package | Purpose |
|-----------|---------|---------|
| NVIDIA proprietary driver | `nvidia-dkms` | Kernel module (nvidia.ko) |
| NVIDIA DRM | `nvidia-dkms` | `nvidia-drm.ko` (DRM/KMS driver) |
| NVIDIA utilities | `nvidia-utils` | Userspace libraries (libGL, libEGL, etc.) |
| NVIDIA settings | `nvidia-settings` | Configuration tool |
| OpenGL | `libglvnd` | OpenGL dispatch library |

## 3. NVIDIA DRM Requirements

### 3.1 Kernel Module Loading Order

```
nvidia.ko          → Core NVIDIA driver
nvidia-modeset.ko  → Modesetting support
nvidia-drm.ko      → DRM/KMS driver (depends on nvidia-modeset)
nvidia-uvm.ko      → Unified Virtual Memory (optional)
```

### 3.2 Required Kernel Parameter

`nvidia-drm.modeset=1` must be set to enable DRM/KMS mode setting. Without this, `/dev/dri/card*` will not be created by the NVIDIA driver.

This can be set via:
- Kernel boot parameter: `nvidia-drm.modeset=1`
- Modprobe config: `options nvidia-drm modeset=1`

### 3.3 Device Nodes (Expected After Driver Installation)

| Device | Path | Purpose |
|--------|------|---------|
| NVIDIA control | /dev/nvidia0 | GPU control |
| NVIDIA UVM | /dev/nvidiauvm | Unified memory |
| NVIDIA UVC | /dev/nvidiauvm | (if applicable) |
| DRM card | /dev/dri/card0 | KMS device |
| DRM render node | /dev/dri/renderD128 | Render node |

## 4. DMA-BUF Export/Import on NVIDIA

### 4.1 DMA-BUF Export

NVIDIA's `nvidia-drm` driver supports DMA-BUF export via DRM PRIME:

| Operation | Method | Notes |
|-----------|--------|-------|
| DMA-BUF fd export | `DRM_PRIME_HANDLE_TO_FD` | Export GEM object as fd |
| DMA-BUF import | `DRM_PRIME_FD_TO_HANDLE` | Import fd as GEM object |

### 4.2 Supported Formats (Expected)

NVIDIA typically supports these DRM formats for DMA-BUF:

| Format | Fourcc | Notes |
|--------|--------|-------|
| ARGB8888 | 0x34325241 | Standard |
| XRGB8888 | 0x58525241 | Standard |
| RGBA8888 | 0x52414742 | Standard |
| RGBX8888 | 0x58424752 | Standard |
| NV12 | 0x3231564E | YUV 4:2:0 |
| P010 | 0x30315050 | 10-bit YUV |

### 4.3 Supported Modifiers (Expected)

NVIDIA supports device-specific modifiers:

| Modifier | Value | Notes |
|----------|-------|-------|
| Linear | 0x0000000000000000 | Generic |
| NVIDIA tiled | 0x0100000000000002 | Device-specific |
| NVIDIA compressed | Various | Device-specific |

## 5. EGL/GBM Integration

### 5.1 EGL

NVIDIA provides:
- `libEGL_nvidia.so` — EGL implementation
- EGL_EXT_device_drm — DRM device enumeration
- EGL_EXT_platform_device — Device platform
- EGL_KHR_image_base — Image creation
- EGL_EXT_image_dma_buf_import — DMA-BUF import

### 5.2 GBM

GBM (Generic Buffer Management) on NVIDIA:
- `libgbm_nvidia.so` — GBM backend
- `gbm_bo_create_with_modifiers2` — Modifier-aware buffer creation
- `gbm_bo_get_fd` — Export DMA-BUF fd
- `gbm_bo_import_fd` — Import DMA-BUF fd

## 5. Verification Checklist (To Be Performed After Installation)

| # | Check | Command | Expected Result |
|---|-------|---------|-----------------|
| 1 | nvidia-drm loaded | `lsmod | grep nvidia` | nvidia_drm present |
| 2 | DRM card device | `ls -la /dev/dri/` | card0 + renderD128 |
| 3 | DRM driver name | `cat /sys/class/drm/card0/device/uevent` | DRIVER=nvidia |
| 4 | DMA-BUF export | `modetest` or custom test | FD exported successfully |
| 5 | DMA-BUF import | MAI test program | Import succeeds |
| 6 | NVIDIA EGL | `eglinfo` | EGL extensions present |
| 7 | NVIDIA GBM | Custom GBM test | Buffer creation succeeds |

## 6. NVIDIA-Specific Considerations

### 6.1 Explicit Synchronization

NVIDIA requires explicit synchronization for DMA-BUF:
- Fence file descriptors (`sync_file`)
- `EGL_ANDROID_native_fence_sync`
- `DRM_SYNCOBJ` for timeline synchronization

### 6.2 Protected Memory

NVIDIA GPUs may use protected memory contexts. DMA-BUF export from protected contexts may fail or produce restricted fds.

### 6.3 VRAM Limitations

4 GB VRAM limits:
- Maximum DMA-BUF buffer size: ~4 GB total
- 4K resolution (3840×2160×4 bytes ≈ 33 MB per frame) — feasible
- Multiple concurrent buffers — limited but feasible

## 6. Files Created

- `android/MAI_M3_10_PHASE_4_NVIDIA.md` — this document

No source code changes in this phase.

## 7. Next Steps

1. Present Phases 0-4 to the user for approval.
2. Upon approval, proceed with Linux installation on PHYSICALDRIVE1.
3. Install NVIDIA proprietary drivers with `nvidia-drm.modeset=1`.
4. Verify nvidia-drm kernel module loads and creates DRM devices.
5. Verify DMA-BUF export/import capability.
6. Proceed to Phase 5 (Waydroid Deployment).
