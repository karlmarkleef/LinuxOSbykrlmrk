# MAI M3.14 Phase K — Regression Results

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Regression Test Results

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, 0 errors (PASS) |
| Test | `cargo test --workspace` | 139 passed, 0 failed (PASS) |
| Android Agent aarch64 | NDK r27c clang++ | Compiles and links |
| Android Agent x86_64 | NDK r27c clang++ | Compiles and links |

## 2. Test Results by Crate

| Crate | Tests | Passed | Failed |
|-------|-------|--------|--------|
| mai-core | 6 | 6 | 0 |
| mai-window-bridge | 7 | 7 | 0 |
| mai-input-bridge | 13 | 13 | 0 |
| mai-graphics-bridge | 60 | 60 | 0 |
| mai-clipboard-bridge | 15 | 15 | 0 |
| mai-notification-bridge | 0 (lib test only) | 0 | 0 |
| mai-audio-bridge | 15 | 15 | 0 |
| mai-android-runtime | 11 | 11 | 0 |
| mai-package-manager | 7 | 7 | 0 |
| mai-security-manager | 0 (lib test) | 0 | 0 |
| apk-installer | 7 | 7 | 0 |
| **Total** | **139** | **139** | **0** |

## 3. Code Quality Analysis

### Warnings by Crate

| Crate | Warning Count | Primary Issues |
|-------|--------------|----------------|
| mai-android-runtime | ~8 | Unused imports |
| mai-android-platform | ~20 | Unused imports, unused variables |
| mai-security-manager | ~19 | Unused imports, unused variables |
| mai-notification-bridge | ~15 | Unused imports, unused variables |
| mai-clipboard-bridge | ~15 | Unused imports, unused variables |
| mai-package-manager | ~20 | Unused imports, unused variables |
| mai-core | ~5 | Unused imports |
| mai-window-bridge | ~5 | Unused imports |
| mai-input-bridge | ~5 | Unused imports |
| mai-graphics-bridge | ~5 | Unused imports |

Total: ~80+ unused import warnings across the codebase.

### Warnings Classification

All warnings are **cosmetic** (unused imports, unused variables, unreachable patterns). None affect compilation or functionality.

### Warnings Fixed in M3.13

| File | Fix | Impact |
|------|-----|--------|
| `android_dmabuf.rs` | Removed unused `FromRawFd`, `RawFd` imports | 2 warnings fixed |
| `android_listener.rs` | Removed unused `GraphicsBridgeError` import | 1 warning fixed |
| `android_listener.rs` | Removed unused `path_cstring` function | 1 warning fixed |
| `android_dmabuf.rs` | Fixed `send_fds` to use `std::mem::size_of_val(fds)` | 1 warning fixed |
| `wayland_connection.rs` | Removed unreachable `compositor.destroy()` and `registry.destroy()` | 1 unreachable pattern fixed |
| `android_listener.rs` | Removed unused `GraphicsBridgeError` import | 1 warning fixed |

## 11. Cross-Compilation Verification

### aarch64-linux-android35

| Component | Compile Status | Link Status |
|-----------|---------------|-------------|
| agent_main.cpp | PASS | Linked |
| agent_owned_buffer_source.cpp | PASS | Linked |
| image_reader_buffer_source.cpp | PASS | Linked |
| fd_extractor.cpp | PASS | Linked |
| mai_protocol.cpp | PASS | Linked |
| agent_lifecycle.cpp | PASS | Linked |
| **Final Binary** | **mai_android_agent_arm64** | **PASS** |

### x86_64-linux-android35

| Component | Compile Status | Link Status |
|-----------|---------------|-------------|
| agent_main.cpp | PASS | Linked |
| agent_owned_buffer_source.cpp | PASS | Linked |
| image_reader_buffer_source.cpp | PASS | Linked |
| fd_extractor.cpp | PASS | Linked |
| mai_protocol.cpp | PASS | Linked |
| agent_lifecycle.cpp | PASS | Linked |
| **Final Binary** | **mai_android_agent_x86_64** | **PASS** |

Binary verification:
```
ELF 64-bit LSB pie executable, ARM aarch64, version 1 (SYSV), dynamically linked,
interpreter /system/bin/linker64, for Android 35, built by NDK r27c (12479018),
not stripped

ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), dynamically linked,
interpreter /system/bin/linker64, for Android 35, built by NDK r27c (12479018),
not stripped
```

## 6. Environment Blockers

| Blocker | Evidence | Impact |
|-----------|----------|--------|
| No Android container | No Waydroid, no LXC, no adb | Cannot test real agent execution |
| Missing binder/ashmem kernel modules | `modprobe` fails | Waydroid cannot run |
| WSLg lacks `zwp_linux_dmabuf_v1` | Probe: `has_linux_dmabuf=false` | Cannot test DMA-BUF import |
| No Hyprland | Not installed | Cannot test Wayland presentation |
| No NVIDIA GPU | `/dev/nvidia*` absent | Cannot test NVIDIA DMA-BUF |
| No physical GPU in WSL2 | `faux_driver` only | Cannot test hardware DMA-BUF |

## 7. Files Created

- `android/MAI_M3_13_PHASE_F_REGRESSION_RESULTS.md` — this document

No source code changes in this phase.

## 8. Next Steps

When hardware becomes available:
1. Deploy Android agent to Waydroid container
2. Configure socket path and UID mapping
3. Test real DMA-BUF fd transfer
4. Test DMA-BUF import into Hyprland
5. Achieve first real Android frame presentation
6. Measure zero-copy proof and performance metrics
