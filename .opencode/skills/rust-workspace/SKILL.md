---
name: rust-workspace
description: Rust workspace development procedures for the Mark Linux Cargo workspace.
---

# Rust Workspace Skill

## Purpose

Actionable procedures for developing within the Mark Linux Rust Cargo workspace at `H:\LinuxOSbykrlmrk`.

## When to invoke

Use when the task involves adding, modifying, or verifying Rust code in the Mark Linux workspace.

## Procedures

### 1. Inspect workspace structure

Read the root `Cargo.toml` to identify workspace members and dependency versions:

```powershell
Get-Content H:\LinuxOSbykrlmrk\Cargo.toml
```

Note which crates are core services (no GTK4), storage crates, shared libraries, and desktop components (GTK4).

### 2. Verify a crate compiles

```powershell
cargo check --package <crate-name>
```

For the whole workspace:

```powershell
cargo check --workspace
```

### 3. Run formatting check

```powershell
cargo fmt --all -- --check
```

### 4. Run clippy

```powershell
cargo clippy --workspace
```

### 5. Run tests

```powershell
cargo test --workspace
```

For a single crate:

```powershell
cargo test --package <crate-name>
```

### 6. Add a dependency (only when necessary)

1. Confirm the dependency is not already in `[workspace.dependencies]`.
2. Add it to the root `Cargo.toml` workspace.dependencies with a pinned version.
3. Add it to the individual crate's `Cargo.toml` `[dependencies]`.
4. Run `cargo check --workspace` to verify.

## Constraints

- Use dependency versions declared in the root `Cargo.toml`.
- Do not add a crate unless it solves a concrete problem.
- Handle errors explicitly; avoid `.unwrap()` in library code.

## Output

Report files changed, commands run, and actual results (pass/fail with output).
