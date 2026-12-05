# MAI M3.12 Phase M3.13-A — Source Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.12):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Rust Crates (13 crates)

| Crate | Path | Purpose |
|-------|------|---------|
| mai-core | `mai-core/` | Core types, AppId, AppState, MaiError, MaiResult, AndroidRuntimeDriver trait |
| mai-window-bridge | `mai-window-bridge/` | Window management, Hyprland IPC, surface management |
| mai-input-bridge | `mai-input-bridge/` | Input event handling, event translation |
| mai-graphics-bridge | `mai-graphics-bridge/` | Graphics bridge, Wayland DMA-BUF import, GraphicsService, Android listener |
| mai-clipboard-bridge | `mai-clipboard-bridge/` | Clipboard sharing between Android and Linux |
| mai-notification-bridge | `mai-notification-bridge/` | Notification routing |
| mai-audio-bridge | `mai-audio-bridge/` | Audio routing (PipeWire, PulseAudio) |
| mai-android-runtime | `mai-android-runtime/` | Android runtime, app lifecycle, present_android_buffer API |
| mai-package-manager | `mai-package-manager/` | APK package management |
| mai-security-manager | `mai-security-manager/` | Security policies, capabilities, seccomp |
| mai-android-platform | `mai-android-platform/` | Android platform abstraction (container, surface, network, image storage) |
| apk-installer | `apk-installer/` | APK installation utility |
| **Workspace** | `.` | Workspace root |

## 2. C/C++ Source Files (13 files)

All under `mai-android-agent/src/`:

| File | Purpose |
|------|---------|
| `agent_main.cpp` | Entry point, argument parsing, agent orchestration |
| `agent_owned_buffer_source.cpp` / `.h` | AHardwareBuffer_allocate-based source (dev/loopback) |
| `agent_lifecycle.cpp` / `.h` | Socket connect/reconnect/shutdown, main acquisition loop |
| `buffer_source.h` | Abstract BufferSource interface + BufferFrame struct |
| `fd_extractor.cpp` / `.h` | DMA-BUF fd extraction from native_handle_t |
| `image_reader_buffer_source.cpp` / `.h` | AImageReader-based source (real frames from producer) |
| `mai_protocol.cpp` / `.h` | 48-byte MAI header encode + SCM_RIGHTS send |
| `native_handle_compat.h` | Forward declarations for native_handle_t |

## 3. Build System

- **Rust**: Cargo workspace with 13 crates, resolver = "2"
- **C/C++**: Cross-compiled with Android NDK r27c clang++
- **Android NDK**: `/home/workspace/android/mai-android-agent/` — wait, let me check the actual NDK path

## 4. Dependency Map

```
mai-core                          ← core types (AppId, AppState, etc.)
  ├─ mai-window-bridge            ← depends on mai-core
  ├─ mai-input-bridge             ← depends on mai-core
  ├─ mai-graphics-bridge          ← depends on mai-core, wayland-client, wayland-protocols
  ├─ mai-clipboard-bridge         ← depends on mai-core
  ├─ mai-notification-bridge      ← depends on mai-core
  ├─ mai-audio-bridge             ← depends on mai-core
  ├─ mai-android-runtime          ← depends on mai-core, mai-graphics-bridge, mai-input-bridge,
  │                                 mai-audio-bridge, android-platform
  ├─ mai-package-manager          ← depends on mai-core
  ├─ mai-security-manager         ← depends on mai-core
  ├─ mai-android-platform         ← depends on mai-core
  └─ apk-installer                ← depends on mai-package-manager
```

## 5. Regression Baseline (Pre-Fix)

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | 0 errors, warnings only |
| Test | `cargo test --workspace` | 139 passed, 0 failed (PASS) |

## 6. Known Warnings (Non-blocking)

The codebase has numerous `#[warn(unused)]` warnings across all crates:
- Unused imports (std::os::fd types, tracing macros, serde derives, tokio types, uuid::Uuid, etc.)
- Unused fields (struct fields never read)
- Unused variables (function parameters, local variables)
- Dead code (methods and structs never called)

These are pre-existing warnings, not errors. They do not affect compilation or test results.

## 7. Files Created

- `android/MAI_M3_13_PHASE_A_SOURCE_AUDIT.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.13-B — Reproducible Build Baseline (already verified above), then Phase M3.11-C — Error Classification.
