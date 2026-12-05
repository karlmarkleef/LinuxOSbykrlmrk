# MAI M3.6 — Phase 3: DMA-BUF Implementation

**Date:** 2026-11-20  
**Component:** `mai-graphics-bridge/src/wayland_surface.rs`, `android_dmabuf.rs`, `android_surface.rs`, `dmabuf.rs`, `drm.rs`, `backend.rs`  
**Environment:** WSL2 Arch Linux; live WSLg Weston (no `zwp_linux_dmabuf_v1`)

---

## 1. Status

| Capability | Status | Evidence |
|------------|--------|----------|
| `zwp_linux_dmabuf_v1` binding (v3 max) | **IMPLEMENTED** | `WaylandConnection::connect`; compiled + registry logic tested |
| Plane import via `zwp_linux_buffer_params_v1` | **IMPLEMENTED** | `WaylandSurface::new_dmabuf`, `submit_dmabuf` |
| `create_immed` buffer creation | **IMPLEMENTED** | same |
| fd lifetime / ownership | **IMPLEMENTED / UNIT TESTED** | fd ownership tests in `android_surface` |
| First-frame attach + commit | **IMPLEMENTED** | `GraphicsBridge::present_android_buffer` |
| `wl_buffer.release` tracking | **IMPLEMENTED** | per-buffer flag + retired list; only exercised without a compositor in unit tests |
| Live DMA-BUF import on a real compositor | **BLOCKED** | WSLg advertises no `zwp_linux_dmabuf_v1` (probe: 0 formats) |
| Real frame presentation / zero-copy verification | **BLOCKED** | requires the above |
| Multi-plane DMA-BUF | **NOT IMPLEMENTED** | only plane 0 |
| Explicit sync (`linux-drm-syncobj-v1`) | **NOT IMPLEMENTED** | implicit sync only |

---

## 2. Import Path

For every frame (`new_dmabuf` for the first frame, `submit_dmabuf` afterwards):

```text
AndroidSurface (borrowed, owns fd)
  │  dma_buf_fd()
  ▼
zwp_linux_dmabuf_v1.create_params(queue, state)
  │
  ├─ params.add(fd, plane=0, offset=0, stride,
  │              modifier_hi = (modifier >> 32),
  │              modifier_lo = (modifier & 0xFFFFFFFF))
  │
  ├─ params.create_immed(width, height, fourcc,
  │                      Flags::empty(), queue, per-buffer state)
  │
  ├─ params.destroy()
  └─ connection.flush()          ← required before the caller may close the fd
```

The first frame additionally performs `damage(full)` → `attach(buffer)` →
`commit()` → `flush()`. Later frames do the same with a fresh `wl_buffer`,
retire the previous buffer, and reap any buffer already released by the
compositor.

### 2.1 Why `flush()` is part of the import

`zwp_linux_buffer_params_v1.add` carries the DMA-BUF fd. The fd belongs to the
caller's `AndroidSurface` and is closed on its `Drop`. The fd must therefore
reach the compositor (be flushed) before `present_android_buffer` returns.
`new_dmabuf` flushes immediately and, on flush failure, destroys the `wl_buffer`
and `wl_surface` it just created before returning
`WaylandProtocolError("failed to flush DMA-BUF import: …")`.

### 2.2 Modifier encoding

`zwp_linux_buffer_params_v1.add` takes the 64-bit DRM modifier as two 32-bit
arguments (`modifier_hi`, `modifier_lo`). The implementation splits and
reassembles exactly:

```text
modifier_hi = (modifier >> 32) as u32
modifier_lo = (modifier & 0xFFFF_FFFF) as u32
```

`modifier_reconstruction_is_lossless` covers the round trip.

## 3. fd Ownership and Lifecycle

| Stage | Owner | Close semantics |
|-------|-------|-----------------|
| `recvmsg(MSG_CMSG_CLOEXEC)` | `ReceivedAndroidDmabuf.fd: OwnedFd` | closed on drop |
| `into_android_surface[_with_fd]` | `AndroidSurface` (raw fd) | closed exactly once by `Drop` |
| `present_android_buffer(&AndroidSurface)` | caller retains ownership | `WaylandSurface` never closes it |
| service path | `OwnedFd` moved into the service command | wrapped in `AndroidSurface` for the call; closed when the call returns |

- `AndroidSurface` and `WaylandSurface` are **not `Clone`**; there is exactly one
  fd owner.
- `AndroidSurface::drop` returns early for negative sentinel fds, logs real
  `close` failures, and is covered by `drop_closes_owned_dma_buf_fd` and
  `negative_fd_drop_is_a_no_op`.
