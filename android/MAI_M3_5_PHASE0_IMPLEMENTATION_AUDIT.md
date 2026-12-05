# MAI M3.5 — Phase 0: Deep Implementation Audit

**Date:** 2026-11-19  
**Milestone:** M3.5 — Native Linux Hardware Presentation Validation  
**Phase:** 0 — Deep Implementation Audit  
**Component:** `mai-graphics-bridge`, `mai-window-bridge`, `mai-android-runtime`, MAI workspace  

---

## 1. Audit Scope

This phase audits the M3.3/M3.4 implementation that is supposed to provide the real
Android → DMA-BUF → MAI → Wayland → Hyprland presentation path, focusing on:

- `mai-graphics-bridge/src/wayland_connection.rs`
- `mai-graphics-bridge/src/wayland_surface.rs`
- `mai-graphics-bridge/src/lib.rs` (GraphicsBridge surface lifecycle)
- `mai-graphics-bridge/src/android_surface.rs`
- `mai-graphics-bridge/src/graphics_capabilities.rs`
- `mai-window-bridge` / `mai-android-runtime` integration points

Classification vocabulary (per MAI rules):

- **REAL IMPLEMENTATION** — real protocol / real hardware call path exists; runtime behaviour not yet executable here.
- **PARTIALLY IMPLEMENTED** — real pieces exist but a required link is missing or incomplete.
- **PLACEHOLDER** — explicitly stubbed / unimplemented / to-be-filled.
- **NOT IMPLEMENTED** — no code path exists.
- **NOT VERIFIED** — implemented but behaviour could not be verified in this environment.

## 2. WaylandConnection Audit

### 2.1 `WaylandConnection::new()` / `connect_to_env()`

**Finding:** REAL IMPLEMENTATION (attempted) / NOT VERIFIED (runtime).

- `WaylandConnection::new()` calls `wayland_client::Connection::connect_to_env()`.
- Connection stored in `Option<Connection>`; failure mapped to
  `GraphicsBridgeError::WaylandConnectionFailed` — explicit, honest error. ✅
- Success path holds a live connection. ✅

### 2.2 Retention & use by GraphicsBridge

**Finding:** PARTIALLY IMPLEMENTED (retention added, consumption not wired).

- Bridge gained `wayland_connection: Option<WaylandConnection>` field,
  `set_wayland_connection()`, `wayland_connection_connected()`. ✅
- However, `GraphicsBridge::create_wayland_surface_for_app` consumes
  `dmabuf_global` + `queue_handle` (set via `set_wayland_globals`) and does **not**
  read `wayland_connection`. ⚠ Disconnected code path.

### 2.3 Synchronization / event queue

**Finding:** NOT VERIFIED (no live connection to test).

- Bridge keeps a separate `queue_handle: Option<Arc<QueueHandle<NoWaylandData>>>`.
- `WaylandConnection` holds `Connection` (which owns its internal queue in the
  `wayland-client` 0.30 design); whether an event loop / dispatch is attached is
  **NOT** present in the bridge. ⚠ Event dispatch not implemented/verified.

### 2.4 Flush behaviour

**Finding:** NOT VERIFIED (no explicit `flush()` path observed in audited code).

- No explicit `connection.flush()` calls were found on the surface creation /
  submission path. ⚠ Whether `wayland-client` flushes automatically on
  attach/commit must be verified against the actual crate behaviour.

### 2.5 Protocol error handling

**Finding:** NOT IMPLEMENTED.

- No Wayland `Error` event handling / dispatch loop installed. ⚠

### 2.6 Connection teardown

**Finding:** PARTIALLY IMPLEMENTED.

- `WaylandConnection::detach(&mut self)` exists; bridge `Drop` does not detach
  explicitly (only clears running flag). ⚠

## 3. WaylandSurface Audit

### 3.1 `WaylandSurface::new_dmabuf`

**Finding:** REAL IMPLEMENTATION (protocol-level) / NOT VERIFIED (live run).

- Validates fd (`>= 0`), dimensions (> 0), format (`is_valid_drm_format`). ✅
- `dmabuf_global.create_params(...)` → `add(fd, plane_idx=0, offset=0, stride, modifier_hi/lo)` →
  `create_immed(width, height, format, Flags::empty(), queue_handle, NoWaylandData)` →
  `params.destroy()`. ✅ Real protocol calls.
- Buffer params + wl_buffer lifetime handling: ⚠ `params.destroy()` immediately after
  `create_immed` (create_immed is synchronous; likely valid, but should be verified).

### 3.2 `submit_frame` ordering

**Finding:** REAL IMPLEMENTATION (bug fixed in M3.3 Phase 3).

- Bridge sets damage **before** attach+commit. ✅ FIXED and unit-tested.

### 3.3 `destroy` / `destroy_all_wayland_surfaces`

**Finding:** PARTIALLY IMPLEMENTED — ⚠ **critical resource-handling concern.

- `destroy_wayland_surface_for_app` removes the entry from the map; teardown relies
  on `Drop`.
