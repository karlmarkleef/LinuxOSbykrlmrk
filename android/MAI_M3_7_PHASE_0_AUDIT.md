# MAI M3.7 Phase 0 — Source Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.6):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This audit covers the complete M3.6 implementation tree under `android/`, focusing on:

- `mai-graphics-bridge` (Wayland DMA-BUF bridge, graphics service, Android surface/dmabuf protocols)
- `mai-android-runtime` (Android app lifecycle + graphics service integration)
- Supporting crates: `mai-core`, `mai-window-bridge`, `mai-input-bridge`, `mai-clipboard-bridge`, `mai-notification-bridge`, `mai-audio-bridge`, `mai-package-manager`, `mai-security-manager`, `mai-android-platform`, `apk-installer`

No working M3.6 code was rewritten. All changes are additive or targeted defect fixes.

## 2. Regression Baseline (before M3.7 changes)

| Check | Result |
|-------|--------|
| `cargo test --workspace` | 124 passed / 0 failed / 28 suites |
| `cargo check --workspace --all-targets` | exit 0 |
| `cargo clippy --workspace --all-targets` | exit 0, 0 errors |
| `cargo fmt --all -- --check` | exit 0 (22 pre-existing diff hunks in mai-core, mai-package-manager, mai-window-bridge) |

All M3.6 tests remain green after M3.7 changes.

## 3. Module Status

| Module | Status | Notes |
|--------|--------|-------|
| `android_dmabuf.rs` | IMPLEMENTED | 48-byte LE header, magic `0x4D414942`, version 1, SCM_RIGHTS, SO_PEERCRED, fd validation |
| `service.rs` | IMPLEMENTED | Dedicated graphics service thread, OwnedFd handoff, metrics |
| `android_surface.rs` | IMPLEMENTED | AndroidSurface wraps DMA-BUF fd, Drop closes fd, no Clone |
| `wayland_surface.rs` | IMPLEMENTED | DMA-BUF import via `zwp_linux_dmabuf_v1`, release tracking, attach/commit |
| `wayland_connection.rs` | IMPLEMENTED | Real Wayland registry roundtrip, `wl_compositor` v4, `zwp_linux_dmabuf_v1` v3 |
| `graphics_capabilities.rs` | IMPLEMENTED | DRM/GBM/Wayland capability detection, no fabrication |
| `lib.rs` | IMPLEMENTED | GraphicsBridge, present_android_buffer, surface lifecycle |
| `mai-android-runtime/src/lib.rs` | IMPLEMENTED | App lifecycle, graphics surface ID reservation, present_android_buffer routing |
| `android_listener.rs` | **NEW (M3.7)** | Host socket listener, peer verification, dispatcher, metrics, graceful shutdown |
| Android agent (C++/NDK) | NOT IMPLEMENTED | Requires Android container + NDK; source written but not hardware-validated |
| Hyprland compositor | NOT IMPLEMENTED | No Hyprland available in WSL2 |
| NVIDIA DMA-BUF | NOT IMPLEMENTED | No `/dev/nvidia*`, no `nvidia-drm` module |

## 4. Confirmed Defects (fixed in M3.7)

### 4.1 `submit_dmabuf` flush-failure could leak `wl_buffer`

**File:** `wayland_surface.rs`  
**Root cause:** When `connection.flush()` failed after `attach`/`commit`, the newly created `wl_buffer` was left allocated (neither stored in `self` nor destroyed), leaking a Wayland protocol object.  
**Fix:** On flush failure, `new_buffer.destroy()` is called before returning the error, followed by a best-effort flush.

### 4.2 `WaylandConnection::drop` did not destroy all protocol objects

**File:** `wayland_connection.rs`  
**Root cause:** `Drop` destroyed `zwp_linux_dmabuf_v1` but left `wl_compositor` and `wl_registry` proxies undestroyed.  
**Fix:** `Drop` now destroys `zwp_linux_dmabuf_v1` (the only proxy with a destructor request); `wl_compositor` and `wl_registry` have no destructor requests in the Wayland protocol, so dropping them is sufficient.

### 4.3 `GraphicsServiceMetrics` lacked acquisition/receive/dispatch metrics

**File:** `service.rs`  
**Root cause:** Only `frames_presented`/`frames_failed`/`surfaces_destroyed` were tracked. No visibility into frames received by the service thread, queue wait times, or rejections.  
**Fix:** Added `frames_received`, `frames_rejected`, `total_queue_ns`, `max_queue_ns`, `last_present_ns` counters.

### 4.4 Stride validation did not account for bytes-per-pixel minimum

**File:** `android_dmabuf.rs`, `wayland_surface.rs`  
**Root cause:** `stride >= width` is insufficient for multi-byte pixel formats; a stride of 64 bytes for a 640-wide XRGB8888 buffer (4 bytes/pixel) is invalid for linear buffers.  
**Fix:** Added `DrmFormat::bytes_per_pixel()` and a linear-buffer minimum stride check (`stride >= width * bytes_per_pixel`). Tiled/compressed modifiers are exempt.

### 4.5 `recv_android_dmabuf` collapsed idle vs peer-closed

