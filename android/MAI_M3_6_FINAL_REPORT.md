# MAI M3.6 — Final Report

**Date:** 2026-11-20  
**Milestone:** M3.6 — Root-Cause Fix, Native Wayland/DMA-BUF Integration & Hardware Validation  
**Component:** `mai-graphics-bridge`, `mai-android-runtime`  
**Environment:** WSL2 Arch Linux (`6.18.54.1-microsoft-standard-WSL2`), Rust 1.99.1

---

## 1. Executive Status

> **PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED**

M3.6 replaced the M3.5 documentation-only recommendations with working code:
real Wayland discovery/binding, a real `linux-dmabuf` import path, explicit fd
ownership, buffer-release tracking, a versioned `SCM_RIGHTS` acquisition
boundary with peer-UID verification, and a thread-confined graphics service
integrated into the Android runtime.

The implementation is verified by **124 passing workspace tests** and a **live
WSLg Wayland probe** (registry, compositor v4, surface create/destroy). It is
**not** hardware validated: WSL2 provides no Hyprland, no Waydroid/LXC, no
NVIDIA DRM node, and WSLg advertises no `zwp_linux_dmabuf_v1`.

| Phase | Result |
|-------|--------|
| 0 — Baseline audit | **COMPLETED** (corrected where M3.5 was wrong) |
| 1 — Root-cause fixes | **IMPLEMENTED / UNIT TESTED** |
| 2 — Native Wayland | **IMPLEMENTED / INTEGRATION TESTED** (discovery + surface) |
| 3 — DMA-BUF | **IMPLEMENTED / UNIT TESTED**; live path **BLOCKED** |
| 4 — Android buffer bridge | **IMPLEMENTED / UNIT TESTED**; agent/listener **NOT IMPLEMENTED**; live acquisition **BLOCKED** |
| 5 — NVIDIA | **IMPLEMENTED / UNIT TESTED** detection; hardware **NOT VALIDATED** |
| 6 — Integration | **IMPLEMENTED / INTEGRATION TESTED** |
| 7 — Testing | **PASS** (124/124, clippy 0 errors) |
| 8 — Performance | **INSTRUMENTED / MICROBENCHMARKED**; frame performance **BLOCKED** |
| Final documentation | **COMPLETED** |

## 2. What Was Actually Implemented

### 2.1 Wayland (Phase 2)

- `WaylandConnection` performs a real registry roundtrip, records globals,
  binds `wl_compositor` (≤v4) and `zwp_linux_dmabuf_v1` (≤v3), and stores real
  format/modifier events.
- Capabilities distinguish *unknown* from *detected-but-unsupported*.
- `WaylandSurface` owns the `wl_surface`, current/retired `wl_buffer`s, copied
  metadata and a cloned `Connection`; it owns **no** fd and is **not `Clone`**.
- Destructors are explicit (`wayland-client` 0.30 proxies have no `Drop`).
- The first frame is attached and committed (M3.5 imported it but never showed
  it).
- Replaced buffers wait for `wl_buffer.release`; queued events are pumped before
  each presentation.
- Teardown order: surface → current buffer → retired buffers → flush.

### 2.2 DMA-BUF (Phase 3)

- `create_params` → `add(fd, plane 0, offset 0, stride, modifier_hi/lo)` →
  `create_immed` → `params.destroy` → `flush`.
- Flush before returning guarantees the fd has reached the compositor before the
  owning `AndroidSurface` may close it.
- No synthetic fd path remains: missing DRM/GBM backend returns explicit errors.
- Only plane 0 is supported; explicit sync is not implemented.

### 2.3 Android acquisition boundary (Phase 4)

- Host-side receiver for one 48-byte LE header + exactly one `SCM_RIGHTS` fd.
- `MSG_CMSG_CLOEXEC`, `MSG_CTRUNC`/`MSG_TRUNC` checks, extra fds closed.
- Magic `0x4D414942`, version 1, validated fourcc/geometry/stride.
- `SO_PEERCRED` UID verification before receiving.
- **Not implemented:** socket listener/accept loop and the in-container agent.
  Upstream Waydroid does not expose a host-visible `AHardwareBuffer` fd.

### 2.4 Runtime integration (Phase 6)

- `GraphicsBridge` is constructed inside a dedicated `mai-graphics` thread; the
  runtime holds a `GraphicsServiceHandle` (`Clone + Send`). No `unsafe impl
  Send/Sync`.
- `AndroidRuntime::present_android_buffer(&AppId, descriptor, OwnedFd)` resolves
  the app’s reserved surface ID, rejects mismatches, and maps failures to
  explicit errors.
- App stop destroys the surface through the service.
- Service commands: Present, DestroySurface, HasSurface, Capabilities, Shutdown.
- Metrics: frames presented/failed, surfaces destroyed, total/max CPU time.

### 2.5 NVIDIA (Phase 5)

- Real `DRM_IOCTL_VERSION` driver-name query; correct `DRM_IOCTL_GET_CAP`.
- `DrmCaps::driver_is_nvidia()` unit tested.
- The environment’s render node is `faux_driver`; NVIDIA’s 621.14 stack exists
  only as WSL user-space libraries plus `/dev/dxg`. NVIDIA DMA-BUF is **not
  validated**.

## 3. Verification Evidence