- ⚠ `WaylandSurface` implements `Drop` manually with **only** a `tracing::debug!`
  body and does **not** drop its fields (`surface`, `wl_buffer`, `android_surface`).
  In Rust, a manual `Drop` impl suppresses automatic field destructors. The comment
  claims proxy destruction happens automatically — this is only true via field drop.
  **Risk:** `wl_surface` / `wl_buffer` proxies and the `AndroidSurface` DMA-BUF fd may
  never be released. This must be corrected (explicit field drops / RAII) before
  hardware validation.

### 3.4 `new_drm` / `create_wayland_surface`

**Finding:** PLACEHOLDER.

- `WaylandSurface::new_drm` returns `ConfigError("wl_drm backend not yet implemented")`.
- `create_wayland_surface` accepts `Option<&ZwpLinuxDmabufV1>`; errors if absent. ✅
- wl_drm fallback intentionally deferred.

## 4. DMA-BUF Audit

### 4.1 FD ownership

**Finding:** PARTIALLY IMPLEMENTED / ⚠ design hazard.

- `AndroidSurface` holds `dma_buf_fd: RawFd` with `Drop` closing via `libc::close`. ✅
- But `AndroidSurface` derives `Clone` while owning a raw fd → ⚠ fd-ownership hazard
  via clone/drop semantics.

### 4.2 Buffer metadata

**Finding:** REAL IMPLEMENTATION (at wrapper level).

- Format/dimensions/stride/modifier/timestamp captured; `to_buffer_handle()` /
  `to_buffer_config()` map onto `BufferHandle`/`BufferConfig`. ✅

### 4.3 Plane handling

**Finding:** REAL IMPLEMENTATION (wrapper-level).

- Single-plane path via `planes: vec![PlaneInfo { fd, offset: 0, stride }]`. ✅

## 5. GraphicsBridge Audit

### 5.1 Same connection used for surface creation & submission?

**Finding:** PARTIALLY IMPLEMENTED (connection field present; creation path uses globals).

- Creation requires `set_wayland_globals`; submission uses stored surface map. ⚠
- `wayland_connection` not consumed by creation path.

### 5.2 Lifecycle

**Finding:** REAL IMPLEMENTATION.

- `create_wayland_surface_for_app`, `destroy_wayland_surface_for_app`,
  `destroy_all_wayland_surfaces`, `stop` teardown ✅; unit tests for unknown-surface
  error paths ✅.

### 5.3 Capability detection

**Finding:** PLACEHOLDER.

- `GraphicsCapabilitiesDetector::detect_wayland_caps` returns hardcoded
  `has_drm: false`, `has_linux_dmabuf: false`, `dmabuf_version: 0` with comments
  "Will be updated when a Wayland connection is established". ⚠ Explicit placeholder;
  must be replaced by real global discovery in M3.5 Phase 3.

## 6. Cross-Bridge / Runtime Integration Audit

**Finding:** PARTIALLY IMPLEMENTED.

- `mai-android-runtime` reserves a graphics surface ID
  (`next_graphics_surface_id: AtomicU64`) when `graphics_enabled`. ✅
- It creates windows via `WindowBridge::create_app_window` (Hyprland IPC socket
  `/run/hyprland/hyprland.sock` + surface control manager) — a **second**, parallel
  surface-management path distinct from `GraphicsBridge` Wayland surfaces. ⚠
- No code path yet ties Android runtime → `WaylandConnection` → `GraphicsBridge`
  → `wl_surface` for the real DMA-BUF pipeline.

## 7. Audit Conclusion

| Area | Classification |
|------|----------------|
| WaylandConnection acquisition | REAL (attempt) / NOT VERIFIED |
| WaylandConnection retention & use | PARTIALLY IMPLEMENTED (consumption gap) |
| WaylandSurface::new_dmabuf | REAL (protocol-level) / NOT VERIFIED |
| WaylandSurface teardown (Drop) | ⚠ PARTIALLY IMPLEMENTED — likely resource-release defect |
| submit_frame ordering | REAL (fixed, tested) |
| DMA-BUF ownership | PARTIALLY IMPLEMENTED (Clone hazard) |
| GraphicsBridge lifecycle | REAL (lifecycle tested) |
| Wayland capability detection | PLACEHOLDER |

**Critical audit findings requiring action before Phase 3/6:**

1. `WaylandSurface` manual `Drop` must explicitly release `wl_surface`, `wl_buffer`
   and `AndroidSurface` (fd close) — current manual Drop may suppress field drops.
2. Wayland connection must be the connection used for surface creation/submission;
   bridge must consume `wayland_connection` (or a single source of truth).
3. Event dispatch / error handling / flush on the Wayland path must be completed
   (M3.5 Phase 3).
4. Wayland capability detection must move from placeholders to real discovery.

## 8. Phase 0 Deliverable

`MAI_M3_5_PHASE0_IMPLEMENTATION_AUDIT.md` (this file).

## 9. Next Phase

Proceed to **Phase 1 — Native Linux Environment Audit**
(`MAI_M3_5_PHASE1_NATIVE_ENVIRONMENT_AUDIT.md`).
