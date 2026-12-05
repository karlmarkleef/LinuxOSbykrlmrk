# MAI M3.3 — Phase 1: Repository Inspection Architecture Map

**Date:** 2026-11-19  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Phase:** 1 — Repository Inspection  
**Component:** `mai-graphics-bridge`, `mai-window-bridge`, `mai-android-runtime`, MAI workspace  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Purpose of Phase 1

Before any M3.3 implementation, the existing MAI repository was inspected in full
to produce a dependency and architecture map, and to identify which graphics /
surface / Wayland components already exist versus which are placeholders.

No files were modified during this phase.

## 2. Workspace Dependency and Architecture Map

### 2.1 Workspace Members (cargo)

```
android/Cargo.toml
├── mai-core                    # App lifecycle state machine, AndroidRuntimeDriver trait, IPC types
├── mai-window-bridge          # SurfaceControl + Wayland window management (Hyprland IPC)
├── mai-input-bridge           # Android input → uinput / Wayland input (M2.1 complete)
├── mai-graphics-bridge        # DRM/GBM/DMA-BUF/Wayland/EGL/Vulkan/GLES (M3.x)
├── mai-clipboard-bridge       # (M3.x)
├── mai-notification-bridge   # (M3.x)
├── mai-audio-bridge           # PipeWire backend (M2.2 complete)
├── mai-android-runtime        # App lifecycle ↔ bridges wiring
├── mai-package-manager        # APK install/upgrade
├── mai-security-manager       # App security policy
├── mai-android-platform       # Container manager (Waydroid/LXC host side)
└── apk-installer               # APK installer binary
```

### 2.2 M3.3-relevant crate dependency graph

```
android/MAI runtime (MaiRuntime)
        │
        ├── mai-core ───────────────────── AndroidRuntimeDriver trait
        │
        ├── mai-android-runtime ──────── AndroidRuntime (concrete driver)
        │        │
        │        ├── mai-window-bridge ─────── WindowBridge
        │        │        │
        │        │        ├── surface_control.SurfaceControlManager
        │        │        ├── surface_sync.SurfaceSyncManager
        │        │        └── window_manager.WindowManager ──► hyprland_ipc.HyprlandIPC
        │        │                                      (Unix socket /run/user/<UID>/hypr/<sig>/.socket.sock)
        │        │
        │        ├── mai-graphics-bridge ────── GraphicsBridge
        │        │        │
        │        │        ├── backend.DrmGbmBackend ──► drm.DrmManager / dmabuf.DmabufManager
        │        │        │            (M1.1 real DRM/GBM; M3.2 `with_backend` binding)
        │        │        ├── buffer_sync.{SyncFd,SyncObj,FenceValue}   (M3.2)
        │        │        ├── graphics_capabilities.GraphicsCapabilitiesDetector (M3.2)
        │        │        ├── wayland_surface.{WaylandSurface,create_wayland_surface} (M3.2/M3.3)
        │        │        ├── android_surface.AndroidSurface (M3.2)
        │        │        ├── egl/gles/vulkan/virgl managers (stub-level)
        │        │        └── surface.SurfaceManager (stub-level)
        │        │
        │        └── mai-audio-bridge ──────── PipeWireBackend / AndroidAudio (M2.2/M2.2.2)
        │
        └── mai-input-bridge ──────── AndroidInputHandler / WaylandInputHandler (M2.1)
```

Key constraint discovered: `GraphicsBridge` holds `Arc<manager>` fields whose
managers may hold `Arc<DrmGbmBackend>` → `GbmDevice` (raw pointer, !Send).
Therefore `GraphicsBridge` is currently **not Send/Sync**, which limits how it
can be shared; the runtime currently uses a `graphics_enabled: bool` flag instead
of holding the bridge (documented limitation, see `MAI_M3_3_LIMITATIONS.md`).

### 2.3 Module inventory within `mai-graphics-bridge`

| Module | File | M3 status | Real vs Placeholder |
|--------|------|-----------|---------------------|
| DRM backend | `backend.rs` | M1.1/M3.2 | Real: `DrmGbmBackend`, `DrmDeviceHandle` (OwnedFd RAII), `GbmDeviceHandle`, `DrmCapabilities`; `validate_dmabuf_params()` added in M3.3 |
| DRM compat | `drm.rs` | M1.1/M3.2 | Real manager delegating to backend; stub fallback when no backend set |
| DMA-BUF | `dmabuf.rs` | M3.2/M3.3 | Real manager + `validate_dmabuf_params` path; stub fallback when no backend set |
| Buffers | `buffer_sync.rs` | M3.2 | Real: `SyncFd` (sync_file + poll), `SyncObj` (DRM syncobj ioctls), `FenceValue` |
| Android surface | `android_surface.rs` | M2.2/M3.2/M3.3 | Real: DMA-BUF fd + RAII close on Drop; `to_buffer_handle`/`to_buffer_config` conversions |
| Capabilities | `graphics_capabilities.rs` | M3.2 | Real DRM ioctl queries; Wayland caps are placeholders (updated only when a Wayland connection exists) |
| Wayland surface | `wayland_surface.rs` | M2.2→M3.2→M3.3 | M3.3: real `zwp_linux_dmabuf_v1` + `zwp_linux_buffer_params_v1.create_immed` + `wl_surface.attach/commit/damage`; `new_drm` placeholder |
| Surface mgr | `surface.rs` | M2.x | Stub-level (no real wl_surface) |
| EGL/GLES/Vulkan/Virgl | `egl.rs`, `gles.rs`, `vulkan.rs`, `virgl.rs` | M2.x/M3.2 | Stub-level context creation |
| Bridge | `lib.rs` | M3.2/M3.3 | Real: buffer/DMA-BUF/EGL/GLES/Vulkan APIs + M3.3 Wayland surface lifecycle methods |

