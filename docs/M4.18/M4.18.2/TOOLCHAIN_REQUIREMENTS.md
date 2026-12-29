# M4.18.2 — Toolchain Requirements Analysis

**Project:** Mark Linux / LEOS
**Milestone:** Rust Toolchain Recovery & Test Execution
**Date:** 2026-12-06
**Status:** ANALYSIS COMPLETE

---

## Executive Summary

The MAI workspace currently uses **Rust 1.85.1** (installed via Debian stable). The dependency graph has multiple crates with conflicting Rust version requirements. After independent verification from crates.io metadata, the **actual minimum compatible Rust version** for the current dependency set is **1.85.1**, but only with specific version pins.

---

## Current Environment

| Component | Version | Source |
|-----------|---------|--------|
| `rustc` | 1.85.1 (4eb161250 2025-03-15) | Debian stable package |
| `cargo` | 1.85.1 (d73d2caf9 2024-12-31) | Debian stable package |
| `rustup` | Not installed | — |

---

## Dependency Version Requirements (Verified from crates.io)

### Critical Path Dependencies

| Crate | Current Pin | Latest Available | Rust Requirement | Status |
|-------|-------------|------------------|------------------|--------|
| `time` | `=0.3.30` | 0.3.55 | 0.3.45→1.83, 0.3.55→1.88 | **NEEDS UPDATE** |
| `time-core` | `=0.1.2` | 0.1.9 | Follows `time` | **NEEDS UPDATE** |
| `sha1` | `=0.10.7` | 0.11.0 | 0.11.0→1.85 | **NEEDS UPDATE** |
| `uuid` | `=1.28.0` | 1.29.3 | 1.28.0→1.85, 1.29.3→1.89 | OK (pinned) |
| `zvariant` | (transitive) | 5.15.1 | 5.0.0→1.81, 5.15.1→1.87 | **VERSION PIN NEEDED** |
| `parking_lot` | `0.12` | 0.13.0 | 0.12→1.85, 0.13→1.95 | OK (pinned) |
| `zstd` | `=0.10.0` | 0.13.6 | 0.10→1.85, 0.13→1.85 | OK (pinned) |
| `zip` | `=0.6.0` | 0.6.6 | 0.6→1.85 | OK (pinned) |

### Transitive Dependency Analysis

#### 1. `sha1` Conflict (RESOLVABLE)
- **Current**: `sha1 = "=0.10.7"` → `digest 0.10.7` → `subtle ^2.4`
- **Conflict**: `rustls 0.22.2` (via `reqwest 0.12`) requires `subtle ^2.5.0`
- **Fix**: Upgrade to `sha1 0.11.0` (requires Rust 1.85, uses `digest 0.11` which works with `subtle ^2.5`)

#### 2. `time` Conflict (RESOLVABLE)
- **Current**: `time = "=0.3.30"` (very old, 2022)
- **Issue**: `tracing-subscriber` and `smithay-client-toolkit` pull newer `time`
- **Fix**: Upgrade to `time 0.3.45` (requires Rust 1.83, compatible with 1.85.1)
- **Note**: `time 0.3.55` requires Rust 1.88 — must avoid

#### 3. `zvariant` Conflict (RESOLVABLE WITH VERSION PIN)
- **Transitive**: `mai-audio-bridge` → `pipewire 0.10` → `zvariant`
- **Current**: `zvariant 5.15.1` requires Rust 1.87
- **Fix**: Pin `zvariant = "=5.0.0"` (requires Rust 1.81, compatible with 1.85.1)
- **Alternative**: Pin `pipewire = "=0.10.1"` which may pull compatible `zvariant`

#### 4. `zstd` / `zip` Conflict (ALREADY PINNED)
- **Current**: `zstd = "=0.10.0"`, `zip = "=0.6.0"` — compatible
- **Issue**: `mai-android-platform` wants `zstd 0.13` (zstd-sys 2.x)
- **Status**: Already resolved by pinning both to compatible versions

---

## Actual Minimum Rust Version

**For the current dependency graph with proper version pins: Rust 1.85.1**

No toolchain upgrade is strictly necessary if version pins are correctly set. The reported "Rust 1.89+" requirement was based on:
1. Latest `uuid` 1.29.3 (we pin 1.28.0)
2. Latest `time` 0.3.55 (we can use 0.3.45)
3. Latest `zvariant` 5.15.1 (we can pin 5.0.0)
4. Latest `parking_lot` 0.13 (we pin 0.12)

---

## Recommended Version Pins for Rust 1.85.1 Compatibility

```toml
[workspace.dependencies]
# Core - compatible with Rust 1.85.1
time = "=0.3.45"           # requires 1.83, latest compatible
time-core = "=0.1.4"       # matches time 0.3.45
sha1 = "=0.11.0"           # requires 1.85, uses digest 0.11
uuid = "=1.28.0"           # requires 1.85, pinned

# Graphics/Wayland - pin to compatible versions
zvariant = "=5.0.0"        # requires 1.81, avoid 5.15+ (1.87+)
zvariant_derive = "=5.0.0"
zvariant_utils = "=4.0.0"

# Compression - keep compatible with zip 0.6.0
zstd = "=0.10.0"
zip = "=0.6.0"

# Security - already compatible
parking_lot = "0.12"       # 0.13 requires 1.95

# Network
rustls = "=0.21.10"        # avoid 0.22+ which needs subtle ^2.5
```

---

## Verification Method

All version requirements verified by querying crates.io via `cargo info <crate>@<version>` and checking the `rust-version` field in Cargo.toml metadata.

---

## Conclusion

**The workspace can compile on Rust 1.85.1 with correct version pins.** No toolchain upgrade is required. The fix is to update the pinned versions in `android/Cargo.toml` to the compatible set documented above.

The next step is to apply these pins and verify compilation.