# MAI M3.14 Phase G — Graphics Architecture

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the complete graphics pipeline from Android application buffer creation through to physical display presentation via Hyprland. It analyzes DMA-BUF import, format compatibility, modifier handling, synchronization, and zero-copy requirements.

## 2. Graphics Pipeline Overview

### 2.1 Complete Pipeline

```
Android Application
    ↓
ANativeWindow / Surface (ImageReader producer)
    ↓
AImageReader queues buffer
    ↓
MAI Android Agent (ImageReaderBufferSource)
    ↓
AImage_acquireNextImage → AImage_getHardwareBuffer
    ↓
AHardwareBuffer_getNativeHandle → native_handle_t
    ↓
dup(handle->data[0]) → DMA-BUF fd
    ↓
48-byte MAI header + SCM_RIGHTS
    ↓
MAI Android Listener (host)
    ↓
SO_PEERCRED verification
    ↓
GraphicsService::present_dmabuf()
    ↓
WaylandSurface::new_dmabuf()
    ↓
zwp_linux_dmabuf_v1.create_params()
    ↓
params.add(fd, plane_idx=0, offset=0, stride, modifier_hi, modifier_lo)
    ↓
params.create_immed() → wl_buffer
    ↓
wl_surface.attach() + wl_surface.commit()
    ↓
Hyprland Compositor
    ↓
Physical Display
```

## 2. DMA-BUF Import Path

### 2.1 DMA-BUF Export (Android Side)

| Step | Function | Description |
|------|----------|-------------|
| 1 | `AHardwareBuffer_allocate()` | Allocate DMA-BUF-capable buffer |
| 2 | `AHardwareBuffer_getNativeHandle()` | Obtain `native_handle_t*` |
| 3 | `native_handle->data[0]` | DMA-BUF fd (plane 0) |
| 4 | `dup(fd)` | Independent reference for recipient |
| 5 | `SCM_RIGHTS` send | Transfer fd to host |

### 2.2 DMA-BUF Import (Host Side)

| Step | Function | Description |
|------|----------|-------------|
| 1 | `zwp_linux_dmabuf_v1.create_params()` | Create params object |
| 2 | `params.add(fd, 0, 0, stride, hi, lo)` | Add DMA-BUF plane |
| 3 | `params.create_immed()` | Create `wl_buffer` |
| 4 | `params.destroy()` | Free params object |
| 5 | `wl_surface.attach(buffer, 0, 0)` | Attach buffer |
| 6 | `wl_surface.commit()` | Commit surface |

## 3. Format Compatibility

### 3.1 MAI DRM Format Mapping

| MAI Format | DRM Fourcc | Android Format | Notes |
|------------|------------|----------------|-------|
| ARGB8888 | 0x41425241 | AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM | Primary |
| XRGB8888 | 0x58525241 | AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM | Alternative |
| RGB565 | 0x36314252 | AHARDWAREBUFFER_FORMAT_R5G6B5 | 16-bit |
| RGB888 | 0x20424752 | AHARDWAREBUFFER_FORMAT_R8G8B8_UNORM | 24-bit |

## 4. Modifier Handling

### 4.1 Modifier Split

The 64-bit DRM modifier is split into two 32-bit fields for `zwp_linux_dmabuf_v1::add()`:

```c
modifier_hi = (modifier >> 32) & 0xFFFFFFFF;
modifier_lo = modifier & 0xFFFFFFFF;
```

### 4.2 Common Modifiers

| Modifier | Value | Description |
|----------|-------|-------------|
| Linear | 0x0 | Standard linear layout |
| NVIDIA Tiled | 0x0100000000000002 | NVIDIA-specific tiling |
| NVIDIA Compressed | Various | NVIDIA-specific compression |

## 5. Synchronization

### 5.1 Release Tracking

`wl_buffer.release` event signals when compositor is done:
1. Compositor sends `wl_buffer.release` event
2. MAI can safely reuse or destroy buffer
3. DMA-BUF fd can be reused for next frame

### 5.2 Fence Handling

Android uses fences for synchronization:
- Acquire fence: signals when buffer is ready to read
- Release fence: signals when buffer is done being read
- MAI should track both for proper synchronization

## 6. Zero-Copy Analysis

### 6.1 Zero-Copy Levels

| Level | Description | Status |
|-------|-------------|--------|
| Level 1: FD Transfer | `SCM_RIGHTS` passes fd reference (not copy) | DESIGNED |
| Level 2: Host Bridge | `AndroidSurface` owns fd, `WaylandSurface` borrows metadata | DESIGNED |
| Level 3: DMA-BUF Sharing | Same fd across agent/host/compositor | DESIGNED |
| Level 4: Compositor Import | `zwp_linux_buffer_params_v1::add(fd)` direct import | DESIGNED |
| Level 5: GPU Pipeline | GPU driver may copy internally | UNKNOWN (hardware dependent) |

## 6. Files Created

- `android/MAI_M3_14_PHASE_G_GRAPHICS_ARCHITECTURE.md` — this document

No source code changes in this phase.

## 7. Next Steps

Proceed to Phase M3.14-H — Kernel Requirements, to identify kernel requirements for the Android runtime.