### 2.4 Runtime wiring inside `mai-android-runtime`

`AndroidRuntime` fields relevant to M3.3:

| Field | Purpose | Status |
|-------|---------|--------|
| `window_bridge: Option<Arc<WindowBridge>>` | Per-app Wayland desktop windows via Hyprland IPC | REAL (creates window through Hyprland IPC) |
| `graphics_enabled: bool` | Flag enabling graphics surface handling | REAL flag, placeholder ID reservation (`Some(1)`) |
| `graphics_surface_id: Option<u64>` (in `AppProcessInfo`) | Graphics surface ID for the app | RESERVED BUT PLACEHOLDER |
| `audio_backend`, `android_audio` | Audio routing | M2.2/M2.2.2 COMPLETE |
| `input_handler` | Input routing | M2.1 COMPLETE |

## 3. Existing Surface Presentation Data Flow (as inspected)

```
Android App (in container)
    │  renders frames to AHardwareBuffer / BufferQueue (SurfaceFlinger)
    ▼
Android Surface ──► dma_buf_fd (RawFd) ──► AndroidSurface (RAII close on Drop)
    │
    ▼
GraphicsBridge::create_wayland_surface_for_app(surface_id, &AndroidSurface, wl_surface)
    │   requires: set_wayland_globals(dmabuf_global, queue_handle) must have been called
    ▼
WaylandSurface::new_dmabuf(queue, dmabuf_global, wl_surface, &AndroidSurface)
    │   zwp_linux_dmabuf_v1.create_params → add(fd, ...) → create_immed(w,h,format,flags) → wl_buffer
    ▼
wl_surface.attach(wl_buffer, 0, 0) → wl_surface.commit()
    │
    ▼
submit_frame(surface_id, FrameData) → attach_buffer + set_surface_damage + commit
    │
    ▼
Hyprland compositor (wl_surface) ──► scanout to display
```

Audio side (M2.2.2) and input side (M2.1) are already wired through
`AndroidRuntime`; M3.3 must preserve those while adding presentation.

## 4. Findings from Phase 1 Inspection (Gaps / Placeholders)

| # | Location | Finding | Classification |
|---|----------|---------|----------------|
| 1 | `mai-graphics-bridge/src/lib.rs::GraphicsBridge::wayland_surface_count` | Returns hardcoded `0 // Placeholder - use async method for accurate count` | PLACEHOLDER — must be fixed |
| 2 | `mai-graphics-bridge/src/lib.rs::GraphicsBridge::submit_frame` | Sets damage region **after** `attach_buffer` (which commits) — damage must precede commit for partial-frame correctness | REAL BUG (ordering) |
| 3 | `mai-graphics-bridge/src/lib.rs::GraphicsBridge::stop` | Does not destroy managed Wayland surfaces on stop | REAL GAP (resource release) |
| 4 | `mai-android-runtime/src/lib.rs` `launch_app_inner` | Reserves `graphics_surface_id = Some(1)` (hardcoded placeholder) | PLACEHOLDER — must be replaced with real reservation |
| 5 | `mai-graphics-bridge/src/graphics_capabilities.rs::detect_wayland_caps` | Returns all-false/zero placeholders; never updated after Wayland connection exists | PLACEHOLDER |
| 6 | `mai-graphics-bridge/src/wayland_surface.rs::new_drm` | `wl_drm` backend returns `ConfigError("wl_drm backend not yet implemented")` | PLACEHOLDER (documented fallback) |
| 7 | `mai-graphics-bridge/src/egl|src/gles|vulkan.rs` managers | Context creation returns synthetic handles (1, 1, 1) — stub-level | PLACEHOLDER (documented) |
| 8 | `GraphicsBridge` Send/Sync | Contains `!Send` GBM-backed managers | DESIGN LIMITATION (documented) |
| 9 | Real Wayland display connection acquisition | No code path yet obtains `ZwpLinuxDmabufV1` global + `QueueHandle` + `wl_surface` via `wayland_client::Connection` | MISSING (needed for real surface creation) |

## 5. Phase 1 Conclusion

The M3.3 foundation is partially present (DMA-BUF + Wayland surface primitives
from M3.2/M3.3), but several genuine implementation gaps and placeholders were
confirmed during inspection and are scheduled to be addressed in Phase 3:

1. Real surface count (remove placeholder).
2. Frame submission ordering (damage before commit).
3. Surface cleanup on bridge stop (resource release).
4. Real graphics surface ID reservation in the runtime (remove `Some(1)` placeholder).
5. Wayland display connection acquisition path (real `wl_surface` creation input).

These fixes require no new external crates and no hardware; they are verifiable
with `cargo check`/`cargo test` in WSL2.
