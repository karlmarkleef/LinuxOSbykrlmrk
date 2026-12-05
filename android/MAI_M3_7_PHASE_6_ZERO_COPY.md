# MAI M3.7 Phase 6 — Zero-Copy Validation

**Status:** PARTIALLY IMPLEMENTED — BLOCKED BY ENVIRONMENT  
**Date:** 2026-11-20  
**Classification:** BLOCKED BY ENVIRONMENT

## 1. Objective

Prove zero-copy end-to-end, level by level:
1. No FD copy (fd passed by reference via `SCM_RIGHTS`)
2. No pixel copy at host bridge (DMA-BUF fd passed by ownership)
3. DMA-BUF shared between components (same fd, same pages)
4. Compositor imports buffer directly (no upload/copy)
5. Full rendering pipeline with or without GPU copy (documented)

`SCM_RIGHTS` alone is NOT zero-copy. End-to-end zero-copy requires proof at every level.

## 2. Zero-Copy Analysis by Level

### Level 1: FD transfer (no fd copy)

**Implementation:** `SCM_RIGHTS` over Unix domain socket. The kernel passes a reference to the same open file description; the recipient gets a new fd number referring to the same underlying DMA-BUF fd.

**Status:** IMPLEMENTED, UNIT TESTED
- `android_dmabuf.rs::recv_android_dmabuf_checked()` receives exactly one fd via `SCM_RIGHTS`
- `OwnedFd` wraps the received fd; ownership transferred, never duplicated
- Agent side (planned): `dup()` the DMA-BUF fd from `native_handle_t`, send the duplicate

**Evidence:** Unit tests verify `received.fd.as_raw_fd() != pipe_read` (distinct descriptor, same underlying file description).

### Level 2: No pixel copy at host bridge

**Implementation:** `AndroidSurface` owns the DMA-BUF fd; `WaylandSurface` borrows it (metadata only, no fd ownership). The fd is passed to `zwp_linux_buffer_params_v1::add()` which imports the DMA-BUF into the compositor without copying pixels.

**Status:** IMPLEMENTED, not live-tested
- `WaylandSurface` does NOT store the fd; only metadata (width, height, format, stride, modifier)
- `AndroidSurface::Drop` closes the fd after the compositor releases the buffer
- `WaylandSurface::submit_dmabuf()` retires old buffers until `wl_buffer.release` before allowing fd close

**Blocker:** Cannot verify no pixel copy occurs inside the compositor without a real compositor with DMA-BUF support.

### Level 3: DMA-BUF shared between components

**Implementation:** Same fd number (after `SCM_RIGHTS` transfer) refers to the same DMA-BUF object. Agent, listener, GraphicsService, and compositor all reference the same backing pages.

**Status:** DESIGNED, not hardware-tested
- `OwnedFd` ensures single ownership at each hop
- `SCM_RIGHTS` transfers the fd reference, not a copy of the buffer contents

**Blocker:** Requires real DMA-BUF fd from Android agent.

### Level 4: Compositor imports buffer directly

**Implementation:** `zwp_linux_buffer_params_v1::add(fd, ...)` + `create_immed()` imports the DMA-BUF into the compositor. The compositor creates a `wl_buffer` backed by the DMA-BUF pages.

**Status:** IMPLEMENTED, BLOCKED BY ENVIRONMENT
- `WaylandSurface::new_dmabuf()` calls `params.add(android_surface.dma_buf_fd(), ...)` then `create_immed()`
- Requires `zwp_linux_dmabuf_v1` which WSLg Weston does not advertise

**Blocker:** No compositor with `zwp_linux_dmabuf_v1` available.

### Level 5: Full pipeline GPU copy status

**Status:** UNKNOWN — blocked by environment
- Cannot determine if compositor/GPU driver copies internally without hardware
- NVIDIA `nvidia-drm` may or may not do zero-copy import depending on modifier

## 3. What Can Be Claimed

| Claim | Basis | Status |
|-------|-------|--------|
| FD is not copied between agent and host | `SCM_RIGHTS` passes fd reference | DESIGNED (agent not built) |
| Host bridge does not copy pixels | `AndroidSurface` owns fd, `WaylandSurface` borrows metadata only | CODE REVIEWED |
| DMA-BUF fd shared end-to-end | Single `OwnedFd` chain via `SCM_RIGHTS` | DESIGNED |
| Compositor imports without pixel upload | `zwp_linux_buffer_params_v1::add()` | NOT VERIFIED (no compositor DMA-BUF) |
| End-to-end zero-copy | Requires all levels above | **NOT CLAIMED** |

## 4. Files

No new source files. All zero-copy-relevant code in:
- `android/mai-graphics-bridge/src/android_dmabuf.rs` (SCM_RIGHTS recv)
- `android/mai-graphics-bridge/src/android_surface.rs` (fd ownership)
- `android/mai-graphics-bridge/src/wayland_surface.rs` (fd borrowing, metadata only)
- `android/mai-graphics-bridge/src/service.rs` (OwnedFd handoff)

## 5. Blockers

- No real DMA-BUF fd from Android agent
- No compositor with `zwp_linux_dmabuf_v1`
- No NVIDIA GPU to verify modifier-specific zero-copy

## 6. Next Steps

When hardware available:
1. Instrument DMA-BUF fd identity (compare `stat` inode across agent/host/compositor)
2. Verify compositor `zwp_linux_dmabuf_v1` import succeeds
3. Check GPU driver for implicit copy behavior
4. Issue classification: zero-copy claim only with evidence at all 5 levels
