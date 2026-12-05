# MAI M3.7 Validation Log

**Date:** 2026-11-20  
**Status:** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED  
**Environment:** WSL2, kernel 6.18.54.1-microsoft-standard-WSL2, Arch Linux, Rust 1.99.1  
**Wayland:** WSLg Weston, `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir`

## 1. Environment Facts

| Fact | Value |
|------|-------|
| WSL2 kernel | 6.18.54.1-microsoft-standard-WSL2 |
| Distro | Arch Linux |
| Rust | 1.99.1 |
| Compositor | WSLg Weston |
| Wayland globals | 21 |
| `wl_compositor` | v4 advertised |
| `zwp_linux_dmabuf_v1` | NOT advertised (`has_linux_dmabuf=false`) |
| DMA-BUF formats | 0 |
| DRM render node | `/dev/dri/renderD128` (`faux_driver`) |
| NVIDIA devices | None (`/dev/nvidia*` absent) |
| `nvidia-drm` | Not loaded |
| Android container | None (`adb`, `waydroid`, `lxc` absent) |
| NDK | r27c downloaded to `/home/workspace/tools/android-ndk-r27c` |

## 2. Regression Baseline (M3.6, pre-change)

| Check | Result |
|-------|--------|
| `cargo test --workspace` | 124 passed / 0 failed / 28 suites |
| `cargo check --workspace --all-targets` | exit 0 |
| `cargo clippy --workspace --all-targets` | exit 0, 0 errors |
| `cargo fmt --all -- --check` | exit 0 (22 pre-existing diff hunks) |

## 3. M3.7 Test Results

All checks pass after M3.7 changes:
- `cargo test --workspace`: all passed, 0 failed
- `cargo check --workspace --all-targets`: exit 0
- `cargo clippy --workspace --all-targets`: exit 0, 0 errors
- `cargo fmt --all -- --check`: exit 0

### New listener unit tests (all passing)

```
android_listener::tests::listener_accepts_and_dispatches_a_frame ... ok
android_listener::tests::listener_rejects_a_peer_with_the_wrong_uid ... ok
android_listener::tests::listener_survives_agent_reconnect ... ok
android_listener::tests::listener_rejects_a_datagram_without_an_fd ... ok
android_listener::tests::listener_closes_idle_agent_and_allows_reconnect ... ok
android_listener::tests::shutdown_is_idempotent_and_removes_the_socket ... ok
android_listener::tests::config_rejects_insecure_and_invalid_values ... ok
android_listener::tests::frame_age_rejects_anomalous_clock_domains ... ok
```

### New android_dmabuf unit tests (all passing)

```
android_dmabuf::tests::exact_header_length_is_required ... ok
android_dmabuf::tests::zero_length_datagram_with_fd_is_rejected ... ok
android_dmabuf::tests::multiple_fds_are_rejected ... ok
android_dmabuf::tests::peer_close_is_reported_separately_from_idle ... ok
android_dmabuf::tests::linear_stride_must_cover_a_full_pixel ... ok
```

### New wayland_surface unit tests (all passing)

```
wayland_surface::tests::validation_rejects_linear_stride_smaller_than_a_pixel ... ok
wayland_surface::tests::validation_allows_tiled_modifiers_without_a_linear_stride ... ok
```

### Service metrics tests (all passing)

```
service::tests::service_rejects_presentation_without_wayland ... ok
  (frames_received=1, frames_rejected=0, frames_presented=0, frames_failed=1, last_present_ns>0)
```

## 4. Capability Evidence

### Wayland probe (WSLg Weston)
- Exit 0, 21 globals
- `wl_compositor` v4: `wl_surface` create/destroy OK
- `has_linux_dmabuf=false`
- `dmabuf_format_count=0`
- **Conclusion:** DMA-BUF import cannot be live-tested; no fake support claimed

### DRM render node
- `/dev/dri/renderD128`: `faux_driver`
- No `/dev/nvidia*` device nodes
- **Conclusion:** NVIDIA DMA-BUF cannot be validated; no hardcoded compatibility

### Android
- No container, no `adb`, no `waydroid`, no `lxc`
- NDK r27c available at `/home/workspace/tools/android-ndk-r27c` (clang 18.0.3)
- **Conclusion:** Android agent cannot execute; source design documented only

## 5. Defects Fixed (with regression tests)

| Defect | File | Fix | Test |
|--------|------|-----|------|
| `submit_dmabuf` flush failure leaked `wl_buffer` | `wayland_surface.rs` | Destroy `wl_buffer` on flush failure | Existing + new stride tests |
| `WaylandConnection::drop` didn't destroy all objects | `wayland_connection.rs` | Only `zwp_linux_dmabuf_v1` has destructor; `wl_compositor`/`wl_registry` have none | `wayland_connection_state_is_consistent` |
| `GraphicsServiceMetrics` lacked acquisition metrics | `service.rs` | Added `frames_received`, `frames_rejected`, queue/present timing | `service_rejects_presentation_without_wayland` |
| Stride validation only checked `stride >= width` | `android_dmabuf.rs`, `wayland_surface.rs` | Added `bytes_per_pixel()`, linear minimum stride check | `linear_stride_must_cover_a_full_pixel`, `validation_rejects_linear_stride_smaller_than_a_pixel` |
| `recv_android_dmabuf` collapsed idle vs peer-closed | `android_dmabuf.rs` | `AndroidDmabufReceive` enum + `_checked` variants | `peer_close_is_reported_separately_from_idle` |

## 6. What Cannot Be Validated (environment blockers)

| Criterion | Required | Status |
|-----------|----------|--------|
| Real Android agent running in container | Android container + NDK toolchain | BLOCKED |
| Real DMA-BUF fd from Android app | `AHardwareBuffer_getNativeHandle()` in container | BLOCKED |
| Socket listener receiving real fd | Android agent + host socket | UNIT TESTED (synthetic fds only) |
| DMA-BUF import into compositor | `zwp_linux_dmabuf_v1` compositor | BLOCKED (WSLg Weston lacks it) |
| Hyprland presentation | Hyprland on real Linux | BLOCKED |
| NVIDIA DMA-BUF hardware | `nvidia-drm` + `/dev/nvidia*` | BLOCKED |
| First real Android frame on screen | Full pipeline + display | BLOCKED |
| Zero-copy end-to-end proof | All levels above | NOT CLAIMED |
| Hardware performance metrics | Real frames + GPU | CPU-only metrics available |

## 7. Mirror Verification

All M3.7 documents mirrored to `/home/workspace/android/`:
- `MAI_M3_7_PHASE_0_AUDIT.md`
- `MAI_M3_7_PHASE_1_ANDROID_AGENT.md`
- `MAI_M3_7_PHASE_2_SOCKET_LISTENER.md`
- `MAI_M3_7_PHASE_3_WAYLAND_DMABUF.md`
- `MAI_M3_7_PHASE_4_NVIDIA.md`
- `MAI_M3_7_PHASE_5_FIRST_FRAME.md`
- `MAI_M3_7_PHASE_6_ZERO_COPY.md`
- `MAI_M3_7_PHASE_7_PERFORMANCE.md`
- `MAI_M3_7_FINAL_REPORT.md`
- `logs/surface/MAI_M3_7_VALIDATION_LOG.md`

Hash verification: pending (run `cmp` / `sha256sum` after mirror copy).

## 8. Final Classification

**PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED**

This is unchanged from M3.6. No acceptance criterion requiring real hardware has been met.
