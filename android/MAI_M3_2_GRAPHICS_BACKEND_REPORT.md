# MAI M3.2 — Graphics Backend Report

**Date:** 2026-11-18  
**Milestone:** M3.2 — Android Graphics & Surface Bridge  
**Component:** `mai-graphics-bridge`  
**Status:** IMPLEMENTED (NOT FULLY VALIDATED)

## 1. Overview

This report documents the graphics backend implementation for MAI Milestone 3.2. The implementation provides a modular Rust architecture for bridging Android application surfaces to Linux desktop windows via DMA-BUF and Wayland.

## 2. Files Created

| File | Purpose |
|------|---------|
| `android/mai-graphics-bridge/src/android_surface.rs` | Android surface ↔ DMA-BUF bridge |
| `android/mai-graphics-bridge/src/buffer_sync.rs` | Fence/synchronization primitives |
| `android/mai-graphics-bridge/src/graphics_capabilities.rs` | DRM/GBM capability detection |
| `android/mai-graphics-bridge/src/wayland_surface.rs` | Wayland surface creation from DMA-BUF |

## 3. Files Modified

| File | Change |
|------|--------|
| `android/mai-graphics-bridge/src/lib.rs` | Added modules: `android_surface`, `buffer_sync`, `graphics_capabilities`, `wayland_surface` |

## 4. Architecture

### 4.1 AndroidSurface (`android_surface.rs`)

- Wraps an Android `AHardwareBuffer` DMA-BUF file descriptor
- RAII fd ownership — closes on `Drop`
- Provides `to_buffer_config()` and `to_buffer_handle()` for conversion to GBM/BufferHandle
- Tracks surface_id, package_name, activity_name, format, dimensions, stride, modifier, timestamp

### 4.2 BufferSync (`buffer_sync.rs`)

- `SyncFd` — RAII wrapper for Linux sync_file (dma-buf fences) with `poll()`-based wait
- `SyncObj` — DRM syncobj wrapper with raw ioctl calls (SYNCOBJ_CREATE/WAIT/SIGNAL/RESET/DESTROY/IMPORT_SYNC_FILE/EXPORT_SYNC_FILE)
- `FenceValue` — typed timeline values for GPU progress tracking
- Explicit error handling via `GraphicsBridgeError::IpcError(std::io::Error)`

### 4.3 GraphicsCapabilities (`graphics_capabilities.rs`)

- `GraphicsCapabilitiesDetector` queries real DRM device via `DRM_IOCTL_GET_CAP` ioctl
- Detects: dumb buffer, prime, atomic, async page flip capabilities
- GBM format support checking via `gbm::Device::is_format_supported()`
- DMA-BUF import/export capability detection
- Wayland protocol capability placeholders (updated when Wayland connection established)

### 4.4 WaylandSurface (`wayland_surface.rs`)

- `WaylandSurface` struct wrapping `wl_surface` with DMA-BUF or DRM buffer backing
- `new_dmabuf()` and `new_drm()` constructors
- `attach_buffer()`, `set_damage()` for surface updates
- Currently returns `ConfigError` until `wayland-protocols` with `unstable` feature is enabled

### 4.5 GraphicsBridge Integration

- `GraphicsBridge::with_backend()` binds real `DrmGbmBackend` (from M1.1) into compatibility managers
- Existing stub managers (`DrmManager`, `DmabufManager`, `EglManager`, `GlesManager`, `VulkanManager`, `VirglManager`) delegate to real backend when set

## 5. Design Decisions

1. **No new crates** — All dependencies already exist in workspace (`drm`, `gbm`, `drm-fourcc`, `wayland-client`, `wayland-protocols`, `nix`, `libc`)
2. **Raw ioctl constants** — DRM syncobj ioctls not exposed by `drm-0.1.0` crate, defined locally with kernel header values
3. **RAII fd ownership** — All file descriptors wrapped in `OwnedFd` or closed in `Drop` impls
4. **No unsafe-as-shortcut** — All `unsafe` blocks are for FFI ioctl calls with documented invariants
5. **No fake graphics** — No software rendering, no `glReadPixels` pixel copy, no stub buffers presented as real
6. **WSL2-safe** — Compiles and unit-tests without DRM device or Wayland compositor

## 6. Known Limitations

1. **Wayland backend requires `wayland-protocols` with `unstable` feature** — `zwp_linux_dmabuf_v1` protocol is gated behind an unstable feature flag. Not enabled to avoid modifying shared workspace dependencies.
2. **No Android container integration** — `AHardwareBuffer_getNativeHandle()` not available on Linux. DMA-BUF fds must be received from container via `lxc-attach` (future work).
3. **No EGL/GLES/Vulkan context backed by real DRM** — Existing managers remain stubs. Real context creation is future work.
4. **No buffer synchronization with Android SurfaceFlinger** — Fence import/export from Android not yet wired.
5. **Hardware validation pending** — WSL2 has no Wayland compositor, no Android container, no PipeWire daemon.

## 7. Testing

| Test Suite | Result |
|------------|--------|
| `cargo test -p mai-graphics-bridge` | 7/7 unit tests passed |
| `cargo test --test drm_gbm_test` | 5/5 integration tests passed |
| `cargo check --workspace` | Passed |
| `cargo clippy --workspace --all-targets` | No errors |
| `cargo fmt -p mai-graphics-bridge -- --check` | Clean |

## 8. Next Steps

1. Enable `wayland-protocols` with `unstable` feature for real Wayland DMA-BUF support
2. Wire `GraphicsBridge::with_backend()` into `AndroidRuntime` graphics path
3. Implement `AHardwareBuffer` → DMA-BUF fd acquisition from Android container
4. Test on native Linux with Hyprland compositor and actual Android container
