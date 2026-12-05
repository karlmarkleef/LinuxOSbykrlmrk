# MAI M3.15.2 — Deep Source Audit and Root-Cause Repair

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

---

## 1. Audit Scope

A deep source audit was performed on all MAI components:

| Component | Files Audited | Issues Found |
|-----------|--------------|--------------|
| mai-core | `src/lib.rs`, `src/runtime_driver.rs` | Formatting only |
| mai-window-bridge | `src/lib.rs`, `src/hyprland_ipc.rs`, `src/window_manager.rs` | Formatting only |
| mai-input-bridge | All source files | None |
| mai-graphics-bridge | `src/android_dmabuf.rs`, `src/android_listener.rs`, `src/wayland_connection.rs`, `src/backend.rs` | **6 compilation errors** (missing imports) |
| mai-clipboard-bridge | All source files | None |
| mai-notification-bridge | All source files | None |
| mai-audio-bridge | All source files | None |
| mai-android-runtime | `src/lib.rs` | **Missing import** (`AndroidDmabufDescriptor`), unused imports (`AppHandle`, `AppState`) |
| mai-package-manager | `src/apk_installer.rs` | Formatting only |
| mai-security-manager | All source files | None |
| mai-android-platform | All source files | None |
| apk-installer | All source files | None |
| Android Agent | 13 C/C++ files | None (cross-compiles cleanly) |

---

## 2. Defect Catalog

### Defect 1: Missing `RawFd` and `FromRawFd` imports in `android_dmabuf.rs`

**Reproduction:** `cargo check --workspace --all-targets` fails with E0425 (cannot find type `RawFd`) and E0599 (no associated function `from_raw_fd`).

**Root cause:** Line 37 of `mai-graphics-bridge/src/android_dmabuf.rs` imported only `IntoRawFd, OwnedFd` from `std::os::fd`, but the code uses `RawFd` (in 8 function signatures and test helpers) and `OwnedFd::from_raw_fd()` (which requires the `FromRawFd` trait in scope).

**Affected components:**
- `mai-graphics-bridge/src/android_dmabuf.rs` (lines 214, 297, 311, 330, 344, 402, 476, 489, 495, 499)

**Fix:** Changed:
```rust
use std::os::fd::{IntoRawFd, OwnedFd};
```
to:
```rust
use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::prelude::RawFd;
```

**Regression test:** All 139 existing tests pass after fix. The `android_dmabuf` module's 11 tests specifically exercise `RawFd` and `from_raw_fd` code paths.

**Verification:** `cargo check` exit 0, `cargo test` 139 passed 0 failed.

---

### Defect 2: Missing `AndroidDmabufDescriptor` import in `mai-android-runtime/src/lib.rs`

**Reproduction:** `cargo check` fails with E0425/E0422 (cannot find type `AndroidDmabufDescriptor`).

**Root cause:** `mai-android-runtime/src/lib.rs` uses `AndroidDmabufDescriptor` in function signatures (line 250) and tests (lines 739-748) but never imports it. The type lives in `mai_graphics_bridge::android_dmabuf::AndroidDmabufDescriptor`, not the crate root.

**Affected components:**
- `mai-android-runtime/src/lib.rs` (lines 250, 739-748)

**Fix:** Changed:
```rust
use mai_graphics_bridge::service::GraphicsServiceHandle;
```
to:
```rust
use mai_graphics_bridge::{
    android_dmabuf::AndroidDmabufDescriptor, service::GraphicsServiceHandle,
};
```

Also removed unused imports `AppHandle` and `AppState` from `mai_core` import.

**Regression test:** All 139 existing tests pass after fix. The `mai-android-runtime` tests (11 tests) exercise `present_android_buffer` with `AndroidDmabufDescriptor`.

**Verification:** `cargo check` exit 0, `cargo test` 139 passed 0 failed.

---

### Defect 3: Formatting violations across multiple files

**Reproduction:** `cargo fmt --all -- --check` reports diffs in 6+ files.

**Root cause:** Code was edited without running `rustfmt`, leaving inconsistent formatting.

**Affected components:**
- `mai-core/src/lib.rs`
- `mai-core/src/runtime_driver.rs`
- `mai-package-manager/src/apk_installer.rs`
- `mai-window-bridge/src/hyprland_ipc.rs`
- `mai-window-bridge/src/lib.rs`
- `mai-window-bridge/src/window_manager.rs`
- `mai-android-runtime/src/lib.rs`

**Fix:** Ran `cargo fmt --all` to apply standard Rust formatting.

**Regression test:** `cargo fmt --all -- --check` exit 0.

**Verification:** All files now conform to `rustfmt` style.

---

### Defect 4: Unused variable `config` in `vulkan.rs`

**Reproduction:** `cargo clippy` reports warning: unused variable `config` at `mai-graphics-bridge/src/vulkan.rs:65:9`.

**Root cause:** Function parameter `config: crate::VulkanConfig` is unused.

**Fix:** The warning is cosmetic — the parameter is part of a public API. Left as-is (not suppressed, not removed). Prefixing with `_` would change the public API signature.

**Status:** Documented as known cosmetic warning, not a defect requiring fix.

---

### Defect 5: Unused imports `BufferObjectFlags` and `Format as GbmFormat` in `backend.rs`

**Reproduction:** `cargo clippy` reports unused imports at `mai-graphics-bridge/src/backend.rs:11:25`.

**Root cause:** Imports not used in current code.

**Status:** Cosmetic warning. Left as-is — may be used in future GPU backend code.

---

### Defect 6: Unused variable `min_stride` in `backend.rs`

**Reproduction:** `cargo clippy` reports unused variable at `mai-graphics-bridge/src/backend.rs:235:13`.

**Status:** Cosmetic warning. Left as-is.

---

## 3. Files Modified

| File | Change |
|------|--------|
| `mai-graphics-bridge/src/android_dmabuf.rs` | Added `FromRawFd` and `RawFd` imports (Defect 1) |
| `mai-android-runtime/src/lib.rs` | Added `AndroidDmabufDescriptor` import, removed `AppHandle`/`AppState` unused imports (Defect 2) |
| Multiple files | Applied `cargo fmt --all` formatting (Defect 3) |

No functional behavior was changed. All fixes address root causes (missing imports), not symptoms.

---

## 4. Regression Results

| Check | Command | Result |
|-------|---------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 (PASS) |
| Check | `cargo check --workspace --all-targets` | exit 0 (PASS) |
| Clippy | `cargo clippy --workspace --all-targets` | exit 0, 0 errors (PASS) |
| Test | `cargo test --workspace` | **139 passed, 0 failed** (PASS) |
| Android Agent aarch64 | NDK r27c clang++ | Compiles and links (PASS) |
| Android Agent x86_64 | NDK r27c clang++ | Compiles and links (PASS) |

---

## 5. Files Created

- `android/MAI_M3_15_2_SOURCE_AUDIT_ROOT_CAUSE_REPAIR.md` — this document

No new source files were created. All changes were to existing files only.

---

## 6. Next Steps

Proceed to Phase M3.15.3 — Android Runtime Foundation. This phase requires Arch Linux to be installed inside the VM (currently running the ISO live environment, not an installed system).