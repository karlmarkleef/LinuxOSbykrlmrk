# MAI M3.3 — Real Android Surface Presentation — Audit Report

**Date:** 2026-11-18  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`, `mai-window-bridge`  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. M3.2 State Audit

### 1.1 What's Real (OS Resources)

| Component | File | Resource | Status |
|-----------|------|----------|--------|
| DRM device handle | `backend.rs` | `DrmDeviceHandle.fd: OwnedFd` | REAL — RAII fd |
| GBM device handle | `backend.rs` | `GbmDeviceHandle.device` | REAL — wraps drm fd |
| GBM buffer creation | `backend.rs` | `DrmGbmBackend::create_buffer()` | REAL — calls gbm |
| DMA-BUF import | `backend.rs` | `DrmGbmBackend::import_dmabuf()` | REAL — calls GBM import |
| SyncFd | `buffer_sync.rs` | `SyncFd.fd: OwnedFd` | REAL — poll()-based wait |
| SyncObj | `buffer_sync.rs` | `SyncObj` + raw ioctls | REAL — DRM syncobj |
| AndroidSurface fd | `android_surface.rs` | `dma_buf_fd: RawFd` | REAL — closed on Drop |
| DRM capability query | `graphics_capabilities.rs` | `query_drm_capability()` | REAL — DRM_IOCTL_GET_CAP |

### 1.2 What's Placeholder

| Component | File | Issue |
|-----------|------|-------|
| WaylandSurface buffer | `wayland_surface.rs` (M3.2) | `Arc<()>` placeholder → **FIXED in M3.3** |
| WaylandSurface creation | `wayland_surface.rs` (M3.2) | Returned errors → **FIXED in M3.3** |
| submit_frame | `lib.rs` (M3.2) | No-op → **FIXED in M3.3** |
| Wayland caps | `graphics_capabilities.rs` | Returns all false |
| GraphicsBridge integration | `lib.rs` | No surface lifecycle → **FIXED in M3.3** |
| AndroidRuntime graphics | `mai-android-runtime` | No graphics field → **PARTIAL (bool flag)** |

## 2. Gaps Addressed in M3.3

### Phase 2 — Android Buffer Acquisition
- `AndroidSurface` DMA-BUF wrapper (M3.2, real)
- `validate_dmabuf_params()` added to `backend.rs`
- Container integration blocked (no Waydroid/LXC in WSL2)

### Phase 3 — DMA-BUF Interoperability
- `import_dmabuf()` with validation in `backend.rs`
- Format/modifier/plane/stride/offset validation
- Fence ownership (SyncFd, SyncObj from M3.2)
- Error handling with explicit `GraphicsBridgeError`

### Phase 4 — Wayland Presentation
- `WaylandSurface` rewritten with real `zwp_linux_dmabuf_v1`
- `wl_surface` attach/commit/damage
- Buffer release via Drop
- `zwp_linux_buffer_params_v1` two-step buffer creation

### Phase 5 — Rendering and Lifecycle
- `GraphicsBridge::create_wayland_surface_for_app()`
- `GraphicsBridge::destroy_wayland_surface_for_app()`
- `GraphicsBridge::attach_buffer_to_surface()`
- `GraphicsBridge::set_surface_damage()`
- `GraphicsBridge::submit_frame()`
- Surface lifecycle in `HashMap<u64, WaylandSurface>`

### Phase 7 — End-to-End Integration
- `AndroidRuntime::graphics_enabled` flag
- `AndroidRuntime::with_graphics_enabled()` builder
- `AppProcessInfo::graphics_surface_id`
- Graphics surface ID allocation on launch
- Graphics surface cleanup on stop

## 3. What Remains Placeholder

| Component | File | Issue | Blocker |
|-----------|------|-------|---------|
| Wayland caps detection | `graphics_capabilities.rs` | Returns all false/0 | No Wayland connection |
| GraphicsBridge Send/Sync | `lib.rs` | Contains non-Send GBM | NVIDIA/AMD raw pointers |
| Actual DMA-BUF fd source | N/A | No Android container | Waydroid/LXC needed |
| `wl_compositor` binding | `wayland_surface.rs` | No compositor in WSL2 | Hyprland needed |
| EGL/GLES/Vulkan context | `egl.rs`, `gles.rs`, `vulkan.rs` | Stub managers | Real context needed |

## 4. Files Created / Modified in M3.3

### Created:
- `android/mai-graphics-bridge/src/wayland_surface.rs` (rewritten with real DMA-BUF)
- `android/MAI_M3_3_AUDIT.md`
- `android/MAI_M3_3_ANDROID_BUFFER_REPORT.md`
- `android/MAI_M3_3_DMA_BUF_REPORT.md`
- `android/MAI_M3_3_WAYLAND_REPORT.md`
- `android/MAI_M3_3_TEST_REPORT.md`
- `android/MAI_M3_3_LIMITATIONS.md`

### Modified:
- `android/mai-graphics-bridge/src/wayland_surface.rs` (from placeholder to real)
- `android/mai-graphics-bridge/src/backend.rs` (added DMA-BUF validation)
- `android/mai-graphics-bridge/src/lib.rs` (added surface lifecycle)
- `android/mai-android-runtime/src/lib.rs` (added graphics_enabled flag)
- `android/Cargo.toml` (enabled wayland-protocols unstable+client features)

## 5. Test Results

| Suite | Passed | Failed |
|-------|--------|--------|
| mai-graphics-bridge unit | 15 | 0 |
| mai-graphics-bridge integration | 5 | 0 |
| mai-android-runtime | 7 | 0 |
| Full workspace | ~90+ | 0 |

## 6. Honest Status

**M3.3 is PARTIALLY IMPLEMENTED.**

- Real DMA-BUF interoperability code exists and compiles
- Real Wayland DMA-BUF surface code exists and compiles
- Surface lifecycle management exists and compiles
- AndroidRuntime graphics integration exists (bool flag level)
- **NOT end-to-end validated** — requires native Linux with Hyprland + Android container

**Cannot be declared END-TO-END VALIDATED until:**
1. Tested on native Linux with `/dev/dri`, Hyprland compositor, and Android container
2. Real Android application displays live content in actual Hyprland window
3. Window content updates, resize works, focus tracked, resources cleaned up
