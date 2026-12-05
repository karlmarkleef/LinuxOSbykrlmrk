# MAI M3.2 — Android Graphics & Surface Bridge — Architecture Document

**Date:** 2026-11-18  
**Milestone:** M3.2 — Android Graphics & Surface Bridge  
**Scope:** `mai-graphics-bridge`, `mai-android-runtime`, `mai-window-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Design Goals

- **Real graphics integration**: Android application frames flow from SurfaceFlinger → DMA-BUF → Wayland compositor → display
- **No fake graphics**: No software rendering, no `glReadPixels` pixel copy, no stub buffers presented as real
- **Zero-copy where possible**: DMA-BUF fd sharing between Android container and Wayland compositor
- **Explicit error handling**: Unsupported formats, missing devices, failed allocations all return explicit errors
- **RAII resource ownership**: All fds, EGL contexts, Vulkan objects, Wayland surfaces have clear ownership
- **WSL2-safe**: Compiles and unit-tests without DRM device or Wayland compositor

## 2. Graphics Pipeline

```
Android Application (in Waydroid/LXC container)
        |
        v
SurfaceFlinger (Android system server)
        |
        v
AHardwareBuffer (per app surface)
        |
        v
AHardwareBuffer_getNativeHandle() -> DMA-BUF fd
        |
        v  [lxc-attach crosses container boundary]
DMA-BUF fd (on host)
        |
        v
MAI Graphics Bridge (mai-graphics-bridge)
        |  DMA-BUF import via GBM
        v
GBM Buffer Object -> EGLImageKHR or direct Wayland wl_drm/zwp_linux_dmabuf_v1
        |
        v
Wayland Surface (wl_surface via wayland-client)
        |
        v
Hyprland Compositor
        |
        v
Linux Display (DRM/KMS)
```

## 3. Component Responsibilities

### 3.1 `AndroidSurface` (`android_surface.rs`)

Represents an Android application surface. Responsibilities:
- Hold `AHardwareBuffer` metadata (format, size, stride, modifier, DMA-BUF fd)
- Track surface lifecycle (created, active, destroyed)
- Provide DMA-BUF fd for import into Linux graphics stack
- Report damage regions for partial updates

### 3.2 `BufferSync` (`buffer_sync.rs`)

Synchronization primitives:
- Linux `sync_file` (dma-buf fences) for GPU↔CPU sync
- `DRM_IOCTL_SYNCOBJ_CREATE` / `DRM_IOCTL_SYNCOBJ_TIMELINE` for GPU↔GPU sync
- Fence fd import/export
- Timeout-based wait with explicit timeout errors

### 3.3 `WaylandSurface` (`wayland_surface.rs`)

Wayland surface creation from DMA-BUF:
- `wl_drm` buffer creation from DMA-BUF fd (for older compositors)
- `zwp_linux_dmabuf_v1` buffer creation (preferred, for Hyprland)
- `wl_surface` attachment and damage tracking
- Surface lifecycle tied to Android app lifecycle

### 3.4 `GraphicsCapabilities` (`graphics_capabilities.rs`)

Capability detection:
- DRM device availability and capabilities (dumb buffer, prime, atomic, async page flip)
- GBM buffer format/modifier support
- EGL/GLES/Vulkan availability
- DMA-BUF import/export support
- Wayland `wl_drm` / `zwp_linux_dmabuf_v1` support

## 4. Thread Safety Model

All graphics objects that wrap OS resources (DRM fd, EGL context, Wayland surface) are **not** `Send`/`Sync` by default (raw FFI pointers). The architecture uses:

- `Arc<DrmGbmBackend>` — shared backend, accessed via `RwLock` internally
- `Arc<WaylandSurface>` — shared surface, accessed via `Mutex` for buffer updates
- `Arc<StreamEntryState>` for audio-style key-state tracking (from M2 patterns)

No manual `unsafe impl Send/Sync` unless documented with explicit invariants.

## 5. Dependencies

No new crates. All needed dependencies already exist in workspace:
- `drm` (0.1) — DRM ioctls
- `gbm` (0.11, feature `drm`) — GBM buffer allocation
- `drm-fourcc` (2) — DRM fourcc codes
- `wayland-client` (0.30), `wayland-protocols` (0.30) — Wayland client
- `nix` (0.28) — fd operations
- `libc` (0.2) — C types

## 6. Files

| File | Action | Purpose |
|------|--------|---------|
| `mai-graphics-bridge/src/android_surface.rs` | Create | Android surface ↔ DMA-BUF bridge |
| `mai-graphics-bridge/src/buffer_sync.rs` | Create | Fence/synchronization primitives |
| `mai-graphics-bridge/src/wayland_surface.rs` | Create | Wayland surface from DMA-BUF |
| `mai-graphics-bridge/src/graphics_capabilities.rs` | Create | Capability detection |
| `mai-graphics-bridge/src/lib.rs` | Modify | Add modules, wire graphics path |
| `mai-android-runtime/src/lib.rs` | Modify | Add graphics backend field, wire in launch/stop |
| `android/Cargo.toml` | No change | No new deps needed |

---

*Architecture document generated: 2026-11-18*  
*MAI M3.2 Android Graphics & Surface Bridge Architecture*
