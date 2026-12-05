# MAI M3.16 Regression Results

**Status:** SOURCE LEVEL COMPLETE — RUNTIME LEVEL BLOCKED  
**Date:** 2026-11-21

---

## 1. Regression Test Results (Source Level)

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, 0 errors (PASS) |
| Test | `cargo test --workspace` | **139 passed, 0 failed** (PASS) |
| Android Agent aarch64 | NDK r27c clang++ | Compiles and links (PASS) |
| Android Agent x86_64 | NDK r27c clang++ | Compiles and links (PASS) |

---

## 2. Test Results by Crate

| Crate | Tests | Passed | Failed |
|-------|-------|--------|--------|
| mai-core | 6 | 6 | 0 |
| mai-window-bridge | 7 | 7 | 0 |
| mai-input-bridge | 13 | 13 | 0 |
| mai-graphics-bridge | 60 | 60 | 0 |
| mai-clipboard-bridge | 15 | 15 | 0 |
| mai-notification-bridge | 0 | 0 | 0 |
| mai-audio-bridge | 15 | 15 | 0 |
| mai-android-runtime | 11 | 11 | 0 |
| mai-package-manager | 7 | 7 | 0 |
| mai-security-manager | 0 | 0 | 0 |
| apk-installer | 7 | 7 | 0 |
| **Total** | **139** | **139** | **0** |

---

## 3. Cross-Compilation Verification

### aarch64-linux-android35

| Component | Compile | Link | Binary |
|-----------|---------|------|--------|
| agent_main.cpp | PASS | PASS | mai_android_agent_arm64 |
| agent_owned_buffer_source.cpp | PASS | PASS | |
| image_reader_buffer_source.cpp | PASS | PASS | |
| fd_extractor.cpp | PASS | PASS | |
| mai_protocol.cpp | PASS | PASS | |
| agent_lifecycle.cpp | PASS | PASS | |

Binary: ELF 64-bit LSB pie executable, ARM aarch64, Android 35, NDK r27c

### x86_64-linux-android35

| Component | Compile | Link | Binary |
|-----------|---------|------|--------|
| agent_main.cpp | PASS | PASS | mai_android_agent_x86_64 |
| agent_owned_buffer_source.cpp | PASS | PASS | |
| image_reader_buffer_source.cpp | PASS | PASS | |
| fd_extractor.cpp | PASS | PASS | |
| mai_protocol.cpp | PASS | PASS | |
| agent_lifecycle.cpp | PASS | PASS | |

Binary: ELF 64-bit LSB pie executable, x86-64, Android 35, NDK r27c

---

## 4. Runtime-Level Tests (Not Executed)

| Test | Reason |
|------|--------|
| Android container startup | VM not booting to multi-user.target |
| Binder device verification | Kernel modules not loaded |
| Waydroid container start | No Android userspace |
| APK installation | No container |
| Application launch | No Android runtime |
| DMA-BUF fd transfer | No agent running |
| Graphics presentation | No compositor running |
| Hyprland session | Not started |

---

## 5. Files Created

- `android/MAI_M3_16_REGRESSION_RESULTS.md` — this document

No source code changes.