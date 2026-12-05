# MAI M3.3 — Phase 2: Technical Architecture Analysis

**Date:** 2026-11-19  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Phase:** 2 — Technical Architecture Analysis  
**Component:** `mai-graphics-bridge`, `mai-window-bridge`, `mai-android-runtime`, MAI workspace  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild)

## 1. Scope of Analysis

This phase analyzes how an Android application surface can be presented as a
native Wayland window managed by the Linux compositor (Hyprland), based on the
code actually present in the repository after Phases M1.1 / M2.x / M3.1 / M3.2.

## 2. Approach A — Wayland Surface Integration

### 2.1 Requirements

For each Android app surface to appear as an independent desktop window:

- Surface ownership: who owns the `wl_surface`? (client = MAI Rust bridge)
- Buffer allocation: where is the buffer allocated? (Android via AHardwareBuffer,
  Linux via GBM/virtio-gpu, or imported via DMA-BUF)
- Buffer import: `zwp_linux_dmabuf_v1` bind + `zwp_linux_buffer_params_v1`
- Synchronization: DMA-BUF fences / sync_file / syncobj between Android GPU
  (render) and Linux compositor GPU (scanout)
- Presentation scheduling: `wl_surface.attach` + `wl_surface.commit`
- Resize handling: new buffer dimensions → re-attach
- Window lifecycle: destroy surface ↔ stop app, without killing app
- Damage tracking: `wl_surface.damage` + compositor feedback

### 2.2 Chosen Approach (as implemented in M3.2/M3.3 code)

The implemented path uses the standard `zwp_linux_dmabuf_v1` protocol:

```
Android: AHardwareBuffer (GPU-rendered, DMA-BUF)
  │  dma_buf fd
  ▼
AndroidSurface { dma_buf_fd: RawFd, format, width, height, stride, modifier, timestamp }
  │  to_buffer_handle() → BufferHandle
  ▼
WaylandSurface::new_dmabuf(queue_handle, zwp_linux_dmabuf_v1, wl_surface, &AndroidSurface)
  │  params.add(fd, plane_idx=0, offset=0, stride, modifier_hi, modifier_lo)
  │  params.create_immed(width, height, format, flags, queue, user) → wl_buffer
  │  params.destroy()
  ▼
wl_surface.attach(wl_buffer, 0, 0) → wl_surface.commit()
  ▼
Hyprland (compositor) scans out via DRM/KMS or GPU
```

### 2.3 Order of operations bug found in current code

`GraphicsBridge::submit_frame` currently performs:

```
attach_buffer_to_surface()  // internally: attach + commit
set_surface_damage(...)       // damage applied AFTER commit → ineffective for current frame
```

Per the Wayland protocol, `wl_surface.damage` marks the dirty region for the
pending frame, and `attach + commit` presents. Damage must therefore be applied
before (or atomically with) the commit. The M3.3 implementation will add a
damage-aware attach path so partial-frame presentation is correct.

### 2.4 Ownership / RAII

- `AndroidSurface.dma_buf_fd: RawFd` — closed via `Drop` (`libc::close`) ✔
- `WaylandSurface` holds `WlSurface` + `WlBuffer` (refcounted proxies) + optional
  `AndroidSurface` — dropped automatically ✔
- `SyncFd` wraps `OwnedFd` with RAII ✔
- `SyncObj` borrows DRM fd for ioctl lifetime (per-driver syncobj semantics) —
  acceptable per kernel design, documented
- `GraphicsBridge` must destroy surfaces on stop (`Drop`-based cleanup missing
  in `stop()`)

## 3. Approach B — Graphics Buffer Transport

| Option | Description | Status in repo | Assessment |
|--------|-------------|----------------|------------|
| DMA-BUF | Linux kernel buffer sharing; import via GBM PRIME or direct fd | Real code path (`import_dmabuf`, `validate_dmabuf_params`) | **Primary**; zero-copy when modifiers/format match |
| GBM | Linux buffer allocation for scanout/render | Real (`DrmGbmBackend::create_buffer`) | Host-side allocation for exported buffers; not used for imported Android fds |
| EGL | EGL handles on GBM | Stub manager (`EglManager::create_context` returns synthetic handles) | Future work (Android EGL ↔ host EGL interop not implemented per M3.2 constraints) |
| Vulkan external memory | `VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BIT_EXT` | Stub manager (`VulkanManager::create_surface` returns handle 1) | Future work; clean future-facing interface exists |
| VirGL | Virtual GPU (renderer) | Stub (`VirglManager::create_buffer` returns fd 1) | Fallback only, not target hardware path |
| Shared memory fallback | `memfd`/shm + CPU copy | Not present | Acceptable only if DMA-BUF unavailable; must be explicit, never fake |

