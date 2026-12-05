# MAI M3.2 — Android Graphics & Surface Bridge — Deep Codebase Audit

**Date:** 2026-11-18  
**Milestone:** M3.2 — Android Graphics & Surface Bridge  
**Scope:** `mai-graphics-bridge`, `mai-android-runtime`, `mai-window-bridge`, `mai-android-platform`, `mai-input-bridge`, `mai-audio-bridge`, `mai-core`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Executive Summary

The MAI codebase contains a substantial graphics foundation in `mai-graphics-bridge` with a **real DRM/GBM backend** already implemented. However, there is **no complete path from Android application surfaces to Wayland compositor windows**. The critical gaps are:

1. **No Android surface ↔ Wayland surface binding**: Android SurfaceFlinger buffers are never imported as DMA-BUF into Wayland surfaces.
2. **No EGL/GLES context that actually works**: Both `EglManager` and `GlesManager` are stubs returning hardcoded handles.
3. **No buffer synchronization/fence handling**: No fence import/export, no syncobj, no timeline sync.
4. **`mai-android-runtime` does not wire graphics**: It wires audio (PipeWire) and input (uinput) but not graphics.
5. **`mai-window-bridge` creates windows but no graphics content**: Windows exist as Wayland protocol objects but have no buffer attached.

**Status: PARTIALLY IMPLEMENTED — Graphics backend exists, but no Android surface → Wayland window path.**

## 2. Existing Graphics Infrastructure (`mai-graphics-bridge`)

**File:** `android/mai-graphics-bridge/src/`  
**Status:** PARTIALLY IMPLEMENTED — Real DRM/GBM backend, stubs for everything else

### 2.1 Implemented Components

| Module | File | Status | Details |
|--------|------|--------|---------|
| DRM/GBM Backend | `backend.rs` | **REAL** | `DrmGbmBackend`, `DrmDeviceHandle` (RAII `OwnedFd`), `GbmDeviceHandle`, real DRM capability queries, real GBM buffer allocation with modifiers, DMA-BUF import/export |
| DRM Manager | `drm.rs` | STUB wrapper | Compatibility wrapper that delegates to `DrmGbmBackend` when set via `set_backend()`, otherwise returns fake buffers |
| DMA-BUF Manager | `dmabuf.rs` | STUB wrapper | Same pattern — delegates to real backend when set, otherwise stub |
| Graphics Bridge | `lib.rs` | PARTIAL | `GraphicsBridge` facade with `GraphicsBridge::with_backend()` to bind real backend |
| Surface Manager | `surface.rs` | STUB | In-memory surface tracking, no Wayland surface creation |
| EGL Manager | `egl.rs` | STUB | Returns hardcoded handles, no real EGL |
| GLES Manager | `gles.rs` | STUB | Returns hardcoded contexts, no real GLES |
| Vulkan Manager | `vulkan.rs` | STUB | Returns hardcoded handles, no real Vulkan |
| VirGL Manager | `virgl.rs` | STUB | Returns hardcoded handles, no real VirGL |

### 2.2 Key Real Implementations

**`DrmGbmBackend`** (`backend.rs`):
- Opens `/dev/dri/renderD128` (or discovers first render node) via `nix::fcntl::open`
- RAII `OwnedFd` for DRM fd via `DrmDeviceHandle`
- Real GBM device creation via `gbm::Device::create_buffer_object`
- Real DRM capability queries (`DRM_IOCTL_CAP` for dumb buffer, prime, atomic, async page flip)
- Real buffer allocation with format conversion (DRM fourcc ↔ MAI `DrmFormat`)
- Real DMA-BUF import via `gbm::Device::import_buffer_object_from_dma_buf_with_modifiers`
- Real buffer handle export with fd, strides, offsets, modifier

**Missing from backend:**
- No buffer **synchronization** (no fences, no timeline syncobj, no `DRM_IOCTL_SYNCOBJ`)
- No EGL/GLES/Vulkan context creation backed by real DRM
- No Wayland surface creation from GBM buffers

### 2.3 The `GraphicsBridge` Facade

`GraphicsBridge::with_backend(config, backend)` binds a real `DrmGbmBackend` into the facade. However:
- `GraphicsBridge::new()` creates all managers with `backend: None` (stub mode)
- Only `with_backend()` wires the real backend
- `submit_frame()` is a stub — returns `Ok(())` without doing anything
- `create_vulkan_surface()`, `create_egl_context()`, `create_gles_context()` return hardcoded handles

## 3. Missing Components (M3.2 Scope)

| Component | Status | Required For |
|-----------|--------|--------------|
| Android SurfaceFlinger buffer acquisition | **Missing** | Getting buffers from Android |
| DMA-BUF import from Android buffers | **Missing** | Getting buffers into Linux |
| EGL context with real DRM/GBM | **Stub** | Rendering to buffers |
| GLES context with real DRM/GBM | **Stub** | Rendering to buffers |
| Wayland surface from DMA-BUF | **Missing** | Displaying buffers |
| Buffer synchronization/fences | **Missing** | Correct frame timing |
| Surface lifecycle ↔ App lifecycle | **Missing** | Window destroyed when app stops |
| Graphics backend in `AndroidRuntime` | **Missing** | Runtime doesn't wire graphics |
| Buffer format compatibility (Android ↔ Linux) | **Missing** | No format negotiation |

## 4. Graphics Architecture Research

### 4.1 The Android Graphics Stack

Android applications render via SurfaceFlinger:
1. App calls `eglSwapBuffers` or `vkQueuePresentKHR`
2. SurfaceFlinger acquires the buffer from the app's `BufferQueue`
3. SurfaceFlinger composites all app buffers
4. Composited buffer is displayed