| Check | Command | Result |
|-------|---------|--------|
| Compile | `cargo check --workspace` | exit 0 |
| Tests | `cargo test --workspace` | **124 passed / 0 failed / 28 suites** |
| Bridge | `cargo test -p mai-graphics-bridge` | **45 unit + 5 integration** |
| Runtime | `cargo test -p mai-android-runtime` | **11 passed** |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, **0 errors** |
| Format | `cargo fmt --all -- --check` | exit 0; pre-existing diffs only |
| Live probe | `wayland_probe` | exit 0; 21 globals; compositor v4; surface OK |
| CPU bench | `dmabuf_bench --release` | header ~13 ns/op; fd pass ~4.85 µs/op |

Live probe facts:

```text
connected=true
globals=21
has_compositor=true
compositor_version=4
has_linux_dmabuf=false
dmabuf_format_count=0
surface_create_destroy=ok dispatched=0
```

## 4. Acceptance Criteria Audit

| # | Criterion | Result | Label |
|---|-----------|--------|-------|
| 1 | M3.5 root causes re-verified | done; one M3.5 claim corrected | **IMPLEMENTED** |
| 2 | Resource ownership fixed | no `Clone`; single fd owner | **UNIT TESTED** |
| 3 | Native Wayland discovery/binding | live WSLg probe | **INTEGRATION TESTED** |
| 4 | Wayland surface lifecycle | live create/destroy; explicit teardown | **INTEGRATION TESTED** |
| 5 | DMA-BUF import implementation | code + validation tests | **IMPLEMENTED** |
| 6 | DMA-BUF frame presentation | no `linux-dmabuf` compositor | **BLOCKED** |
| 7 | Buffer release correctness | release flags/retired list | **IMPLEMENTED, NOT LIVE-VALIDATED** |
| 8 | Android SCM_RIGHTS boundary | header + fd + peer creds | **UNIT TESTED** |
| 9 | Android live acquisition | no Waydroid/agent | **BLOCKED** |
| 10 | Runtime/graphics integration | service + runtime tests | **INTEGRATION TESTED** |
| 11 | No fake fds / fake success | explicit errors verified | **IMPLEMENTED / UNIT TESTED** |
| 12 | NVIDIA compatibility | `faux_driver`, no `nvidia-drm` | **NOT VALIDATED** |
| 13 | First real frame displayed | requires 6 + 9 + 12 | **BLOCKED** |
| 14 | Zero-copy proven | no live import | **NOT PROVEN** |
| 15 | Performance measured on hardware | no frames/hardware | **BLOCKED** |
| 16 | Regression suite | 124/124 pass | **PASS** |
| 17 | Honest final classification | hardware criteria unmet | **PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED** |

## 5. Hardware Validation Blockers (exact)

| Blocker | Observed |
|---------|----------|
| Not a bare-metal session | WSL2 kernel `6.18.54.1-microsoft-standard-WSL2` |
| No target compositor | Hyprland absent; WSLg Weston only |
| No `linux-dmabuf` | probe: `has_linux_dmabuf=false`, 0 formats |
| No NVIDIA DRM | `/dev/dri/renderD128` → `faux_driver`; no `/dev/nvidia*`; no `nvidia-drm` module |
| NVIDIA is translation-only | `nvidia-smi` 621.14 via `/usr/lib/wsl/lib` + `/dev/dxg` |
| No Android container | Waydroid and LXC absent |
| No input/audio devices | `/dev/uinput` and `/dev/snd` absent |

Therefore these are **not claimed**: Hyprland validation, Waydroid frame
presentation, NVIDIA DMA-BUF compatibility, zero-copy end-to-end, on-screen
output, FPS/latency.

## 6. Deliverables

| Document | Path |
|----------|------|
| Phase 0 baseline audit | `android/MAI_M3_6_PHASE0_BASELINE_AUDIT.md` |
| Phase 1 root-cause fixes | `android/MAI_M3_6_PHASE1_ROOT_CAUSE_FIXES.md` |
| Phase 2 Wayland | `android/MAI_M3_6_PHASE2_WAYLAND_IMPLEMENTATION.md` |
| Phase 3 DMA-BUF | `android/MAI_M3_6_PHASE3_DMABUF_IMPLEMENTATION.md` |
| Phase 4 Android bridge | `android/MAI_M3_6_PHASE4_ANDROID_BUFFER_BRIDGE.md` |
| Phase 5 NVIDIA | `android/MAI_M3_6_PHASE5_NVIDIA_COMPATIBILITY.md` |
| Phase 6 integration | `android/MAI_M3_6_PHASE6_INTEGRATION_REPORT.md` |
| Phase 7 tests | `android/MAI_M3_6_PHASE7_TEST_REPORT.md` |
| Phase 8 performance | `android/MAI_M3_6_PHASE8_PERFORMANCE_REPORT.md` |
| Validation log | `android/logs/surface/MAI_M3_6_VALIDATION_LOG.md` |

All are mirrored under `/home/workspace/android/` and byte-compared.

## 7. Recommended Next Milestone

M3.7 should be a **hardware bring-up**, not more documentation:

1. Bare-metal Linux with Hyprland on a real GPU (NVIDIA `nvidia-drm` or AMD).
2. Verify probe reports `has_linux_dmabuf=true` and real formats.
3. Implement an `xdg_shell` role and frame callbacks / `wp_presentation`.
4. Implement the in-container Android agent and host socket listener.
5. Present a real Android frame and capture proof (screenshot + protocol log).
6. Measure frame latency and verify zero-copy with driver evidence.

---

*M3.6 final: implementation and all environment-testable verification are
complete. Hardware acceptance criteria are unmet; the milestone is therefore
**PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED**.*
