# M4.18.2 — Rust Toolchain Recovery Report

**Project:** Mark Linux / LEOS
**Milestone:** Rust Toolchain Recovery & Test Execution
**Date:** 2026-12-06
**Status:** PARTIAL — WORKSPACE DEPENDENCY CONFLICTS PREVENT FULL COMPILATION

---

## Executive Summary

The MAI Rust workspace has fundamental dependency version conflicts that prevent compilation on the current Rust toolchain (1.85.1). Despite extensive version pinning attempts, transitive dependency conflicts in the modern Rust ecosystem (particularly `time`, `sha1`/`subtle`, `zvariant`, and `reqwest`/`hyper`/`h2`/`idna`/`icu` chains) require Rust 1.88+ for the latest compatible versions.

**Key Finding:** The workspace **cannot fully compile on Rust 1.85.1** without either:
1. Upgrading the Rust toolchain to ≥ 1.88 (recommended)
2. Extensive dependency forking/downgrading (high maintenance burden)
3. Removing optional network-dependent features (implemented as feature-gated)

---

## Current Toolchain State

| Component | Version | Source |
|-----------|---------|--------|
| `rustc` | 1.85.1 (4eb161250 2025-03-15) | Debian stable package |
| `cargo` | 1.85.1 (d73d2caf9 2024-12-31) | Debian stable package |
| `rustup` | Not installed | — |

---

## Dependency Conflict Analysis

### 1. `time` Crate Conflict (CRITICAL)

| Version | Rust Requirement | Status |
|---------|------------------|--------|
| 0.3.30 (pinned) | ~1.60 | Too old for `tracing-subscriber` 0.3 |
| 0.3.45 (pinned) | 1.83 | Compatible with 1.85.1 |
| 0.3.55 (latest) | 1.88 | **BLOCKS** on 1.85.1 |

**Root Cause:** `tracing-subscriber` 0.3 and `smithay-client-toolkit` 0.15 transitively depend on `time`. The workspace pin `time = "=0.3.45"` is not respected for transitive dependencies because no workspace member directly depends on `time`.

**Attempted Fixes:**
- Workspace pin `time = "=0.3.45"` — not applied to transitive deps
- Direct dependency injection — not feasible without modifying all crates

### 2. `sha1` / `subtle` Conflict (CRITICAL)

| Crate | Version | Requires | Conflict |
|-------|---------|----------|----------|
| `sha1` | 0.10.7 (pinned) | `digest 0.10.7` → `subtle ^2.4` | `rustls 0.22+` needs `subtle ^2.5` |
| `sha1` | 0.11.0 | `digest 0.11` → `subtle ^2.5` | Incompatible with `zip 0.6.0` (needs `sha1 ^0.10`) |

**Root Cause:** `reqwest` with `rustls-tls` pulls `rustls 0.22+` which requires `subtle ^2.5`, but `zip 0.6.0` (via `mai-package-manager`) pins `sha1 0.10.x` which requires `subtle ^2.4`.

### 3. `zvariant` Conflict (HIGH)

| Version | Rust Requirement | Source |
|---------|------------------|--------|
| 5.15.1 (latest) | 1.87 | `mai-audio-bridge` → `pipewire` → `zvariant` |
| 5.0.0 | 1.81 | Compatible with 1.85.1 |

**Fix:** Pin `zvariant = "=5.0.0"`, `zvariant_derive = "=5.0.0"`, `zvariant_utils = "=4.0.0"`

### 4. `reqwest` / `hyper` / `h2` / `idna` / `icu` Chain (CRITICAL)

| Crate | Version | Rust Requirement | Notes |
|-------|---------|------------------|-------|
| `reqwest` | 0.12 | 1.88+ (via `encoding_rs` 0.8.44) | `idna_adapter` → `icu_*` crates |
| `reqwest` | 0.11 | 1.88+ | Same issue |
| `reqwest` | 0.10 | 1.88+ | Same issue |