Each Android app surface has a `BufferQueue` of `GraphicBuffer` objects, each backed by `AHardwareBuffer` (DMA-BUF on modern Android).

### 4.2 Viable Approaches

#### Option A: DMA-BUF Import (Recommended)

Android `AHardwareBuffer` → `AHardwareBuffer_lock()` → `AHardwareBuffer_getNativeHandle()` → `pw_stream_queue_buffer()` via PipeWire DMA-BUF support, OR `wl_drm`/`wl_drm_buffer` → `wl_shm`/DMA-BUF for Wayland.

**Pros:** Zero-copy, real zero-copy when formats match, industry standard
**Cons:** Requires Android root/debuggable to access `AHardwareBuffer` native handle; format/modifier negotiation needed

#### Option B: EGLImageKHR + Wayland EGL

Android creates `EGLImageKHR` from `AHardwareBuffer`, exports as DMA-BUF, Wayland client imports via `wl_drm` or `zwp_linux_dmabuf_v1`.

**Pros:** Standard Wayland approach, works with `wlroots`-based compositors (Hyprland)
**Cons:** Complex, requires EGL on both sides

#### Option C: Pixel Copy (NOT ACCEPTABLE)

Read pixels via `glReadPixels` and upload via `wl_shm` or texture upload.

**Pros:** Simple
**Cons:** High CPU usage, high latency, not zero-copy — **violates milestone requirements**

### 4.3 Recommended Architecture

```
Android SurfaceFlinger (in container)
        |
        v
AHardwareBuffer → DMA-BUF fd (via AHardwareBuffer_getNativeHandle)
        |
        v
PipeWire stream OR Wayland wl_drm/zwp_linux_dmabuf_v1
        |
        v
Compositor (Hyprland)
        |
        v
Display
```

Key interfaces needed:
1. `AHardwareBuffer` from Android NDK (`android/native_window.h`, `android/hardware_buffer.h`)
2. `AHardwareBuffer_getNativeHandle()` → DMA-BUF fd
3. `zwp_linux_dmabuf_v1` (Wayland DMA-BUF protocol) — already in `wayland-protocols` workspace dep
4. `wl_drm` (Wayland DRM protocol) — fallback for older compositors
5. `EGLImageKHR` (optional, if EGL needed)

## 5. Files to Create / Modify

### Create:
- `android/mai-graphics-bridge/src/android_surface.rs` — Android surface ↔ DMA-BUF bridge
- `android/mai-graphics-bridge/src/buffer_sync.rs` — Fence/synchronization primitives
- `android/mai-graphics-bridge/src/wayland_surface.rs` — Wayland surface creation from DMA-BUF
- `android/mai-graphics-bridge/src/graphics_capabilities.rs` — Capability detection

### Modify:
- `android/mai-graphics-bridge/src/lib.rs` — Add new modules, wire `GraphicsBridge::with_backend()` to Android surface path
- `android/mai-android-runtime/src/lib.rs` — Add `graphics_backend` field, wire graphics in `launch_app()`/`stop_app()`
- `android/mai-window-bridge/src/lib.rs` — Accept graphics buffer for window surface
- `android/Cargo.toml` — No new crates needed (workspace deps sufficient)

### Reports:
- `android/MAI_M3_2_AUDIT.md` (this file)
- `android/MAI_M3_2_ARCHITECTURE.md`
- `android/MAI_M3_2_IMPLEMENTATION.md`
- `android/MAI_M3_2_TEST_REPORT.md`
- `android/MAI_M3_2_LIMITATIONS.md`

## 6. Dependencies

No new crates strictly required. Existing workspace deps:
- `libdrm`/`gbm` — already in `mai-graphics-bridge`
- `wayland-client`/`wayland-protocols`/`smithay-client-toolkit` — already in workspace
- `nix` — already in workspace

Potential addition (justify if used):
- None needed for initial implementation

## 7. WSL2 Limitations

- WSL2 exposes `/dev/dri/renderD128` but it's a **virtualized DRM** — GPU execution may not work
- No Wayland compositor in WSL2 → Wayland surface creation tests skip
- No Android container → No `AHardwareBuffer` source
- `cargo check` / `cargo test --lib` / `cargo clippy` / `cargo fmt` work without hardware
- DMA-BUF import/export tests skip when no DRM device available

## 8. Security Considerations

- Android apps must **not** get direct `/dev/dri` access — all GPU access goes through the container's composited surface
- DMA-BUF fds are passed via `lxc-attach` (already the container boundary) — no direct host device access
- Buffer formats must be validated — no arbitrary GPU commands from Android
- Memory limits enforced via `ResourceLimits` in `mai-core`

## 9. Files Summary

| File | Action | Purpose |
|------|--------|---------|
| `mai-graphics-bridge/src/android_surface.rs` | Create | Android surface ↔ DMA-BUF bridge |
| `mai-graphics-bridge/src/buffer_sync.rs` | Create | Fence/sync primitives |
| `mai-graphics-bridge/src/wayland_surface.rs` | Create | Wayland surface from DMA-BUF |
| `mai-graphics-bridge/src/graphics_capabilities.rs` | Create | Capability detection |
| `mai-graphics-bridge/src/lib.rs` | Modify | Add modules, wire graphics path |
| `mai-android-runtime/src/lib.rs` | Modify | Add graphics backend field, wire in launch/stop |
| `android/Cargo.toml` | Modify | No new deps (workspace sufficient) |

---

*Audit generated: 2026-11-18*  
*MAI M3.2 Android Graphics & Surface Bridge Audit*
