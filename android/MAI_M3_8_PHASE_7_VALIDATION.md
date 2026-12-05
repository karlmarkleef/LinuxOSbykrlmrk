# MAI M3.8 Phase 7 — Validation

**Status:** PARTIAL — REGRESSION TESTS PASS, LIVE TESTS BLOCKED  
**Date:** 2026-11-20  
**Baseline status (M3.7):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Regression Test Results

All existing Rust regression tests pass after M3.8 changes (no source changes to existing crates in M3.8 — only new agent source and documentation):

| Check | Result |
|-------|--------|
| `cargo fmt --all -- --check` | PASS (exit 0) |
| `cargo check --workspace --all-targets` | PASS (exit 0) |
| `cargo clippy --workspace --all-targets` | PASS (exit 0, 0 errors) |
| `cargo test --workspace` | PASS (all suites green) |

M3.7 baseline: 124 passed / 0 failed / 28 suites. M3.8: same (no changes to existing Rust code).

## 2. Agent Cross-Compilation Verification

| Target | Result |
|--------|--------|
| `aarch64-linux-android35` | PASS — compiles and links |
| `x86_64-linux-android35` | PASS — compiles and links |

The Android agent source (`android/mai-android-agent/src/`) cross-compiles cleanly with NDK r27c clang 18.0.3 against NDK sysroot headers.

## 3. Classification by Criterion

| Criterion | Classification | Evidence |
|-----------|---------------|----------|
| Host socket listener | UNIT TESTED | `android_listener` tests: 8 passed |
| DMA-BUF recv validation | UNIT TESTED | `android_dmabuf` tests: 13 passed |
| Wayland surface validation | UNIT TESTED | `wayland_surface` tests: 14 passed |
| Graphics service metrics | UNIT TESTED | `service` tests: 3 passed |
| Android agent source | IMPLEMENTED (source only) | Source written, cross-compiles |
| Agent execution | BLOCKED BY ENVIRONMENT | No Android container |
| Cross-container FD transfer | BLOCKED BY ENVIRONMENT | No container, no binder/ashmem |
| DMA-BUF import into compositor | BLOCKED BY ENVIRONMENT | WSLg Weston lacks `zwp_linux_dmabuf_v1` |
| Live Android frame presentation | BLOCKED BY ENVIRONMENT | No container, no compositor DMA-BUF |
| Hyprland window management | BLOCKED BY ENVIRONMENT | No Hyprland |
| NVIDIA DMA-BUF | BLOCKED BY ENVIRONMENT | No `/dev/nvidia*`, no `nvidia-drm` |
| Zero-copy end-to-end | NOT CLAIMED | Requires live hardware path |
| Hardware performance | BLOCKED BY ENVIRONMENT | CPU-only metrics available |

## 4. What Was NOT Claimed

Per the MAI development rules:

- **No synthetic FDs in production:** Synthetic fds are used only in unit tests (`android_dmabuf.rs`, `wayland_surface.rs`, `android_listener.rs` tests). The agent uses real `dup()`'d DMA-BUF fds.
- **No silent CPU-copy fallback:** The agent reports precise export failure reasons and never falls back to a CPU copy.
- **No full application capture claim:** The agent-owned buffer source is explicitly labeled as development/loopback only. Real app frames require the `image-reader` mode with a cooperating producer.
- **No hardware validation:** DMA-BUF import, NVIDIA, first frame, zero-copy, and performance all require hardware not present in this environment.

## 5. Files Changed / Created

### Created (M3.8)
- `android/mai-android-agent/src/` — 13 source files (agent, buffer sources, fd extractor, protocol, lifecycle)
- `android/MAI_M3_8_PHASE_0_ANDROID_AUDIT.md`
- `android/MAI_M3_8_PHASE_1_GRAPHICS_RESEARCH.md`
- `android/MAI_M3_8_PHASE_2_ACQUISITION_ARCHITECTURE.md`
- `android/MAI_M3_8_PHASE_3_ANDROID_AGENT.md`
- `android/MAI_M3_8_PHASE_4_CONTAINER_COMMUNICATION.md`
- `android/MAI_M3_8_PHASE_5_BUFFER_IMPORT.md`
- `android/MAI_M3_8_PHASE_6_WINDOW_INTEGRATION.md`
- `android/MAI_M3_8_PHASE_7_VALIDATION.md` — this document
- `android/MAI_M3_8_FINAL_REPORT.md`
- `android/logs/surface/MAI_M3_8_VALIDATION_LOG.md`

### No modifications to existing M3.6/M3.7 Rust code.

## 6. Next Steps

1. Mirror all M3.8 docs to `/home/workspace/android/` and verify hashes.
2. When an Android container becomes available: install waydroid (or alternative), configure socket path and UID mapping, deploy the agent, run the cross-container integration test.
3. When a compositor with `zwp_linux_dmabuf_v1` is available: test live DMA-BUF import and first frame presentation.
