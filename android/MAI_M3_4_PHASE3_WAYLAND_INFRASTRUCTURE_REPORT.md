# MAI M3.4 — Phase 3: Wayland Connection Infrastructure Report

**Date:** 2026-11-19  
M**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 3 — Wayland Connection Infrastructure  
**Component:** `mai-graphics-bridge`

---

## 1. Objective

Implement (or, if not appropriate, investigate) a real Wayland connection
acquisition helper in `mai-graphics-bridge` that can later supply a live
connection to `GraphicsBridge` for `wl_surface` creation and `zwp_linux_dmabuf_v1`
buffer import.

## 2. Implemented in Phase 3

| Change | File | Detail |
|--------|------|--------|
| New module | `mai-graphics-bridge/src/wayland_connection.rs` | `WaylandConnection` holding `Option<wayland_client::Connection>`; `new()` → real `Connection::connect_to_env()`, explicit `GraphicsBridgeError::WaylandConnectionFailed` on failure; `is_connected`, `connection`, `detach`; `Default` |
| Error variant | `mai-graphics-bridge/src/lib.rs` | `WaylandConnectionFailed(String)` added to `GraphicsBridgeError` |
| Bridge field | `mai-graphics-bridge/src/lib.rs` | `wayland_connection: Option<WaylandConnection>` added to `GraphicsBridge`; initialized `None` in `new()` and `with_backend()` |
| Bridge API | `mai-graphics-bridge/src/lib.rs` | `set_wayland_connection(&mut self, WaylandConnection)`, `wayland_connection_connected(&self) -> bool` |

## 3. Investigation Findings (wayland-client 0.30)

- `wayland_client::Connection::connect_to_env()` exists and is the environment-based
  entry point (mirrors `WaylandInputHandler` pattern in `mai-input-bridge`).
- Generated API provides `wl_registry` (`get_registry`, `Global { name, interface, version }`,
  `GlobalRemove`), `wl_compositor` (`create_surface`), and `zwp_linux_dmabuf_v1`
  bindings via `wayland-protocols` (features `unstable`, `client` already enabled).
- Global discovery + bind + `create_surface` + `zwp_linux_buffer_params_v1.create_immed`
  flow is therefore API-feasible; not yet implemented in Phase 3 (deferred until a live
  compositor connection exists).

## 4. Phase 3 Status

- **Wayland connection acquisition:** IMPLEMENTED (real, honest failure).
- **Global enumeration / bind / surface creation:** NOT IMPLEMENTED in Phase 3 (blocked
  by absence of a live Wayland compositor; requires live server interaction).

## 5. Phase 3 Verification

```
cargo test -p mai-graphics-bridge  → 19 unit + 5 integration: ALL PASS
cargo clippy -p mai-graphics-bridge --all-targets → 0 errors
cargo fmt -p mai-graphics-bridge -- --check → CLEAN
```

## 6. Phase 3 Conclusion

Phase 3 complete per its deliverables. Remaining Wayland work (global bind, surface
creation, frame commit) requires an actual running compositor and is scheduled for the
native-hardware validation phase.

## 7. Next Phase

Proceed to **Phase 4 — Android DMA-BUF Acquisition** (`MAI_M3_4_PHASE4_ANDROID_DMABUF_ACQUISITION.md`).
