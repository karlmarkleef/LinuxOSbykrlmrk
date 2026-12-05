# MAI M3.7 Final Report

**Status:** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Date:** 2026-11-20  
**Baseline:** MAI M3.6 — PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Executive Summary

M3.7 implements the host-side Android DMA-BUF acquisition listener and fixes several M3.6 defects. The Android agent, live compositor DMA-BUF import, NVIDIA DMA-BUF, first real Android frame, zero-copy proof, and hardware performance remain blocked by environment (no Android container, no Hyprland, no NVIDIA GPU, WSLg Weston lacks `zwp_linux_dmabuf_v1`).

No M3.6 code was deleted or replaced with mocks. All M3.6 tests remain green.

## 2. Regression Results

| Check | Result |
|-------|--------|
| `cargo test --workspace` | All passed, 0 failed |
| `cargo check --workspace --all-targets` | exit 0 |
| `cargo clippy --workspace --all-targets` | exit 0, 0 errors |
| `cargo fmt --all -- --check` | exit 0 (22 pre-existing diff hunks unchanged) |

## 3. What Was Implemented

### 3.1 Host Socket Listener (`android_listener.rs`) — NEW

- Real `SOCK_SEQPACKET` Unix-domain socket bind/listen/accept
- `SO_PEERCRED` UID (and optional GID) sender verification
- Bounded idle timeouts and reconnect support
- Descriptor routing to `GraphicsService` via dedicated dispatcher thread
- No rendering-thread blocking, no fd leaks, no deadlocks
- Graceful shutdown (socket file removed on `Drop`)
- Acquisition success/failure metrics (`AndroidListenerMetrics`)
- 8 unit tests, all passing (synthetic fds only)

### 3.2 DMA-BUF Recv Hardening (`android_dmabuf.rs`)

- `AndroidDmabufReceive` enum distinguishing `Frame` / `Idle` / `PeerClosed`
- `_checked` recv variants preserving the idle-vs-closed distinction
- Exact 48-byte header length enforcement
- Zero-length datagram rejection
- Multiple-fd rejection (exactly one fd required)
- Every fd wrapped in `OwnedFd` on all paths (no leaks)
- 5 new tests, all passing

### 3.3 Stride Validation (`android_dmabuf.rs`, `wayland_surface.rs`)

- Added `DrmFormat::bytes_per_pixel()`
- Linear-buffer minimum stride check: `stride >= width * bytes_per_pixel`
- Tiled/compressed modifiers exempt from linear minimum
- 2 new tests, all passing

### 3.4 Wayland Surface Flush-Failure Cleanup (`wayland_surface.rs`)

- `submit_dmabuf()` destroys `wl_buffer` on flush failure before returning error
- No protocol object leak on flush failure

### 3.5 Wayland Connection Teardown (`wayland_connection.rs`)

- Corrected `Drop`: only `zwp_linux_dmabuf_v1` has a destructor request; `wl_compositor` and `wl_registry` do not

### 3.6 Graphics Service Metrics (`service.rs`)

- Added `frames_received`, `frames_rejected`, `total_queue_ns`, `max_queue_ns`, `last_present_ns`
- Queue wait time tracked from command enqueue to dequeue

## 4. What Is NOT Implemented (blocked by environment)

| Feature | Classification | Blocker |
|---------|---------------|---------|
| Android agent (C++/NDK) | NOT IMPLEMENTED | No Android container, NDK not system-installed |
| Socket listener integration test | UNIT TESTED only | No real Android agent to connect |
| Live DMA-BUF import | BLOCKED BY ENVIRONMENT | WSLg Weston: `has_linux_dmabuf=false` |
| Hyprland presentation | BLOCKED BY ENVIRONMENT | No Hyprland |
| NVIDIA DMA-BUF | BLOCKED BY ENVIRONMENT | No `/dev/nvidia*`, no `nvidia-drm` |
| First real Android frame | BLOCKED BY ENVIRONMENT | No container + no compositor DMA-BUF |
| Zero-copy end-to-end proof | BLOCKED BY ENVIRONMENT | Requires live hardware path |
| Hardware performance metrics | BLOCKED BY ENVIRONMENT | CPU-only metrics available |

## 5. Phase Classification Summary

| Phase | Classification |
|-------|---------------|
| Phase 0 — Source Audit | COMPLETE |
| Phase 1 — Android Agent | NOT IMPLEMENTED (source design documented) |
| Phase 2 — Socket Listener | UNIT TESTED |
| Phase 3 — Wayland DMA-BUF | BLOCKED BY ENVIRONMENT |
| Phase 4 — NVIDIA | BLOCKED BY ENVIRONMENT |
| Phase 5 — First Frame | BLOCKED BY ENVIRONMENT |
| Phase 6 — Zero-Copy | BLOCKED BY ENVIRONMENT |
| Phase 7 — Performance | CPU metrics only; hardware blocked |

## 6. Final Status

**PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED**

This status is unchanged from M3.6. M3.7 adds:
- A real host socket listener with peer verification, metrics, and graceful shutdown (UNIT TESTED)
- Several M3.6 defect fixes (flush-failure cleanup, connection teardown, stride validation, metrics)

M3.7 does NOT achieve:
- Real Android agent execution
- Real DMA-BUF fd transfer from Android
- Live compositor DMA-BUF import
- First real Android frame on screen
- Zero-copy end-to-end proof
- Hardware-validated NVIDIA DMA-BUF
- Hardware performance metrics

None of these can be claimed without an Android container, a compositor with `zwp_linux_dmabuf_v1`, and (for NVIDIA) a real NVIDIA GPU with `nvidia-drm`.

## 7. Files Changed / Created

### Modified
- `android/mai-graphics-bridge/src/android_dmabuf.rs`
- `android/mai-graphics-bridge/src/wayland_surface.rs`
- `android/mai-graphics-bridge/src/wayland_connection.rs`
- `android/mai-graphics-bridge/src/service.rs`
- `android/mai-graphics-bridge/src/lib.rs`
- `android/mai-android-runtime/src/lib.rs`

### Created
- `android/mai-graphics-bridge/src/android_listener.rs`
- `android/MAI_M3_7_PHASE_0_AUDIT.md`
- `android/MAI_M3_7_PHASE_1_ANDROID_AGENT.md`
- `android/MAI_M3_7_PHASE_2_SOCKET_LISTENER.md`
- `android/MAI_M3_7_PHASE_3_WAYLAND_DMABUF.md`
- `android/MAI_M3_7_PHASE_4_NVIDIA.md`
- `android/MAI_M3_7_PHASE_5_FIRST_FRAME.md`
- `android/MAI_M3_7_PHASE_6_ZERO_COPY.md`
- `android/MAI_M3_7_PHASE_7_PERFORMANCE.md`
- `android/MAI_M3_7_FINAL_REPORT.md`
- `android/logs/surface/MAI_M3_7_VALIDATION_LOG.md`

## 8. Next Steps

1. Mirror all docs to `/home/workspace/android/` and verify hashes
2. Write Android NDK agent source; cross-compile with NDK r27c
3. Attempt container deployment when available
4. Re-audit when Hyprland / NVIDIA GPU becomes available
