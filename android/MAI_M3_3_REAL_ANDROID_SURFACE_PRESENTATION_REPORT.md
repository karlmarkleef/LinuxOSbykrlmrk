# MAI M3.3 — Real Android Surface Presentation Report

**Date:** 2026-11-19  
**Milestone:** M3.3 — Real Android Surface Presentation  
**Component:** `mai-graphics-bridge`, `mai-window-bridge`, `mai-android-runtime`, MAI workspace  
**Environment:** WSL2 Arch Linux (MarkLinuxArchBuild), Rust 1.99.1

## 1. Executive Status

| Status | Value |
|--------|-------|
| ARCHITECTURE ANALYZED | ✅ COMPLETED (Phase 1 + Phase 2) |
| IMPLEMENTED | ✅ COMPLETED (Phase 3 — real surface count, frame ordering, cleanup, ID reservation) |
| BUILD VERIFIED | ✅ COMPLETED |
| UNIT TEST VERIFIED | ✅ COMPLETED |
| INTEGRATION VERIFIED | ✅ COMPLETED |
| HARDWARE VALIDATED | ❌ NOT PERFORMED |

**Overall milestone status: PARTIALLY IMPLEMENTED.**

The real Android → Linux graphics presentation path is implemented at the code
level (DMA-BUF → Wayland surface → frame submission → fence), but end-to-end
hardware presentation (real Android app displaying live content in a real
Hyprland window) has not been performed. Hardware validation is pending on
native Linux.

## 2. Original Architecture (Before M3.3 Phase 3)

### 2.1 Existing components

- `mai-graphics-bridge`:
  - `backend::DrmGbmBackend` (M1.1 real DRM/GBM), `drm::DrmManager`,
    `dmabuf::DmabufManager` with `set_backend()` (M3.2)
  - `buffer_sync::{SyncFd, SyncObj, FenceValue}` (M3.2)
  - `graphics_capabilities::GraphicsCapabilitiesDetector` (M3.2)
  - `wayland_surface::{WaylandSurface, create_wayland_surface}` (M3.2/M3.3 real DMA-BUF)
  - `android_surface::AndroidSurface` (M3.2 real DMA-BUF fd wrapper)
  - `GraphicsBridge` with buffer/DMA-BUF/EGL/GLES/Vulkan APIs and M3.3 surface
    lifecycle methods (`create_wayland_surface_for_app`, `destroy_wayland_surface_for_app`,
    `attach_buffer_to_surface`, `set_surface_damage`, `submit_frame`)
- `mai-window-bridge`: `WindowBridge`, `WindowManager`, `HyprlandIPC`,
  `SurfaceControlManager`, `SurfaceSyncManager` (M2)
- `mai-android-runtime`: `AndroidRuntime`, `AppProcessInfo` with
  `graphics_surface_id`, `graphics_enabled` flag (M3.x)

### 2.2 Original gaps confirmed during Phase 1 inspection

1. `GraphicsBridge::wayland_surface_count()` returned a hardcoded `0`
   (placeholder).
2. `GraphicsBridge::submit_frame()` applied the damage region **after**
   attaching + committing the buffer, which is ineffective for the frame being
   presented (Wayland protocol ordering).
3. `GraphicsBridge::stop()` did not tear down managed Wayland surfaces.
4. `AndroidRuntime::launch_app_inner()` reserved a hardcoded graphics surface
   ID (`Some(1)`).

## 3. Architecture After Implementation (M3.3 Phase 3)

### 3.1 Fixed components

| Component | Change | Status |
|-----------|--------|--------|
| `GraphicsBridge::wayland_surface_count` | Placeholder `0` → real async map-length read | FIXED |
| `GraphicsBridge::submit_frame` | Damage set before attach/commit | FIXED (real bug) |
| `GraphicsBridge::stop` | Now destroys all managed Wayland surfaces via `destroy_all_wayland_surfaces` | FIXED |
| `GraphicsBridge::destroy_all_wayland_surfaces` | Added | NEW |
| `AndroidRuntime` | Replaced hardcoded `Some(1)` graphics surface reservation with monotonic `AtomicU64` counter | FIXED |

