# MAI M3.6 — Phase 1: Root-Cause Fixes

**Date:** 2026-11-20  
**Milestone:** M3.6 — Root-Cause Fix, Native Wayland/DMA-BUF Integration & Hardware Validation  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`  
**Environment:** WSL2 Arch Linux (`6.18.54.1-microsoft-standard-WSL2`), Rust 1.99.1

---

## 1. Status

| Item | Status |
|------|--------|
| M3.5 findings re-verified against current source | **COMPLETED** |
| Incorrect M3.5 claim corrected | **COMPLETED** |
| Resource-ownership defects fixed | **IMPLEMENTED / UNIT TESTED** |
| Missing protocol teardown fixed | **IMPLEMENTED / INTEGRATION TESTED (connection + surface lifecycle)** |
| Fake capabilities/buffer fds removed | **IMPLEMENTED / UNIT TESTED** |
| DMA-BUF frame presentation on real compositor | **BLOCKED — no `zwp_linux_dmabuf_v1` in WSLg** |

---

## 2. Re-verification of M3.5 Findings

### 2.1 M3.5 was wrong about `Drop`

M3.5 claimed that a manual `Drop for WaylandSurface` suppresses automatic field drops, so the raw fd owner and proxies would leak. That is not how Rust works: implementing `Drop` for a struct still drops all fields after `drop` returns.

The real defect was different and is confirmed:

- `wayland_client` 0.30.2 generated proxies (`WlSurface`, `WlBuffer`, …) do **not** implement `Drop`.
- Dropping a proxy only removes the client-side handle; it does **not** send `wl_surface.destroy` / `wl_buffer.destroy`.
- A manual `Drop` that only logged therefore leaked protocol objects on the compositor.

**Resolution:** explicit destructor requests and a flush are now sent in `WaylandSurface::destroy_resources` and `WaylandConnection::drop`. The false claim is corrected in `MAI_M3_6_PHASE0_BASELINE_AUDIT.md`.

### 2.2 Confirmed defects and fixes

| ID | Verified defect | Fix | Evidence |
|----|-----------------|-----|----------|
| RC-1 | `AndroidSurface` and `WaylandSurface` were `Clone` while owning/borrowing a raw DMA-BUF fd | Removed both `Clone` impls; `WaylandSurface` stores copied metadata only and never owns the fd | `cargo test -p mai-graphics-bridge` (45 unit tests) |
| RC-2 | `AndroidSurface::drop` called `close(-1)` for sentinel/dummy surfaces | `Drop` returns early for `fd < 0`, logs real close failures, closes a real owned fd exactly once | `drop_closes_owned_dma_buf_fd`, `negative_fd_drop_is_a_no_op` |
| RC-3 | Bridge cloned surfaces out of the map for attach/damage | Operations borrow under the lock; no clone-out-of-map | `attach_buffer_to_surface`, `set_surface_damage` |
| RC-4 | `WaylandConnection` was stored but never used for surface creation; no registry/binding/roundtrip | Real registry roundtrip, bind `wl_compositor` v4, bind `zwp_linux_dmabuf_v1` v3, expose globals/formats, create surfaces from the live connection | WSLg probe: 21 globals, compositor v4, surface create/destroy OK |
| RC-5 | Wayland capability detection was hardcoded to `false`/`0` with no unknown state | `WaylandCaps.detected` distinguishes unknown from detected-but-unsupported; formats come from real `linux-dmabuf` events | `graphics_capabilities` tests |
| RC-6 | DRM `GET_CAP` ignored the capability selector and used a wrong ioctl number; driver name was hardcoded `"unknown"` | Correct `struct drm_get_cap` + `0xc010641c`; real `DRM_IOCTL_VERSION` query; `DrmCaps::driver_is_nvidia` | `drm_caps_detects_nvidia_driver_name`; WSL reports `faux_driver` honestly |
| RC-7 | `drm.rs` / `dmabuf.rs` fabricated fd `0` / `1` when no backend existed | All allocation/import/export paths now return explicit errors; no fake descriptors | `cargo test`; code review |
| RC-8 | Commits and DMA-BUF imports were not flushed; first frame was imported but never attached/committed | `new_dmabuf` flushes fd-bearing requests; first `present_android_buffer` attaches + commits; every commit flushes | `wayland_surface::new_dmabuf`, `GraphicsBridge::present_android_buffer` |
| RC-9 | Replaced `wl_buffer`s were destroyed immediately, before `wl_buffer.release` | Per-buffer release flags, retired-buffer list, reaping only after release, pump of queued events before each frame | `NoWaylandData::for_buffer`, `WaylandSurface::reap_released_buffers` |
| RC-10 | Surface teardown destroyed the buffer before the surface | Destroy `wl_surface` first, then all owned buffers, then flush | `WaylandSurface::destroy_resources` |

---

## 3. Ownership Model After Fixes

```text
ReceivedAndroidDmabuf (OwnedFd)
        │ into_android_surface[_with_fd]
        ▼
AndroidSurface  ── owns exactly one DMA-BUF fd, closes on Drop
        │ borrowed &AndroidSurface
        ▼
WaylandSurface  ── owns WlSurface, current WlBuffer, retired WlBuffers
                    no fd ownership, no Clone
```

- The fd stays open until `zwp_linux_buffer_params_v1.add`/`create_immed`
  requests have been flushed (`new_dmabuf`).
- `WaylandSurface` never closes the fd.
- Current and retired buffers are destroyed explicitly after the surface no
  longer references them; retired buffers wait for `wl_buffer.release`.

## 4. Error-Handling Changes

- New `GraphicsBridgeError::WaylandProtocolError`.
- `ConfigError` remains for invalid local state (unknown surface, missing global).
- `WaylandConnectionFailed` remains for connection acquisition failure.
- `DmabufImportFailed` covers invalid/stale fds, bad geometry/stride, bad
  datagrams, peer-UID mismatch.
- No error path returns a synthetic success or fake fd.

## 5. Verification Performed

| Check | Result | Label |
|-------|--------|-------|
| `cargo test -p mai-graphics-bridge` | 45 unit + 5 integration passed | **UNIT TESTED / INTEGRATION TESTED** |
| `cargo test -p mai-android-runtime` | 11 passed | **UNIT TESTED** |
| Live registry/bind/surface probe against WSLg Weston | 21 globals, compositor v4, create/destroy OK | **INTEGRATION TESTED** |
| Linux-dmabuf buffer import/presentation | compositor advertises no `zwp_linux_dmabuf_v1` | **BLOCKED** |
| Real Android fd acquisition | no Waydroid/agent in environment | **BLOCKED** |
| Hyprland/NVIDIA hardware path | not available (WSL2, `faux_driver`) | **NOT PERFORMED** |

## 6. Residual Limitations

- No `wl_drm` fallback (explicitly returns an error).
- No `xdg-shell` role/window placement in the bridge; surfaces are roleless and
  suitable for integration with the window bridge, but full window semantics
  remain future work.
- Frame callbacks and explicit sync fences are not wired into presentation.
- The Android-side SCM_RIGHTS agent is not part of this repository; live
  Waydroid acquisition remains blocked.
- `wl_buffer.release` is pumped once per presented frame. A compositor that
  delays releases longer than the in-flight frame window will grow the retired
  list until release; this is correct but should be monitored in production.

---

*Phase 1 result: defects fixed in source and covered by unit/integration tests.
Hardware validation remains blocked.*