Zero-copy claim: valid only when Android renders to AHardwareBuffer-backed
DMA-BUF and Linux imports the same fd without format conversion. Format
conversion or modifier mismatch forces copies. Not universally possible —
documented, no fake zero-copy claims.

NVIDIA RTX 2060 Super (8GB): proprietary driver DMA-BUF import constraints
(`DRM_FORMAT_MOD_LINEAR` often required; tiled/compressed modifiers may be
rejected); `nvidia-drm.ko` modeset=1 requirement. Not validated in WSL2.

## 4. Approach C — Android Graphics Integration

| Interface | Role | Availability |
|-----------|------|--------------|
| `AHardwareBuffer` + `AHardwareBuffer_getNativeHandle()` | Source of DMA-BUF fd | **Android-only API** — not callable on Linux host; fd must cross container boundary (lxc-attach / socket) |
| `SurfaceFlinger` BufferQueue | Buffer lifecycle mgmt | In-container; opaque to Rust host |
| `HardwareComposer` (HWC HAL) | Display composition | In-container HAL |
| `gralloc` HAL | Legacy buffer allocation | Deprecated/legacy |

Conclusion: real integration boundary is the container boundary. MAI Rust side
consumes only DMA-BUF fds delivered via the container bridge.

## 5. Approach D — Input Integration

Existing M2.1 path: `AndroidInputHandler` (uinput) + `WaylandInputHandler`
(Wayland seat/pointer, connection via `WAYLAND_DISPLAY`). For per-window input,
M3.3 must map input events to the correct Android app's surface/window without
introducing a second input system. Current runtime stores `input_route` per app.

## 6. Approach E — Lifecycle Integration

Required sequence per app:

```
launch → surface_create → first_frame → (resize)* → (pause) → (resume) → destroy → stop
```

MAI runtime already: launches via `am start`, creates audio stream via
`AndroidAudio`, creates window via `WindowBridge`, reserves graphics surface ID.

Missing/placeholder: real surface creation trigger from launch (needs Wayland
connection + DMA-BUF fd), real surface destruction wiring on stop, first-frame
handling.

## 7. Proposed M3.3 Architecture (after implementation)

```
Android App (container)
   │ AHardwareBuffer / BufferQueue
   ▼
Container boundary (lxc-attach / fd passing)  [NOT YET AVAILABLE IN WSL2]
   ▼
AndroidSurface (DMA-BUF fd, RAII)
   ▼
GraphicsBridge::create_wayland_surface_for_app ──► WaylandSurface (zwp_linux_dmabuf_v1)
   │  attach + damage + commit
   ▼
Wayland wl_surface (Hyprland) ──► presentation
   ▼
FrameData (buffer_handle, damage, timestamp, frame_number) ──► submit_frame
   ▼
SyncFd/SyncObj fence wait (GPU render → compositor scanout)
   ▼
Hyprland window (mai-window-bridge) ↔ GraphicsBridge surface
```

## 8. Phase 2 Conclusion and M3.3 Implementation Directive

The smallest coherent M3.3 foundation that can be implemented and verified
without hardware:

1. Remove `GraphicsBridge::wayland_surface_count` placeholder.
2. Add damage-before-commit frame submission.
3. Add surface cleanup on stop + destroy-all.
4. Replace runtime placeholder surface ID reservation with real counter.
5. Add Wayland display connection acquisition helper (real `Connection` usage,
   following `WaylandInputHandler` pattern) so a compositor connection can supply
   `wl_compositor` + `zwp_linux_dmabuf_v1` globals.

Items requiring hardware (Wayland compositor, Android container, DRM/GPU,
NVIDIA driver) remain documented as blockers, not faked.