- No code path fabricates fd `0`/`1`. `drm.rs`/`dmabuf.rs` return explicit errors
  when no DRM/GBM backend exists.

## 4. Validation Before Import

`AndroidSurface` is validated before any protocol request:

- fd must be open (`fcntl(F_GETFD)` succeeds) and non-negative;
- width/height non-zero;
- stride non-zero and ≥ width (bytes per pixel assumptions are format-checked);
- format must be a supported DRM fourcc.

`AndroidDmabufDescriptor::validate` performs the wire-level checks (dimensions,
stride) and `parse` additionally rejects bad magic, wrong version, wrong header
length, and unknown fourcc.

## 5. Buffer Release and Retirement

`wl_buffer` must not be destroyed while the compositor may still read its
backing storage.

- Each `wl_buffer` is created with a per-proxy `NoWaylandData::for_buffer` whose
  `buffer_release: Arc<AtomicBool>` is set by `Dispatch<WlBuffer>` on
  `wl_buffer::Event::Release`.
- On a new frame, the previous buffer is moved to `retired_buffers` with its
  flag; it is destroyed only after the flag is observed.
- `GraphicsBridge::present_android_buffer` calls `dispatch_pending()` before
  each frame, so queued release events update the flags.
- The retired list can grow if a compositor withholds release events; this is
  correct backpressure, not a leak, and is called out for production
  monitoring.

## 6. Teardown Order

`WaylandSurface::destroy_resources` (also used by `Drop`, guarded against double
destroy):

1. `wl_surface.destroy()` — the surface no longer references any buffer;
2. destroy the current `wl_buffer` (if any);
3. destroy all retired buffers;
4. `connection.flush()`.

Dropping a `wayland-client` 0.30 proxy does not send a destructor, so all
destructor requests are explicit.

## 7. Zero-Copy Claim — Precise Scope

The host-side import path does **not** copy pixels: the DMA-BUF fd is handed to
the compositor, which maps it through the GPU driver. That is the standard
`linux-dmabuf` zero-copy mechanism.

What is **not** claimed:

- No end-to-end zero-copy measurement was performed; no compositor imported a
  MAI buffer in this environment.
- The Android producer/agent path is not implemented (Phase 4), so the
  producer→host buffer flow is unverified.
- Explicit synchronization is absent; correctness relies on implicit DMA-BUF
  fencing and the producer not reusing a buffer before release.
- `gbm`/DRM allocation through `create_buffer` is only exercised in the
  existing `drm_gbm_test` integration test, which tolerates a missing backend;
  it is not evidence of a working render node here (`faux_driver`).

## 8. Tests

| Test | Proves |
|------|--------|
| `android_dmabuf::descriptor_roundtrip_is_lossless` | header encode/parse fidelity |
| `parser_rejects_wrong_magic_and_version` | versioned protocol rejects foreign data |
| `parser_rejects_bad_geometry_and_format` | zero size / bad stride / unknown fourcc rejected |
| `receives_single_fd_and_metadata` | one fd + metadata over Unix datagram |
| `datagram_without_fd_is_rejected` | no fd ⇒ error, never a synthetic fd |
| `empty_nonblocking_socket_returns_none` | no frame is not an error |
| `peer_credentials_report_the_expected_uid` | `SO_PEERCRED` works |
| `peer_uid_mismatch_is_rejected_before_receiving` | untrusted sender rejected, datagram preserved |
| `android_surface::drop_closes_owned_dma_buf_fd` | exactly one close |
| `negative_fd_drop_is_a_no_op` | sentinel fds never closed |
| `wayland_surface::validation_*` | geometry/fd validation |
| `metadata_is_copied_without_owning_the_fd` | no duplicate fd owner |
| `modifier_reconstruction_is_lossless` | 64-bit modifier split |

Result: `cargo test -p mai-graphics-bridge` → **45 unit + 5 integration passed**.

## 9. Blocked Items and Prerequisites

| Blocked item | Exact prerequisite |
|--------------|--------------------|
| Live DMA-BUF import | Compositor advertising `zwp_linux_dmabuf_v1` v3 with the frame's fourcc/modifier (Hyprland on a real DRM node) |
| Frame presentation | The above plus an `xdg_shell` role/window for the surface (not implemented) |
| Zero-copy / latency measurement | The above plus a producer with timestamped frames |
| NVIDIA DMA-BUF path | `/dev/dri/renderD128` driven by `nvidia-drm`, not `faux_driver` |
| Producer→host flow | In-container SCM_RIGHTS agent (Phase 4, not implemented) |

---

*Phase 3 result: host-side DMA-BUF import, ownership, release tracking and
teardown are implemented and unit tested; live import and zero-copy behavior
remain unvalidated because no reachable compositor exposes `linux-dmabuf`.*
