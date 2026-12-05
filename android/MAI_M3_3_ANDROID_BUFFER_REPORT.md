# MAI M3.3 — Android Buffer Acquisition Report

**Date:** 2026-11-18  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`  
**Status:** PARTIALLY IMPLEMENTED

## 1. Android Buffer Acquisition Mechanisms Evaluated

### 1.1 AHardwareBuffer (Primary Target)

**Interface:** `AHardwareBuffer_getNativeHandle()` from Android NDK (`android/hardware_buffer.h`)

**How it works:**
1. Android app renders to a Surface via EGL/GLES/Vulkan
2. SurfaceFlinger manages the app's BufferQueue of `GraphicBuffer` objects
3. Each `GraphicBuffer` is backed by an `AHardwareBuffer`
4. `AHardwareBuffer_lock()` provides CPU access
5. `AHardwareBuffer_getNativeHandle()` returns a `native_handle_t` containing DMA-BUF file descriptors
6. The DMA-BUF fd can be passed to the Linux host via `lxc-attach` (container boundary)

**Pros:**
- Zero-copy DMA-BUF sharing between Android container and Linux host
- Industry-standard Android graphics API
- Direct buffer handle access without pixel copies

**Cons:**
- Requires Android root/debuggable build to access `AHardwareBuffer_getNativeHandle()`
- Requires SurfaceFlinger cooperation (app must be running)
- Buffer lifetime must be coordinated between Android and Linux
- Format/modifier compatibility must be negotiated

### 1.2 SurfaceFlinger BufferQueue

**Interface:** Android system server IPC (Binder)

**How it works:**
- SurfaceFlinger maintains a BufferQueue per app surface
- Buffers are dequeued by the app, queued for composition
- DMA-BUF fences synchronize GPU↔GPU access

**Pros:**
- Direct access to composited frames
- Built-in synchronization via fences

**Cons:**
- Requires Binder IPC access to SurfaceFlinger
- Requires elevated privileges in container
- Complex protocol

### 1.3 Hardware Composer (HWC)

**Interface:** Android HAL (`hardware/hwcomposer.h`)

**Pros:**
- Direct access to display controller buffers

**Cons:**
- HAL-level access requires root/kernel module
- Vendor-specific implementations
- Not suitable for cross-container sharing

### 1.4 Gralloc

**Interface:** `gralloc` HAL module

**Pros:**
- Direct buffer allocation access

**Cons:**
- Deprecated in favor of AHardwareBuffer
- Vendor-specific
- No DMA-BUF export guarantee

## 2. Selected Mechanism: AHardwareBuffer + DMA-BUF

**Rationale:** AHardwareBuffer is the standard Android NDK API for buffer sharing. DMA-BUF is the Linux kernel mechanism for buffer sharing. Together they provide a zero-copy path from Android app → SurfaceFlinger → AHardwareBuffer → DMA-BUF fd → Linux GBM → Wayland compositor.

## 3. Implementation

### 3.1 DMA-BUF File Descriptor Handling

The `AndroidSurface` struct in `mai-graphics-bridge/src/android_surface.rs` wraps a DMA-BUF fd:

```rust
pub struct AndroidSurface {
    pub surface_id: u64,
    pub package_name: String,
    pub activity_name: String,
    pub dma_buf_fd: RawFd,       // DMA-BUF file descriptor (RAII: closed on Drop)
    pub format: DrmFormat,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub modifier: u64,
    pub timestamp: u64,
}
```

**RAII ownership:** The `dma_buf_fd` is closed in `Drop` via `libc::close()`.

### 3.2 DMA-BUF Parameter Validation

Added `validate_dmabuf_params()` in `backend.rs`:

- Validates fd >= 0
- Validates dimensions > 0
- Validates format is supported by GBM (`convert_format()`)
- Validates modifier is not `DRM_FORMAT_MOD_INVALID` (u64::MAX)
- Returns explicit `GraphicsBridgeError::DmabufImportFailed` on invalid parameters

### 3.3 Buffer Acquisition from Container (Not Yet Available)

The actual DMA-BUF fd acquisition from the Android container requires:
1. Android container running (Waydroid/LXC) — **NOT available in WSL2**
2. App running with SurfaceFlinger buffer — **NOT available in WSL2**
3. `AHardwareBuffer_getNativeHandle()` call — **requires debuggable Android build**
4. FD passing via `lxc-attach` — **lxc not available in WSL2**

**Status:** Interface defined, implementation blocked by missing Android container.

## 4. Files Created / Modified

| File | Change |
|------|--------|
| `android/mai-graphics-bridge/src/android_surface.rs` | AndroidSurface DMA-BUF wrapper (M3.2, real fd RAII) |
| `android/mai-graphics-bridge/src/backend.rs` | Added `validate_dmabuf_params()` and `format_bytes_per_pixel()` |

## 5. Limitations

| Limitation | Impact | Mitigation |
|------------|--------|------------|
| No Android container in WSL2 | Cannot acquire real DMA-BUF fds | Interface defined; container integration deferred |
| No `AHardwareBuffer_getNativeHandle()` on Linux | Cannot test buffer acquisition | Defined struct for when fd is available |
| No `lxc-attach` in WSL2 | Cannot pass fd across container boundary | Interface defined for future container integration |
| Buffer lifetime coordination not implemented | Risk of use-after-free if Android closes fd first | Drop-based RAII on Linux side |

## 6. Next Steps

1. Deploy on native Linux with Waydroid/LXC Android container
2. Implement `AHardwareBuffer_getNativeHandle()` call via JNI or native shim
3. Pass DMA-BUF fd from container to host via `lxc-attach` or Unix socket
4. Test DMA-BUF import with real Android app buffers