### 3.2 Resulting presentation path

```
Android App (container)
   │  AHardwareBuffer / BufferQueue frames
   ▼
AndroidSurface (DMA-BUF fd; RAII close on Drop)
   ▼
GraphicsBridge::create_wayland_surface_for_app(surface_id, &AndroidSurface, wl_surface)
   │  requires set_wayland_globals(dmabuf_global, queue_handle) + real wl_surface
   ▼
WaylandSurface::new_dmabuf (zwp_linux_dmabuf_v1 / zwp_linux_buffer_params_v1)
   ▼
submit_frame(surface_id, FrameData)
   │  set damage (before commit) → attach_buffer → commit
   ▼
wl_surface (Hyprland) ──► presentation / scanout
   ▼
SyncFd / SyncObj fence wait (render → compositor)
```

## 4. Files Created (M3.3 Phase 3)

| File | Purpose |
|------|---------|
| `android/MAI_M3_3_PHASE1_ARCHITECTURE_MAP.md` | Phase 1 dependency/architecture map |
| `android/MAI_M3_3_PHASE2_TECHNICAL_ARCHITECTURE.md` | Phase 2 technical architecture analysis |
| `android/MAI_M3_3_REAL_ANDROID_SURFACE_PRESENTATION_REPORT.md` | This report |
| `android/logs/surface/MAI_M3_3_SURFACE_PRESENTATION_LOG.md` | Phase 3 build/test log |

Mirrored to `/home/workspace/android/` where the established convention applies
(`/home/workspace/android/MAI_M3_3_*.md`, `/home/workspace/android/logs/surface/`).

## 5. Files Modified (M3.3 Phase 3)

| File | Change |
|------|--------|
| `android/mai-graphics-bridge/src/lib.rs` | Real `wayland_surface_count()`; added `destroy_all_wayland_surfaces()`; `stop()` now tears down surfaces; `submit_frame()` damage-before-commit ordering fix; added 3 unit tests |
| `android/mai-android-runtime/src/lib.rs` | Real monotonic graphics surface ID reservation (`AtomicU64`), replacing hardcoded `Some(1)` |

## 6. New Dependencies

**None.** Phase 3 introduced no new crates; it reuses existing workspace
dependencies (`wayland-client`, `wayland-protocols`, `gbm`, `drm`, `drm-fourcc`,
`smithay-client-toolkit`, `tokio`, `tracing`).

## 7. Graphics Transport Approach

- **Primary:** Android `AHardwareBuffer` → DMA-BUF fd → `AndroidSurface` →
  `WaylandSurface` via `zwp_linux_dmabuf_v1` / `zwp_linux_buffer_params_v1`
  (`create_immed`) → `wl_surface.attach/commit` → Hyprland compositor scanout.
- **Zero-copy:** valid when no format conversion/modifier mismatch occurs; not
  universally guaranteed (documented). No fake zero-copy implemented.
- **Fallback:** DRM path / EGL / GLES / Vulkan / VirGL remain stub-level (documented
  as future work; M3.2 non-goal scope).

## 8. Buffer Ownership and Synchronization

- `AndroidSurface.dma_buf_fd` (RawFd) — RAII close on Drop ✔
- `WaylandSurface` holds `WlSurface` + `WlBuffer` + optional `AndroidSurface` — RAII ✔
- `SyncFd` (`OwnedFd`, poll-based) and `SyncObj` (DRM syncobj ioctls) — RAII / per-driver semantics ✔
- Frame fences: `FrameData.buffer_handle` carries buffer + fence semantics via
  `BufferHandle`; presentation waits via sync primitives.

## 9. Lifecycle Integration

- Launch: `AndroidRuntime::launch_app_inner` reserves graphics surface ID
  (real monotonic counter), creates audio route, window, etc.