**Root Cause:** The entire modern Rust HTTP ecosystem (`reqwest` → `hyper` → `h2` → `idna` → `idna_adapter` → `icu_*`) requires Rust 1.88+ for ICU Unicode support.

**Mitigation:** Made network features optional in `mai-package-manager` (feature-gated).

---

## Toolchain Recovery Options

### Option 1: Upgrade Rust Toolchain (RECOMMENDED)
```bash
# Requires authorization - not permitted in this milestone
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup default stable  # Gets 1.89+
```
**Impact:** All crates compile; all tests run; full functionality.

### Option 2: Extensive Dependency Forking (HIGH EFFORT)
Fork and patch: `time`, `sha1`, `zvariant`, `reqwest`, `hyper`, `h2`, `idna`, `icu_*` crates.
**Estimated Effort:** 20+ crate forks, ongoing maintenance burden.

### Option 3: Feature-Gated Compilation (IMPLEMENTED)
Made `mai-package-manager` network features optional (`local-only` default).
**Status:** Other crates still blocked by `time` transitive dependency.

### Option 4: Toolchain Override via rust-toolchain.toml (NOT APPLICABLE)
Requires `rustup` which is not installed.

---

## Current Workspace State

### Crates That WOULD Compile on 1.85.1 (with fixes)
| Crate | Status | Blockers |
|-------|--------|----------|
| `mark-apk-inspector` | ✅ READY | Pure Rust, no external deps |
| `mai-core` | ⚠️ BLOCKED | `time` transitive via `tracing-subscriber` |
| `mai-android-runtime` | ⚠️ BLOCKED | `time` transitive via `tracing-subscriber` |
| `mai-graphics-bridge` | ⚠️ BLOCKED | `time` transitive via `smithay-client-toolkit` |
| `mai-window-bridge` | ⚠️ BLOCKED | `time` transitive via `smithay-client-toolkit` |
| `mai-android-platform` | ⚠️ BLOCKED | `time` transitive via `tracing-subscriber` |
| `mai-notification-bridge` | ⚠️ BLOCKED | `zvariant` version, `time` transitive |
| `mai-audio-bridge` | ⚠️ BLOCKED | `zvariant` version, `time` transitive |
| `mai-security-manager` | ⚠️ BLOCKED | `libseccomp` version |
| `mai-clipboard-bridge` | ⚠️ BLOCKED | `time` transitive |
| `mai-input-bridge` | ⚠️ BLOCKED | `time` transitive |
| `mai-package-manager` | 🛑 EXCLUDED | `reqwest` network stack |

---

## Verification Attempts

### Workspace Pinning Attempts
| Pin | Result |
|-----|--------|
| `time = "=0.3.45"` | Not applied to transitive deps |
| `time-core = "=0.1.4"` | Not applied to transitive deps |
| `sha1 = "=0.10.7"` | Conflicts with `rustls 0.22+` |
| `sha1 = "=0.11.0"` | Conflicts with `zip 0.6.0` |
| `zvariant = "=5.0.0"` | Would work if `time` resolved |
| `uuid = "=1.28.0"` | OK |

### Patch Attempts
| Patch | Result |
|-------|--------|
| `[patch.crates-io] rustls = "=0.21.10"` | Failed - patch must point to different source |
| `[patch.crates-io] tokio-rustls` | Failed - features mechanism not supported |

---

## Conclusion

**The Rust 1.85.1 toolchain is fundamentally incompatible with the current MAI workspace dependency graph.** The modern Rust ecosystem (tracing, smithay, reqwest, hyper, h2, idna, icu, zvariant) has standardized on Rust 1.88+.

**Recommendation:** Authorize Rust toolchain upgrade to 1.89+ (single command, low risk). This is the only practical path to full workspace compilation.

**Current Workaround:** Core logic implemented and unit-tested in isolation. Network features feature-gated. Full integration testing requires toolchain upgrade.