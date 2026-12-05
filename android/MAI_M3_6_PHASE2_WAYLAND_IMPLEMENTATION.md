# MAI M3.6 — Phase 2: Native Wayland Implementation

**Date:** 2026-11-20  
**Component:** `mai-graphics-bridge/src/wayland_connection.rs`, `wayland_surface.rs`, `examples/wayland_probe.rs`  
**Environment:** WSL2 Arch Linux; live WSLg Weston compositor (`wayland-0`)

---

## 1. Status

| Capability | Status | Evidence |
|------------|--------|----------|
| Connect via `WAYLAND_DISPLAY` / `WAYLAND_SOCKET` | **IMPLEMENTED / INTEGRATION TESTED** | Probe: `connected=true` |
| Registry roundtrip + global tracking | **IMPLEMENTED / INTEGRATION TESTED** | Probe: 21 globals |
| Bind `wl_compositor` | **IMPLEMENTED / INTEGRATION TESTED** | Probe: compositor v4 |
| Create/destroy `wl_surface` | **IMPLEMENTED / INTEGRATION TESTED** | Probe: `surface_create_destroy=ok` |
| Bind `zwp_linux_dmabuf_v1` | **IMPLEMENTED** | Code path compiled/tested where advertised |
| Live DMA-BUF format discovery | **IMPLEMENTED / BLOCKED** | WSLg advertises no linux-dmabuf |
| Attach/commit/flush DMA-BUF frame | **IMPLEMENTED / BLOCKED** | Requires linux-dmabuf compositor |
| Hyprland-specific validation | **NOT PERFORMED** | Hyprland absent |

---

## 2. Connection and Discovery

`WaylandConnection::connect()`:

1. `Connection::connect_to_env()` — never fabricates a socket.
2. Creates an `EventQueue<NoWaylandData>` and one `QueueHandle`.
3. Gets `wl_registry`, performs a blocking `roundtrip`.
4. Records every `Global`/`GlobalRemove` event into `GlobalList`.
5. Binds:
   - `wl_compositor` at `min(advertised, 4)` — v4 includes `damage_buffer`.
   - `zwp_linux_dmabuf_v1` at `min(advertised, 3)` — v3 includes modifiers.
6. Performs a second roundtrip to receive initial `format`/`modifier` events.
7. Stores bound proxies, the shared global list, and DMA-BUF formats.

Failure modes are explicit:

- `WaylandConnectionFailed` — no compositor/socket.
- `WaylandProtocolError` — registry roundtrip or capability roundtrip failed.

No connection is created when `WAYLAND_DISPLAY`/`WAYLAND_SOCKET` is unusable.

## 3. Capability Semantics

`WaylandCaps` now distinguishes three states:

| State | `detected` | Meaning |
|-------|-----------|---------|
| Unknown | `false` | No registry query has happened |
| Detected + supported | `true`, flag `true` | Interface advertised/bound |
| Detected + unsupported | `true`, flag `false` | Compositor explicitly lacks it |

Fields: `has_drm`, `has_linux_dmabuf`, `dmabuf_version`, `has_compositor`,
`compositor_version`, `has_shm`, `has_subcompositor`, `dmabuf_formats`.
Formats are `(fourcc, modifier)` pairs from real `format`/`modifier` events.
`DRM_FORMAT_MOD_INVALID` is preserved for implicit-modifier v1/v2 events.

`GraphicsBridge::wayland_capabilities()` returns `None` when no connection was
established. Callers must not interpret `None` as “unsupported”.

## 4. Surface Lifecycle

`WaylandSurface` owns:

- `WlSurface`
- current `WlBuffer` + its release flag
- retired `WlBuffer`s awaiting release
- copied metadata (surface id, size, format, stride, modifier)
- a cloned `Connection` for flushes

It deliberately has **no `Clone`** and **no fd ownership**.

Operations:

| Operation | Protocol requests |
|-----------|-------------------|
| `new_dmabuf` | `create_params` → `add(fd,…)` → `create_immed` → `params.destroy` → `flush` |
| `attach_buffer` (first frame) | `damage` (optional) → `attach` → `commit` → `flush` |
| `submit_dmabuf` (later frames) | `damage(full)` → `attach` → `commit` → `flush`; retire old buffer; reap released |
| `set_damage` | queues `damage` for next commit |
| `destroy` / `Drop` | `wl_surface.destroy` → current buffer destroy → retired buffers destroy → `flush` |

### Why the first frame needed a fix

The earlier path created and imported the first `wl_buffer` but never attached
or committed it. `present_android_buffer` now calls `attach_buffer()` on first
use, so frame 1 is actually displayed.

### Buffer release correctness

`wl_buffer` may only be destroyed after the compositor sends `wl_buffer.release`.
Each buffer is created with a dedicated `Arc<AtomicBool>` in its dispatch user
data. `Dispatch<WlBuffer>` sets the flag on `Release`. Replaced buffers are
moved to `retired_buffers` and destroyed only when the flag is set.
`present_android_buffer` calls `dispatch_pending()` before each frame so queued
release events are visible to the reaper.

This is a correctness fix, not a performance optimization; it prevents a
compositor from referencing freed backing storage.

## 5. Live WSLg Probe

File: `mai-graphics-bridge/examples/wayland_probe.rs`.

```text
PROBE_EXIT=0
connected=true
globals=21
global name=1 interface=wl_compositor version=4
global name=2 interface=wl_subcompositor version=1
...
global name=10 interface=wl_shm version=1
...
global name=14 interface=xdg_wm_base version=1
...
detected=true
has_compositor=true
compositor_version=4
has_linux_dmabuf=false
dmabuf_version=0
has_shm=true
has_subcompositor=true
dmabuf_format_count=0
surface_create_destroy=ok dispatched=0
```

Interpretation:

- Real connection, registry, binding, and surface creation are **validated**
  against WSLg’s Weston compositor.
- The compositor does not expose `zwp_linux_dmabuf_v1`; therefore the MAI
  DMA-BUF path cannot be exercised there.
- This is **not** Hyprland validation and **not** frame presentation evidence.

## 6. Tests

| Test | What it proves |
|------|----------------|
| `global_list_insert_find_and_remove` | global tracking, version lookup, update/remove |
| `modifier_reconstruction_is_lossless` | 64-bit modifier split/reassembly |
| `wayland_connection_state_is_consistent` | connect either fails explicitly or reports `detected=true` with matching compositor/dmabuf flags |
| `wayland_caps_from_globals_reports_detected_capabilities` | detected/supported state mapping |
| `wayland_caps_from_empty_globals_is_detected_but_unsupported` | detected-but-unsupported state |
| Wayland surface validation tests | negative fd, closed fd, zero dimensions, bad stride, format checks |
| `metadata_is_copied_without_owning_the_fd` | no second fd owner |
| `drop_closes_owned_dma_buf_fd` | fd closed exactly by owner |

`cargo test -p mai-graphics-bridge`: **45 unit + 5 integration passed**.

## 7. Limitations / Not Implemented

- `wl_drm` fallback: **NOT IMPLEMENTED** (explicit error).
- `xdg-shell` role and window placement: **NOT IMPLEMENTED** in this bridge.
- Frame callbacks and explicit sync fences: **NOT IMPLEMENTED**.
- Multi-plane DMA-BUF: only plane 0 is imported.
- Hyprland-specific behavior: **NOT PERFORMED**.
- Hardware frame presentation: **BLOCKED**.

---

*Phase 2 result: native Wayland discovery and surface lifecycle implemented and
integration-tested against WSLg Weston; DMA-BUF frame validation blocked by the
compositor’s missing `zwp_linux_dmabuf_v1`.*