- First frame / resize / destroy: `GraphicsBridge::submit_frame`, damage,
  `destroy_wayland_surface_for_app`, `stop` cleanup.
- Pause/resume: surface rendering gating via damage/visibility (via window
  bridge) — existing M2 window surface sync retained.

## 10. Input Integration

Existing M2.1 path retained: `AndroidInputHandler` (uinput) and
`WaylandInputHandler` (Wayland seat). No second input system introduced. Per-app
input routing via `AppProcessInfo::input_route` remains.

## 11. Tests Performed (Phase 4)

### Build verification

| Command | Result |
|---------|--------|
| `cargo check -p mai-graphics-bridge -p mai-android-runtime` | PASS (0 errors) |
| `cargo check --workspace` | PASS (0 errors) |
| `cargo clippy -p mai-graphics-bridge -p mai-android-runtime --all-targets` | PASS (0 errors) |
| `cargo fmt -p mai-graphics-bridge -p mai-android-runtime -- --check` | CLEAN |

### Test suites

| Suite | Result |
|-------|--------|
| `cargo test -p mai-graphics-bridge` | **18 unit + 5 integration: ALL PASS** (3 new M3.3 tests) |
| `cargo test -p mai-android-runtime` | **8: ALL PASS** |
| `cargo test --workspace` | **ALL SUITES PASS, 0 FAILED** |

### New M3.3 tests added

| Test | Verifies | Result |
|------|----------|--------|
| `wayland_surface_count_starts_at_zero_for_fresh_bridge` | Real surface count on fresh bridge | PASS |
| `destroy_unknown_wayland_surface_returns_error` | Error handling for unknown surface | PASS |
| `submit_frame_unknown_surface_returns_error` | Error handling for unknown surface in frame submission | PASS |

## 12. Tests Skipped and Reasons

| Test / Scenario | Reason for skip |
|-----------------|-----------------|
| Wayland surface creation with real compositor (`zwp_linux_dmabuf_v1` runtime bind) | No Wayland compositor in WSL2 |
| DMA-BUF import/export with real GBM buffers | No real GPU/DMA-BUF in virtualized WSL2 |
| DRM syncobj create/wait/signal on real hardware | Virtualized DRM; no hardware validation possible in WSL2 |
| Android surface → Wayland window end-to-end | No Android container in WSL2 |
| End-to-end Android app live display in Hyprland | Requires native Linux + Hyprland + Android container |

**No skipped test was reported as passed.**

## 13. Known Limitations

1. Wayland compositor integration not runtime-tested (no Hyprland in WSL2).
2. Android container boundary (fd passing) not available in WSL2.
3. `GraphicsBridge` still contains `!Send` GBM-backed managers; runtime uses a
   `graphics_enabled` flag rather than holding the bridge directly.
4. EGL/GLES/Vulkan/Virgl context creation remain stub-level.
5. Wayland capability detection returns placeholders until a real Wayland
   connection is established.

See `MAI_M3_3_LIMITATIONS.md` and `MAI_M3_2_GRAPHICS_BACKEND_REPORT.md`.

## 14. Hardware Validation Status

**HARDWARE VALIDATION: NOT PERFORMED.**

WSL2 virtualized environment lacks: Wayland compositor (Hyprland), Android
container (Waydroid/LXC), PipeWire daemon, real NVIDIA GPU path. Targeted
hardware: NVIDIA RTX 2060 Super 8GB (native Linux + Wayland + Android container).

## 15. Recommended Next Milestone

**M3.4 — Native Linux End-to-End Surface Presentation Validation:**

1. Deploy on native Linux with NVIDIA RTX 2060 Super.
2. Run Hyprland compositor with `zwp_linux_dmabuf_v1` support.
3. Run Waydroid/LXC Android container with debuggable build.
4. Acquire real DMA-BUF fd from Android via container boundary.
5. Perform live Android app → Hyprland window presentation validation.

Alternative: continue M3.x infrastructure work (Wayland connection acquisition
helper, EGL/Vulkan context creation) while deferring hardware validation.
