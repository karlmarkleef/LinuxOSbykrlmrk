# MAI M3.6 — Phase 6: Integration Report

**Date:** 2026-11-20  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`, workspace  
**Environment:** WSL2 Arch Linux; live WSLg Weston for discovery/lifecycle only

---

## 1. Status

| Integration | Status | Evidence |
|-------------|--------|----------|
| Runtime → graphics service → bridge | **IMPLEMENTED / UNIT TESTED** | `present_buffer_*` tests |
| Per-app reserved surface IDs | **IMPLEMENTED / UNIT TESTED** | mismatch rejection test |
| App stop → surface destruction | **IMPLEMENTED** | `stop_app` teardown path |
| Dedicated graphics thread (no `unsafe Send`) | **IMPLEMENTED / UNIT TESTED** | `spawn_graphics_service`, shutdown test |
| Wayland discovery wired into service | **IMPLEMENTED / INTEGRATION TESTED** | live probe + service startup |
| Capability snapshot API | **IMPLEMENTED** | `GraphicsServiceHandle::capabilities` |
| Metrics instrumentation | **IMPLEMENTED / UNIT TESTED** | failure counting in service test |
| Live Android frame → screen | **BLOCKED** | no agent, no `linux-dmabuf` |
| Full workspace regression | **PASS** | 124 tests / 28 suites |

---

## 2. Integration Architecture

```text
┌──────────────────────────────┐
│ mai-android-runtime          │
│  AndroidRuntime              │
│   • app lifecycle / AppId    │
│   • graphics surface IDs     │
│   • present_android_buffer   │
└──────────────┬───────────────┘
               │ GraphicsServiceHandle (Clone, Send)
               │ mpsc commands + oneshot replies
               ▼
┌──────────────────────────────┐
│ mai-graphics-bridge::service │
│  dedicated OS thread         │
│   • constructs GraphicsBridge│  (DRM/GBM backend is !Send)
│   • connects Wayland         │
│   • serializes presentation  │
│   • metrics                  │
└──────────────┬───────────────┘
               │ &AndroidSurface
               ▼
┌──────────────────────────────┐
│ GraphicsBridge               │
│  • wl_surface map            │
│  • present_android_buffer    │
└──────────────┬───────────────┘
               ▼
        WaylandSurface → wl_surface / wl_buffer → compositor
