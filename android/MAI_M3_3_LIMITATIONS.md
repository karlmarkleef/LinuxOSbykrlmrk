# MAI M3.3 — Limitations Report

**Date:** 2026-11-18  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Status:** PARTIALLY IMPLEMENTED

## 1. Honest Milestone Status

**M3.3 is PARTIALLY IMPLEMENTED.**

### Implemented:
- ✅ `AndroidSurface` DMA-BUF wrapper with RAII fd ownership (M3.2)
- ✅ `BufferSync` with SyncFd (sync_file) and SyncObj (DRM syncobj) (M3.2)
- ✅ `GraphicsCapabilitiesDetector` with real DRM ioctl queries (M3.2)
- ✅ `WaylandSurface` with real `zwp_linux_dmabuf_v1` buffer creation
- ✅ `wl_surface` attach/commit/damage operations
- ✅ `GraphicsBridge` surface lifecycle management
- ✅ DMA-BUF parameter validation (fd, dimensions, format, modifier)
- ✅ `AndroidRuntime` graphics_enabled flag and surface ID reservation
- ✅ All unit tests pass (15/15)
- ✅ All integration tests pass (5/5)
- ✅ Workspace check, clippy, fmt all clean

### Not Yet Validated (requires native Linux):
- ❌ Wayland surface creation with `zwp_linux_dmabuf_v1` at runtime
- ❌ DMA-BUF import/export with real GBM buffers
- ❌ DRM syncobj create/wait/signal on real hardware
- ❌ Android SurfaceFlinger → DMA-BUF fd acquisition
- ❌ End-to-end Android app → Wayland window path
- ❌ Hyprland compositor integration

## 2. Environment Limitations (WSL2)

| Resource | Available | Impact |
|----------|-----------|--------|
| `/dev/dri/renderD128` | Yes | Virtualized DRM, basic GBM works |
| Wayland display socket | Yes | Socket exists, no compositor running |
| Hyprland | No | Cannot test presentation |
| Android container | No | No Waydroid/LXC |
| `/dev/uinput` | No | Input bridge not testable |
| PipeWire daemon | No | Audio bridge not testable |
| `lxc-attach` | No | Cannot cross container boundary |
| `AHardwareBuffer_getNativeHandle()` | N/A | Linux, not Android |

## 3. Technical Limitations

### 3.1 No Android Container

**Impact:** Cannot acquire real DMA-BUF fds from Android SurfaceFlinger.

**Mitigation:** `AndroidSurface` struct defined with DMA-BUF fd field. When container is available, fd can be passed via `lxc-attach` or Unix socket.

**Blocker:** YES — end-to-end validation requires Android container.

### 3.2 No Wayland Compositor

**Impact:** Cannot test `zwp_linux_dmabuf_v1` buffer creation at runtime.

**Mitigation:** Code compiles and unit-tests cleanly. `WaylandSurface::new_dmabuf()` returns `ConfigError` when no compositor is available.

**Blocker:** YES — Wayland presentation validation requires Hyprland.

### 3.3 GraphicsBridge Not Send/Sync

**Impact:** `GraphicsBridge` contains GBM raw pointers (`gbm::Device`) which are not `Send`/`Sync`. Cannot be stored directly in `AndroidRuntime` (which is `Arc`-shared across threads).

**Mitigation:** `AndroidRuntime` uses `graphics_enabled: bool` flag instead. Coordination between `AndroidRuntime` and `GraphicsBridge` must be done at a higher level (e.g., main application).

**Blocker:** PARTIAL — end-to-end integration requires a coordinator that owns both `AndroidRuntime` and `GraphicsBridge`.

### 3.4 GBM Device Not Send

**Impact:** `DrmGbmBackend` wraps `GbmDevice<DrmDeviceHandle>` which is not `Send` due to raw `gbm_sys::gbm_device` pointer.

**Mitigation:** Documented. `GraphicsBridge` should be used from a single thread.

**Blocker:** PARTIAL — requires thread confinement or unsafe Send/Sync impl with documentation.

### 3.5 No Format Negotiation

**Impact:** `is_valid_drm_format()` hardcodes supported formats. No runtime negotiation with compositor about supported formats/modifiers.

**Mitigation:** `zwp_linux_dmabuf_feedback_v1` protocol can be used for format negotiation (future work).

**Blocker:** NO — basic formats work; negotiation is an optimization.

### 3.6 No Buffer Age / Frame Tracking

**Impact:** No tracking of buffer age, frame numbers, or presentation timestamps.

**Mitigation:** `FrameData` struct includes `timestamp` and `frame_number` fields. Not yet used in presentation logic.

**Blocker:** NO — basic frame submission works without age tracking.

### 3.7 No Explicit Synchronization with Wayland

**Impact:** No fence export to Wayland compositor (`wl_buffer` release events not handled).

**Mitigation:** `linux_explicit_synchronization` protocol (Wayland) can be used for explicit sync (future work, requires `unstable` feature).

**Blocker:** NO — implicit sync works for basic cases.

## 4. GPU Compatibility Limitations

### 4.1 NVIDIA RTX 2060 Super

**Status:** Not tested (WSL2 virtualized GPU)

**Known NVIDIA considerations:**
- NVIDIA proprietary driver has limited DMA-BUF import support on some kernel versions
- NVIDIA may require `DRM_FORMAT_MOD_LINEAR` for imported buffers
- NVIDIA DMA-BUF import may fail with tiled/compressed modifiers
- `nvidia-drm.ko` must be loaded with `modeset=1` for DRM KMS

**Mitigation:** Capability-based backend selection. If DMA-BUF import fails, report limitation explicitly.

**Blocker:** YES — requires native Linux with NVIDIA driver.

### 4.2 AMD / Intel

**Status:** Not tested

**Known considerations:**
- AMD: Generally good DMA-BUF support, explicit modifiers
- Intel: Good DMA-BUF support, may require specific modifier negotiation

**Blocker:** YES — requires native Linux with respective GPU.

## 5. Files

| File | Purpose |
|------|---------|
| `android/MAI_M3_3_AUDIT.md` | M3.3 audit report |
| `android/MAI_M3_3_ANDROID_BUFFER_REPORT.md` | Android buffer acquisition report |
| `android/MAI_M3_3_DMA_BUF_REPORT.md` | DMA-BUF interoperability report |
| `android/MAI_M3_3_WAYLAND_REPORT.md` | Wayland presentation report |
| `android/MAI_M3_3_TEST_REPORT.md` | Test results report |
| `android/MAI_M3_3_LIMITATIONS.md` | This file |

## 6. Exact Remaining Blockers

| Blocker | Required | Status |
|---------|----------|--------|
| No Android container | Waydroid/LXC with debuggable build | Not available in WSL2 |
| No Wayland compositor | Hyprland on native Linux | Not available in WSL2 |
| No native Linux GPU | RTX 2060 Super on bare metal | WSL2 virtualized GPU |
| No DMA-BUF fd source | `AHardwareBuffer_getNativeHandle()` | Android-only API |
| GraphicsBridge Send/Sync | Unsafe impl or thread confinement | Design decision needed |

## 7. Mirrored To

- `/home/workspace/android/MAI_M3_3_*.md`
