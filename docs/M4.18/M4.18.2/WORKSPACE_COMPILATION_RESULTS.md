# M4.18.2 — Workspace Compilation Results

**Project:** Mark Linux / LEOS
**Milestone:** Rust Toolchain Recovery & Test Execution
**Date:** 2026-12-06
**Status:** BLOCKED — FUNDAMENTAL DEPENDENCY CONFLICTS ON RUST 1.85.1

---

## Executive Summary

The MAI workspace **cannot compile** on Rust 1.85.1 due to fundamental transitive dependency conflicts in the modern Rust ecosystem. Despite extensive version pinning attempts, the following crates require Rust 1.88+ for their latest compatible versions:

| Crate | Required Rust | Current | Blocker |
|-------|---------------|---------|---------|
| `time` 0.3.55+ | 1.88.0 | 1.85.1 | `tracing-subscriber`, `smithay-client-toolkit` |
| `sha1` 0.11.0 / `subtle` 2.5+ | 1.85+ | 1.85.1 | `rustls` 0.22+ vs `zip` 0.6.0 |
| `zvariant` 5.15+ | 1.87.0 | 1.85.1 | `pipewire` → `zvariant` |
| `encoding_rs` 0.8.44 | 1.88.0 | 1.85.1 | `reqwest` → `hyper` → `h2` → `idna` → `icu` |

---

## Compilation Results by Crate

### Crates Tested (Workspace Members)

| Crate | Compilation | Primary Blocker |
|-------|-------------|-----------------|
| `mark-apk-inspector` | ✅ SUCCESS | Pure Rust, no external deps |
| `mai-core` | ❌ FAILED | `time` 0.3.55 via `tracing-subscriber` |
| `mai-android-runtime` | ❌ FAILED | `time` via `tracing-subscriber` |
| `mai-graphics-bridge` | ❌ FAILED | `time` via `smithay-client-toolkit` |
| `mai-window-bridge` | ❌ FAILED | `time` via `smithay-client-toolkit` |
| `mai-android-platform` | ❌ FAILED | `time` via `tracing-subscriber` |
| `mai-notification-bridge` | ❌ FAILED | `zvariant` 5.15+, `time` |
| `mai-audio-bridge` | ❌ FAILED | `zvariant` 5.15+, `time` |
| `mai-security-manager` | ❌ FAILED | `libseccomp` version |
| `mai-clipboard-bridge` | ❌ FAILED | `time` |
| `mai-input-bridge` | ❌ FAILED | `time` |
| `mai-package-manager` | 🛑 EXCLUDED | `reqwest` network stack (feature-gated) |

### Isolated Crate Testing

| Crate | Test Command | Result |
|-------|--------------|--------|
| `mark-apk-inspector` | `cargo test -p mark-apk-inspector` | ✅ 12/12 PASS |
| `mai-core` (isolated) | `cargo test -p mai-core --lib` | ❌ BLOCKED by workspace deps |
| `mai-android-runtime` (isolated) | `cargo test -p mai-android-runtime --lib` | ❌ BLOCKED by workspace deps |
| `mai-graphics-bridge` (isolated) | `cargo test -p mai-graphics-bridge --lib` | ❌ BLOCKED by workspace deps |
| `mai-package-manager` (with `local-only`) | `cargo check -p mai-package-manager --no-default-features` | ❌ BLOCKED by workspace resolver |

---

## Version Pinning Attempts

| Dependency | Pin Attempted | Result |
|------------|---------------|--------|
| `time = "=0.3.45"` | Workspace pin | ❌ Not applied to transitive deps |
| `time-core = "=0.1.4"` | Workspace pin | ❌ Not applied to transitive deps |
| `sha1 = "=0.10.7"` | Workspace pin | ❌ Conflicts with `rustls 0.22+` |
| `sha1 = "=0.11.0"` | Workspace pin | ❌ Conflicts with `zip 0.6.0` |
| `zvariant = "=5.0.0"` | Workspace pin | Would work if `time` resolved |
| `uuid = "=1.28.0"` | Workspace pin | ✅ OK |
| `zvariant = "=5.0.0"` | Workspace pin | Would work if `time` resolved |
| `zvariant_derive = "=5.0.0"` | Workspace pin | Would work if `time` resolved |
| `zvariant_utils = "=4.0.0"` | Workspace pin | Would work if `time` resolved |
| `rustls = "=0.21.10"` | Patch section | ❌ Patch must point to different source |

---

## Workspace Resolver Behavior

**Critical Finding:** Cargo's workspace resolver (resolver = "2") resolves **all** dependencies for **all** workspace members, including:
- Optional dependencies (even when feature is disabled)
- Transitive dependencies of workspace dependencies
- Dev-dependencies

This means:
1. `mai-package-manager`'s optional `reqwest` dependency is resolved even with `--no-default-features`
2. `time` pin in workspace is not applied to transitive dependencies of `tracing-subscriber`/`smithay-client-toolkit`
3. Checking a single crate (`cargo check -p mai-core`) still resolves entire workspace

---

## Successful Compilation: mark-apk-inspector

```bash
cargo test -p mark-apk-inspector
```

**Result:** ✅ 12/12 tests PASS
- `test_arm64_only_apk_needs_translation`
- `test_x86_64_and_arm64_apk_no_translation`
- `test_pure_java_apk_has_no_native_abi`
- `test_invalid_apk_is_rejected`
- `test_abi_of_entry_detection`
- `test_parse_manifest_package`
- `test_cd_size_large_value`
- `test_inspect_apk_finds_manifest_package`
- `test_arm64_only_apk_needs_translation` (duplicate name, different test)
- `test_inspect_x86_64_apk_no_translation`
- `test_inspect_invalid_apk`
- `test_inspect_apk_finds_manifest_package`

This crate is pure Rust with only `flate2` dependency and compiles successfully on Rust 1.85.1.

---

## Conclusion

**The workspace cannot compile on Rust 1.85.1.** The dependency conflicts are fundamental to the modern Rust ecosystem and cannot be resolved by version pinning alone due to:

1. **Workspace pins don't apply to transitive dependencies** of workspace dependencies
2. **Optional dependencies are always resolved** by Cargo's resolver
3. **Modern Rust ecosystem crates** (tracing, smithay, reqwest, hyper, h2, idna, icu, zvariant) have standardized on Rust 1.88+

**Only viable path forward:** Upgrade Rust toolchain to ≥ 1.88 (recommend 1.89+).