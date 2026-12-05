# MAI M3.17.11 — Source Regression

**Status:** COMPLETE  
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

| Component | Compile | Link |
|-----------|---------|------|
| All agent source files | PASS | PASS |

Binary: ELF 64-bit LSB pie executable, ARM aarch64, Android 35

### x86_64-linux-android35

| Component | Compile | Link |
|-----------|---------|------|
| All agent source files | PASS | PASS |

Binary: ELF 64-bit LSB pie executable, x86-64, Android 35

---

## 4. No Regressions Introduced

No source code changes were made during M3.17 that affect the Rust workspace or Android agent. All M3.17 changes were to:
- VM configuration (VMX file)
- Guest initramfs configuration (mkinitcpio.conf)
- Guest initramfs image (regenerated)
- Guest boot files (copied to EFI partition)
- Guest SSH configuration (sshd_config)
- Guest modules-load.d (vmware.conf)

The 139-test baseline remains intact.

---

## 5. Files Created

- `android/MAI_M3_17_11_REGRESSION.md` — this document

No source code changes.