```

### 2.1 Why a dedicated thread

The DRM/GBM backend and the Wayland objects are not `Send`. The previous design
would have required `unsafe impl Send/Sync` to move an `Arc<GraphicsBridge>`
into the runtime, which is unsound. Instead:

- `spawn_graphics_service(config)` creates the bridge **inside** a new
  `mai-graphics` thread with a current-thread Tokio runtime;
- readiness is reported synchronously, so configuration errors surface at
  startup rather than on the first frame;
- the runtime holds only `GraphicsServiceHandle`, which is `Clone + Send`.

### 2.2 Command protocol

| Command | Reply | Effect |
|---------|-------|--------|
| `Present` | `Result<(), String>` | wraps `OwnedFd` in `AndroidSurface`, presents, counts success/failure |
| `DestroySurface` | `Result<(), String>` | destroys the app’s `WaylandSurface` |
| `HasSurface` | `bool` | teardown guard |
| `Capabilities` | `Option<WaylandCaps>` | live snapshot from the bridge |
| `Shutdown` | none | stops the service loop |

A channel capacity of 64 provides bounded backpressure. `Shutdown` uses
`try_send`, so shutdown never blocks.

## 3. Runtime API Changes

| Before (M3.5) | After (M3.6) | Reason |
|---------------|--------------|--------|
| `with_graphics_bridge(Arc<GraphicsBridge>)` | `with_graphics_service(GraphicsServiceHandle)` | soundness: bridge is thread-confined |
| `present_android_buffer(&AppId, &AndroidSurface)` | `present_android_buffer(&AppId, AndroidDmabufDescriptor, OwnedFd)` | explicit fd ownership; no borrowed raw fd across threads |
| — | `with_graphics_service`, `has_graphics_service` | lifecycle/introspection |
| `has_graphics_bridge()` | retained as an alias for service presence | compatibility |

These are source-compatible only for callers that did not construct a
`GraphicsBridge` directly. A repository-wide search shows no callers outside the
runtime and the bridge’s own tests, so the change is contained.

Error mapping:

| Condition | Runtime error |
|-----------|---------------|
| No service attached | `ResourceUnavailable("graphics service not attached")` |
| App unknown | `AppNotFound` |
| App has no reserved surface ID | `ResourceUnavailable` |
| Descriptor surface ID mismatch | `ConfigError` |
| Wayland/protocol failure | `ConfigError("Wayland DMA-BUF presentation failed: …")` |

No path returns success without a presented frame.

## 4. App Lifecycle Integration

- On launch, if graphics are enabled, the runtime reserves a monotonic
  `graphics_surface_id` before creating the app record.
- On every frame, the app’s reserved ID is looked up and checked against the
  descriptor’s `surface_id`.
- On stop, the runtime checks `has_surface` and calls `destroy_surface`, which
  sends `wl_surface.destroy` and buffer destructors, then flushes.
- The check avoids treating “no frame was ever presented” as an error.
- `with_graphics_enabled(true)` without a service still reserves IDs but
  presentation fails explicitly with `ResourceUnavailable`.

## 5. Files Changed (tracked diff)

```text
android/mai-android-runtime/src/lib.rs             | 235 +++++++-
android/mai-graphics-bridge/src/android_surface.rs |  80 ++-
android/mai-graphics-bridge/src/dmabuf.rs          |  63 +--
android/mai-graphics-bridge/src/drm.rs             |  19 +-
android/mai-graphics-bridge/src/graphics_capabilities.rs | 265 ++++++++-
android/mai-graphics-bridge/src/lib.rs             | 433 +++++++++++++--
android/mai-graphics-bridge/src/wayland_surface.rs | 598 ++++++++++++++++++---
7 files changed, 1493 insertions(+), 200 deletions(-)
```

New modules/files:

- `mai-graphics-bridge/src/wayland_connection.rs`
- `mai-graphics-bridge/src/android_dmabuf.rs`
- `mai-graphics-bridge/src/service.rs`
- `mai-graphics-bridge/examples/wayland_probe.rs`

## 6. Tests

| Suite | Result |
|-------|--------|
| `mai-graphics-bridge` unit | 45 passed |
| `mai-graphics-bridge` integration | 5 passed |
| `mai-android-runtime` unit | 11 passed |
| Workspace total | **124 passed, 0 failed, 28 suites** |
| Live WSLg probe | exit 0; 21 globals; surface create/destroy OK |

Key integration tests:

- `attaching_graphics_service_enables_graphics`
- `present_buffer_without_graphics_service_is_resource_unavailable`
- `present_buffer_rejects_mismatched_surface_id`
- `service_rejects_presentation_without_wayland` (failure counted, no fake success)
- `shutdown_stops_accepting_work`

## 7. Not Integrated

| Item | Status | Note |
|------|--------|------|
| Unix socket listener / agent accept loop | **NOT IMPLEMENTED** | receiver exists as a library function |
| `xdg_shell` role / window placement | **NOT IMPLEMENTED** | surfaces are roleless; window bridge integration is future work |
| Frame callbacks / presentation feedback | **NOT IMPLEMENTED** | no frame pacing |
| Explicit sync fences | **NOT IMPLEMENTED** | implicit sync only |
| Multi-plane buffers | **NOT IMPLEMENTED** | plane 0 only |
| Android `AHardwareBuffer` acquisition | **BLOCKED** | no Waydroid/agent |
| On-screen validation | **BLOCKED** | no `linux-dmabuf` compositor |

---

*Phase 6 result: runtime, service, and bridge are integrated with explicit fd
ownership and sound threading; all testable integration paths pass. Hardware
presentation and the Android agent boundary remain blocked.*
