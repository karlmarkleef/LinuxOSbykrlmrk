# CODING — Implementation Discipline for Mark Linux Rust Workspace

## Purpose

Adapt coding principles to the actual Mark Linux Rust workspace. The agent follows existing architecture, understands crate boundaries, makes minimal changes, and avoids speculative APIs.

## Before Implementing

1. Read the workspace `Cargo.toml` to understand crate structure and excluded members.
2. Read existing project instructions (`.opencode/`, project docs).
3. Understand the existing architecture and conventions.
4. Identify crate boundaries — do not cross them without understanding the dependency graph.
5. Inspect callers and downstream dependencies before changing interfaces.

## Implementation Discipline

- Make minimal, coherent changes.
- Follow existing project conventions (Rust idioms, error handling, naming).
- Avoid unnecessary rewrites.
- Preserve public interfaces unless changes are required.
- Keep unrelated files untouched.
- Reuse existing implementations where appropriate — do not reimplement what already exists.

## Rust-Specific Engineering Considerations

- Use workspace dependency versions from `Cargo.toml` (`tokio`, `anyhow`, `thiserror`, `serde`, `tracing`, `clap`, `nix`, `libc`, etc.).
- Follow Rust error handling: `anyhow::Result` for application code, `thiserror` for library crates.
- Use `tracing` for logging, not `println!`.
- Respect workspace-level profile settings (`#[profile.release]`, `#[profile.dev]`).
- Desktop components use GTK4 0.9 and build on Linux/WSL MarkLinuxArchBuild.
- Core services and shared libraries have no GTK4 dependency.
- Avoid unnecessary dependencies — check workspace.dependencies before adding a new crate.

## Error Handling

- Propagate errors with `?` and `anyhow::Result` where appropriate.
- Define custom error types with `thiserror` for library crates.
- Provide meaningful error context — do not swallow errors.

## Maintainability

- Write clear, idiomatic Rust.
- Add documentation for public items.
- Keep functions small and focused.
- Follow existing module organization.
- Avoid placeholder implementations presented as complete features.
- Avoid speculative APIs that do not exist in the codebase.

## Build Commands (Respect Target Requirements)

- `cargo check --workspace` — type-check the whole workspace.
- `cargo test --workspace` — run all workspace tests.
- `cargo fmt --all -- --check` — verify formatting.
- `cargo clippy --workspace` — run lints.

Do not run every command blindly. Respect existing build configuration and target requirements. Desktop GTK4 components build on Linux/WSL MarkLinuxArchBuild.

## Validation

- Does the change respect crate boundaries?
- Are callers and downstream dependencies accounted for?
- Is error handling explicit?
- Are no speculative APIs introduced?
