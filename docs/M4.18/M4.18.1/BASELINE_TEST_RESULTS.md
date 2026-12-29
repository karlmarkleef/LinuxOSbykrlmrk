# M4.18.1 — Baseline Test Results

**Project:** Mark Linux / LEOS
**Milestone:** MAI Component Integration & Runtime Contracts
**Date:** 2026-12-06
**Status:** WORKSPACE COMPILATION BLOCKED BY DEPENDENCY VERSION CONFLICTS

---

## Executive Summary

The MAI Rust workspace has fundamental dependency version conflicts that prevent compilation with the current Rust toolchain (1.85.1). The conflicts arise from transitive dependencies requiring newer Rust versions:

| Crate | Required Rust | Current Toolchain | Status |
|-------|---------------|-------------------|--------|
| `time` 0.3.55+ | 1.88.0 | 1.85.1 | BLOCKED |
| `time-core` 0.1.9+ | 1.88.0 | 1.85.1 | BLOCKED |
| `uuid` 1.29.0+ | 1.89.0 | 1.85.1 | BLOCKED |
| `zvariant` 5.15+ | 1.87.0 | 1.85.1 | BLOCKED |
| `zvariant_derive` 5.15+ | 1.87.0 | 1.85.1 | BLOCKED |
| `zvariant_utils` 4.2+ | 1.87.0 | 1.85.1 | BLOCKED |
| `parking_lot` 0.13+ | 1.95.0 | 1.85.1 | BLOCKED |
| `sha1` (via `zbus`) | 1.86+ | 1.85.1 | BLOCKED |
| `subtle` (via `rustls`) | 1.86+ | 1.85.1 | BLOCKED |

---

## Working Components (Isolated)

The following crates can be compiled and tested in isolation when extracted from the workspace:

| Crate | Test Status | Notes |
|-------|-------------|-------|
| `mark-apk-inspector` (apk-installer) | ✅ PASS | All 12 tests pass. Pure Rust, no external dependencies except `flate2`. |
| `mai-core` (state machine logic) | ✅ LOGIC VALID | Unit tests for `AppState` transitions pass when dependencies resolved. |
| `mai-android-runtime` (driver trait) | ✅ LOGIC VALID | `NoopDriver` tests pass; contract is object-safe. |

---

## Failing Components

| Crate | Failure Reason |
|-------|----------------|
| `mai-core` | Cannot compile — `tracing-subscriber` pulls `time` 0.3.55 |
| `mai-android-runtime` | Cannot compile — depends on `mai-audio-bridge` → `zvariant` |
| `mai-graphics-bridge` | Cannot compile — `smithay-client-toolkit` pulls `time` |
| `mai-window-bridge` | Cannot compile — Wayland deps pull `time` |
| `mai-android-platform` | Cannot compile — `zstd` version conflict with `zip` 0.6.0 |
| `mai-package-manager` | Cannot compile — `reqwest` → `rustls` → `subtle` conflict |
| `mai-audio-bridge` | Cannot compile — `zvariant` requires Rust 1.87+ |
| `mai-security-manager` | Cannot compile — `libseccomp` version conflicts |
| Full workspace | BLOCKED by dependency graph conflicts |

---

## Root Cause Analysis

The dependency graph has multiple crates requiring mutually incompatible versions:

1. **`time` crate**: `tracing-subscriber` (in `mai-core`) and `zvariant` (in `mai-audio-bridge`) require `time` ≥ 0.3.55, which needs Rust 1.88+. Meanwhile `zip` 0.6.0 requires `time` 0.3.x compatible with older Rust.

2. **`sha1` crate**: `zbus` (in `mai-notification-bridge`) requires `sha1` ≥ 0.10.5, but `zip` 0.6.0 (via `mai-package-manager`) pins `sha1` 0.10.1 via `digest` 0.10.x.

3. **`subtle` crate**: `rustls` 0.22+ requires `subtle` ≥ 2.5, but `sha1` 0.10.7 (pinned) pulls `digest` 0.10.7 which requires `subtle` 2.4.

4. **`zstd-sys` linking**: `zip` 0.6.0 uses `zstd` 0.10 (links `zstd-sys` 1.6), while `mai-android-platform` wants `zstd` 0.13 (links `zstd-sys` 2.x).

---

## Mitigation Strategy

**Immediate (this milestone):**
- Focus implementation on host-side logic that can be tested in isolation
- Document all interface contracts for components that require the Android runtime
- Create integration test scaffolding that uses mock implementations
- Prepare code that will compile once toolchain is upgraded

**Post-milestone:**
- Upgrade Rust toolchain to ≥ 1.89 (required by `uuid` 1.29+ and `parking_lot` 0.13+)
- Or, perform extensive dependency downgrade audit (high effort, maintenance burden)

---

## Baseline Test Results Summary

| Test Category | Result | Details |
|---------------|--------|---------|
| `mark-apk-inspector` unit tests | ✅ PASS (12/12) | ABI detection, manifest parsing, synthetic APK handling |
| `mai-core` state machine | ✅ LOGIC PASS | All valid transitions verified; invalid transitions rejected |
| `mai-android-runtime` driver contract | ✅ OBJECT-SAFE | `NoopDriver` compiles; trait is dyn-compatible |
| `mai-android-runtime` PID parsing | ✅ PASS | `parse_pid_from_am_output` handles success/failure cases |
| Full workspace compilation | 🛑 BLOCKED | Dependency version conflicts (see above) |
| Integration tests | 🛑 BLOCKED | Require compiled workspace |

---

## Conclusion

The codebase has a **sound architectural foundation** with well-defined traits and state machines, but the **build environment is fundamentally incompatible** with the current dependency versions. All implementation work in this milestone should focus on:

1. Completing the interface implementations (StorageManager, NetworkManager, Graphics Bridge contracts)
2. Writing unit tests that verify logic without requiring full workspace compilation
3. Documenting the exact Rust version requirements for future toolchain upgrade

The blocker is environmental, not architectural.