---
name: rust-performance
description: Rust performance analysis and memory optimization procedures for Mark Linux.
---

# Rust Performance Skill

## Purpose

Actionable procedures for analyzing and optimizing Rust performance and memory usage in Mark Linux.

## When to invoke

Use when the task involves performance-critical paths, memory consumption analysis, or allocation reduction.

## Procedures

### 1. Identify allocation hotspots

Search for `.clone()`, `.to_string()`, `Box::new`, and `Vec::new` in performance-sensitive crates:

```powershell
grep -rn '\.clone\(\)' H:\LinuxOSbykrlmrk\core\hardware-detect\src
```

### 2. Review error handling for panics

Search for `.unwrap()` and `.expect()` in library crates:

```powershell
grep -rn '\.unwrap\(\)' H:\LinuxOSbykrlmrk\shared\system-backend\src
```

### 3. Check for unnecessary allocations in hot loops

Review loops and frequently-called functions for heap allocations that could be stack-allocated or reused.

### 4. Build release profile for benchmarking

The root `Cargo.toml` defines `[profile.release]` with `lto = true`, `codegen-units = 1`, `opt-level = 3`, `strip = true`, `panic = "abort"`.

```powershell
cargo build --release --package <crate-name>
```

### 5. Run clippy for performance lints

```powershell
cargo clippy --workspace --all-targets
```

## Constraints

- Mark Linux prioritizes resource efficiency; every allocation matters.
- Do not optimize without identifying a real hotspot first.
- Report actual measurements, not assumptions.

## Output

Report identified hotspots, evidence, and recommended changes with file:line references.
