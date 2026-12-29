# M4.18.3 — Rust Version Verification Report

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Previous Milestone:** M4.18.2  
**Date:** 2026-12-06  
**Status:** VERIFICATION COMPLETE

---

## Executive Summary

The MAI workspace currently uses **Rust 1.85.1** (installed via Debian stable package). The workspace has **fundamental dependency version conflicts** that prevent compilation with this toolchain version. The core issue is that workspace dependency pins in `[workspace.dependencies]` do not apply to transitive dependencies, causing the resolver to select incompatible versions.

**Key Finding:** A Rust toolchain upgrade to **≥ 1.89** is the only practical resolution. Attempting to pin all transitive dependencies for Rust 1.85.1 compatibility is impractical due to Cargo's resolver behavior.

---

## Current Environment

| Component | Version | Source |
|-----------|---------|--------|
| `rustc` | 1.85.1 (4eb161250 2025-03-15) | Debian stable package |
| `cargo` | 1.85.1 (d73d2caf9 2024-12-31) | Debian stable package |
| `rustup` | Not installed | — |

---

## Dependency Conflict Analysis (Verified)

### 1. `time` Crate Conflict (CRITICAL)

| Version | Rust Requirement | Source |
|---------|------------------|--------|
| 0.3.55 (resolved) | **1.88.0** | `tracing-subscriber` → `time`, `smithay-client-toolkit` → `time` |
| 0.3.45 (pinned) | 1.83.0 | Workspace pin ignored for transitive deps |

**Root Cause:** `tracing-subscriber` (in `mai-core`, `mai-graphics-bridge`, etc.) and `smithay-client-toolkit` (in Wayland crates) depend on `time` without version constraints. Cargo's resolver (resolver = "2") ignores workspace pins for transitive dependencies.

**Resolved Version:** `time@0.3.55` (requires Rust 1.88.0)

### 2. `uuid` Crate Conflict (CRITICAL)

| Version | Rust Requirement | Source |
|---------|------------------|--------|
| 1.28.0 (pinned) | **1.89.0** | Workspace pin to `=1.28.0` |
| 1.26.0 | 1.85.0 | Compatible alternative |

**Root Cause:** The pinned version `uuid = "=1.28.0"` requires Rust 1.89.0, which is incompatible with Rust 1.85.1.

**Solution:** Pin to `uuid = "=1.26.0"` (requires Rust 1.85.0)

### 3. `zvariant` Crate Conflict (HIGH)

| Version | Rust Requirement | Source |
|---------|------------------|--------|
| 5.15.1 (resolved) | 1.87 | `pipewire 0.10` → `zvariant` |
| 5.9.0 | 1.85 | Compatible alternative |
| 5.0.0 (pinned) | 1.81 | Workspace pin ignored for transitive deps |

**Resolved Version:** `zvariant@5.15.1` (requires Rust 1.87)

### 4. `sha1` / `subtle` Conflict (HIGH)

| Crate | Version | Rust Requirement | Conflict |
|-------|---------|------------------|----------|
| `sha1` | 0.10.7 (pinned) | 1.85 | `rustls 0.22+` needs `subtle ^2.5` |
| `sha1` | 0.11.0 | 1.85 | `digest 0.11` needs `subtle ^2.5` |

**Resolution:** Upgrade to `sha1 0.11.0` which uses `digest 0.11` compatible with `subtle ^2.5`

### 5. `libloading` Crate Conflict (MEDIUM)

| Version | Rust Requirement |
|---------|------------------|
| 0.8.9 (resolved) | 1.88.0 |

---

## Minimum Rust Version Requirements

| Scenario | Minimum Rust Version | Feasibility |
|----------|---------------------|-------------|
| **With current pins + transitive deps** | 1.89.0 | Current blockers |
| **With optimal pins for 1.85.1** | 1.85.1 | Impractical (transitive deps ignore pins) |
| **With Rust 1.89+ toolchain** | 1.89.0 | **RECOMMENDED** - all deps compatible |

---

## Cargo Resolver Behavior Analysis

**Critical Finding:** Cargo's resolver (resolver = "2") has these behaviors that prevent pin-based compatibility:

1. **Workspace pins don't apply to transitive dependencies** - Only direct workspace dependencies respect `[workspace.dependencies]` pins
2. **Optional dependencies are always resolved** - Even with `--no-default-features`, optional deps are resolved
3. **Workspace members are resolved together** - `cargo check -p crate` still resolves entire workspace

**Evidence:**
- `time = "=0.3.45"` pin ignored → resolver selects 0.3.55
- `uuid = "=1.28.0"` pin honored but requires Rust 1.89
- `zvariant = "=5.0.0"` pin ignored → resolver selects 5.15.1
- `sha1 = "=0.10.7"` pin causes `subtle` conflict with `rustls 0.22+`

---

## Verification Commands Run

```bash
# Current toolchain
rustc --version
# rustc 1.85.1 (4eb161250 2025-03-15)

# Dependency tree analysis
cargo tree -p time
cargo tree -i uuid
cargo tree -p zvariant

# Version requirement verification
cargo info time@0.3.45    # rust-version: 1.83.0
cargo info time@0.3.55    # rust-version: 1.88.0
cargo info uuid@1.26.0    # rust-version: 1.85.0
cargo info uuid@1.28.0    # rust-version: 1.89.0
cargo info zvariant@5.9.0 # rust-version: 1.85
cargo info zvariant@5.15.1# rust-version: 1.87
```

---

## Conclusion

**The workspace cannot compile on Rust 1.85.1 due to Cargo's resolver behavior with transitive dependencies.** The only practical resolution is to **upgrade the Rust toolchain to ≥ 1.89**.

**Recommended Action:** Install Rust 1.89+ via rustup (project-scoped) and use `rust-toolchain.toml` for project-scoped toolchain selection.

**Proposed Toolchain:** Rust 1.89.0 (stable)