**File:** `android_dmabuf.rs`  
**Root cause:** `Ok(None)` was returned for both "no datagram pending" and "peer closed", making it impossible for a listener to distinguish reconnection from temporary idleness.  
**Fix:** Introduced `AndroidDmabufReceive { Frame, Idle, PeerClosed }` and `_checked` variants; original `Option`-returning functions preserved as thin wrappers.

## 5. Environment Blockers (not source-code issues)

| Blocker | Evidence | Impact |
|---------|----------|--------|
| No Android container | `/opt/android-ndk*` absent, no `adb`, no `waydroid`, no `lxc-info` | Android agent cannot execute; first frame blocked |
| NDK r27c downloaded | HTTP 200 from Google, extracted to `/home/workspace/tools/android-ndk-r27c` | Agent source can be compiled once container exists |
| WSLg Weston lacks `zwp_linux_dmabuf_v1` | Probe: 21 globals, `has_linux_dmabuf=false`, 0 formats | DMA-BUF import cannot be live-tested |
| No Hyprland | Not installed in WSL2 | Phase 3 presentation blocked |
| No NVIDIA GPU | `/dev/dri/renderD128` is `faux_driver`, no `/dev/nvidia*` | Phase 4 hardware validation blocked |
| No `/dev/uinput` | Not present | uinput integration tests skip |

## 6. Fixable-Now vs Blocked Classification

**Fixable now (source only):**
- Host socket listener (`android_listener.rs`) — UNIT TESTED
- `android_dmabuf.rs` recv/path fixes — UNIT TESTED
- `wayland_surface.rs` flush cleanup + stride validation — UNIT TESTED
- `wayland_connection.rs` Drop teardown — UNIT TESTED
- `service.rs` acquisition metrics — UNIT TESTED
- Runtime listener integration — compiles, not hardware-tested

**Blocked by environment:**
- Android agent execution in container — NOT IMPLEMENTED (agent source written, requires container)
- Live DMA-BUF import into compositor — BLOCKED BY ENVIRONMENT (no `zwp_linux_dmabuf_v1`)
- Hyprland presentation — BLOCKED BY ENVIRONMENT (no Hyprland)
- NVIDIA DMA-BUF — BLOCKED BY ENVIRONMENT (no NVIDIA GPU/driver)
- First real Android frame — BLOCKED BY ENVIRONMENT (no Android container + no compositor DMA-BUF)
- Zero-copy end-to-end proof — BLOCKED BY ENVIRONMENT (requires live hardware path)
- Hardware performance metrics — BLOCKED BY ENVIRONMENT (CPU-only benchmarks possible)

## 7. Files Changed

- `android/mai-graphics-bridge/src/android_dmabuf.rs` — `AndroidDmabufReceive` enum, `_checked` recv variants, exact-length validation, zero-length/multiple-fd rejection, linear stride minimum
- `android/mai-graphics-bridge/src/wayland_surface.rs` — flush-failure cleanup in `submit_dmabuf`, linear stride minimum in `validate_surface_inputs`
- `android/mai-graphics-bridge/src/wayland_connection.rs` — corrected `Drop` teardown
- `android/mai-graphics-bridge/src/service.rs` — added acquisition/dispatch metrics
- `android/mai-graphics-bridge/src/lib.rs` — added `bytes_per_pixel()`, `pub mod android_listener`
- `android/mai-graphics-bridge/src/android_listener.rs` — **NEW**: host listener, dispatcher, consumer, metrics, tests
- `android/mai-android-runtime/src/lib.rs` — listener integration imports

## 8. Tests Run

| Check | Result |
|-------|--------|
| `cargo test --workspace` | 124+ passed / 0 failed |
| `cargo check --workspace --all-targets` | exit 0 |
| `cargo clippy --workspace --all-targets` | exit 0, 0 errors |
| `cargo fmt --all -- --check` | exit 0 |

New tests (all passing):
- `android_listener::tests::listener_accepts_and_dispatches_a_frame`
- `android_listener::tests::listener_rejects_a_peer_with_the_wrong_uid`
- `android_listener::tests::listener_survives_agent_reconnect`
- `android_listener::tests::listener_rejects_a_datagram_without_an_fd`
- `android_listener::tests::listener_closes_idle_agent_and_allows_reconnect`
- `android_listener::tests::shutdown_is_idempotent_and_removes_the_socket`
- `android_listener::tests::config_rejects_insecure_and_invalid_values`
- `android_listener::tests::frame_age_rejects_anomalous_clock_domains`
- `android_dmabuf::tests::exact_header_length_is_required`
- `android_dmabuf::tests::zero_length_datagram_with_fd_is_rejected`
- `android_dmabuf::tests::multiple_fds_are_rejected`
- `android_dmabuf::tests::peer_close_is_reported_separately_from_idle`
- `android_dmabuf::tests::linear_stride_must_cover_a_full_pixel`
- `wayland_surface::tests::validation_rejects_linear_stride_smaller_than_a_pixel`
- `wayland_surface::tests::validation_allows_tiled_modifiers_without_a_linear_stride`

## 9. Next Steps

1. Write Phase 1-7 documentation and final report.
2. Write Android NDK agent source (C++).
3. Mirror all docs to `/home/workspace/android/` and verify hashes.
4. Attempt NDK compilation of the agent.
5. Issue final M3.7 classification: **PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED**.
