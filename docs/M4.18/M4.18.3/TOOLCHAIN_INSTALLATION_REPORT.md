# M4.18.3 — Toolchain Installation Report

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Previous Milestone:** M4.18.2  
**Date:** 2026-12-06  
**Status:** AWAITING AUTHORIZATION

---

## Executive Summary

Based on the `RUST_VERSION_VERIFICATION.md` analysis, the MAI workspace requires **Rust ≥ 1.89** due to transitive dependency conflicts that cannot be resolved through version pinning on Rust 1.85.1.

**Proposed Solution:** Install Rust 1.89.0 (stable) via rustup with a project-scoped toolchain configuration using `rust-toolchain.toml`.

---

## Proposed Toolchain

| Parameter | Value |
|-----------|-------|
| **Rust Version** | 1.89.0 (stable) |
| **Installation Method** | rustup (official Rust toolchain installer) |
| **Scope** | Project-scoped (via `rust-toolchain.toml`) |
| **Global Default** | Unchanged (Debian 1.85.1 remains system default) |

---

## Installation Plan

### Step 1: Install rustup
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
```

### Step 2: Install Rust 1.89.0
```bash
source "$HOME/.cargo/env"
rustup install 1.89.0
```

### Step 3: Create Project Toolchain Configuration
Create `H:\LinuxOSbykrlmrk\rust-toolchain.toml`:
```toml
[toolchain]
channel = "1.89.0"
components = ["rustfmt", "clippy"]
targets = ["x86_64-unknown-linux-gnu"]
```

### Step 4: Verify Installation
```bash
cd /mnt/h/LinuxOSbykrlmrk
rustc --version
cargo --version
```

---

## Resource Requirements

| Resource | Estimate |
|----------|----------|
| **Download Size** | ~300-500 MB (rustup + toolchain + components) |
| **Disk Space** | ~2-3 GB (toolchain + cargo cache + build artifacts) |
| **Network** | Required for initial download |
| **Time** | 5-15 minutes (depending on connection) |

---

## Files to be Modified/Created

| File | Action | Description |
|------|--------|-------------|
| `rust-toolchain.toml` | **CREATE** | Project-scoped toolchain configuration |
| `android/Cargo.toml` | **MODIFY** | Remove problematic pins, update compatible versions |
| `~/.rustup/` | **CREATE** | rustup toolchain directory (in WSL home) |
| `~/.cargo/` | **CREATE/UPDATE** | Cargo config and cache |

---

## Rollback Procedure

If the installation causes issues:

```bash
# Remove project toolchain config
rm H:\LinuxOSbykrlmrk\rust-toolchain.toml

# Remove installed toolchain (optional)
rustup uninstall 1.89.0

# Remove rustup entirely (if needed)
rustup self uninstall
```

The system-wide Debian Rust 1.85.1 installation remains untouched.

---

## Authorization Required

**STOP - EXPLICIT AUTHORIZATION REQUIRED BEFORE PROCEEDING**

The installation will:
1. Download and install rustup (~50 MB)
2. Download and install Rust 1.89.0 toolchain (~300-500 MB)
3. Create a project-scoped toolchain configuration file
4. Modify `android/Cargo.toml` to update dependency pins

**Please confirm authorization to proceed with the installation.**

---

## Post-Authorization Steps

Once authorized:
1. Execute installation commands
2. Create `rust-toolchain.toml`
3. Update `android/Cargo.toml` with corrected pins
4. Verify toolchain activation
5. Proceed to Phase 4: Workspace Compilation