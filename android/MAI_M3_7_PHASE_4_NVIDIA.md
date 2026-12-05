# MAI M3.7 Phase 4 — NVIDIA Integration

**Status:** CODE PREPARED — BLOCKED BY ENVIRONMENT  
**Date:** 2026-11-20  
**Classification:** BLOCKED BY ENVIRONMENT

## 1. Objective

Verify DMA-BUF interoperability with NVIDIA:
- NVIDIA DRM driver (`nvidia-drm`)
- DRM render node access
- DMA-BUF export/import with NVIDIA
- Supported formats and modifiers
- Synchronization and fence handling

## 2. Current Environment State

| Component | Status | Evidence |
|-----------|--------|----------|
| `nvidia-smi` | NVIDIA 621.14 | WSL user-space only |
| `/dev/nvidia*` | NOT present | No NVIDIA device nodes |
| `nvidia-drm` module | NOT loaded | No `/dev/dri/card*` with nvidia driver |
| `/dev/dri/renderD128` | `faux_driver` | WSL paravirtualized render node, not NVIDIA |
| DRM driver name | Not NVIDIA | `query_driver_info` returns unknown/faux |

## 3. Key Design Principle

**`nvidia-smi` working is NOT evidence of DMA-BUF support.** `nvidia-smi` reports user-space driver status; DMA-BUF requires the `nvidia-drm` kernel DRM driver and DRM PRIME fd export. MAI does not hardcode NVIDIA as compatible.

MAI's `GraphicsCapabilitiesDetector::detect_drm_caps()` queries the real DRM device via ioctl:
- `DRM_IOCTL_GET_CAP` for `DRM_CAP_PRIME` (DMA-BUF export/import)
- `DRM_IOCTL_VERSION` for driver name/version
- `driver_is_nvidia()` checks if `driver_name` contains "nvidia"

None of these assume NVIDIA compatibility; they report what the kernel actually exposes.

## 4. Implementation Status

All NVIDIA detection code exists in M3.6:
- `graphics_capabilities.rs::DrmCaps::driver_is_nvidia()`
- `graphics_capabilities.rs::GraphicsCapabilitiesDetector::detect_drm_caps()`
- `graphics_capabilities.rs::DmaBufCaps` (import/export/max_fds)

No new source files for Phase 4. The detection reports real capabilities; it never fabricates NVIDIA support.

## 5. Why NVIDIA DMA-BUF Cannot Be Validated

- No `/dev/nvidia*` device nodes
- No `nvidia-drm` kernel module
- `/dev/dri/renderD128` is `faux_driver` (WSL paravirtualization)
- NVIDIA 621.14 is WSL user-space only, no kernel DRM driver

Per the MAI requirements, NVIDIA DMA-BUF cannot be marked compatible without real hardware evidence.

## 6. Next Steps (when NVIDIA GPU available)

1. Install NVIDIA GPU with `nvidia-drm` kernel driver
2. Verify `/dev/nvidia*` and `/dev/dri/card*` exist
3. Run `GraphicsCapabilitiesDetector::detect()` and confirm `driver_is_nvidia() == true`
4. Verify `DmaBufCaps.import == true` and `DmaBufCaps.export == true`
5. Test DMA-BUF export/import with NVIDIA formats/modifiers
6. Verify fence/synchronization handling
7. Issue classification: **HARDWARE VALIDATED** (if all checks pass)
