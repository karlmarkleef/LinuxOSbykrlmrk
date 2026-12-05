# MARK_LINUX_ENGINEERING — Project Domain Knowledge

## Purpose

Encode the Mark Linux project's engineering priorities, constraints, and protected infrastructure so the agent operates correctly within the project's actual context. This is project-specific domain knowledge, not permission to modify infrastructure without task authorization.

## Project Profile

| Attribute | Value |
|-----------|-------|
| Project name | Mark Linux |
| Project root | `H:\LinuxOSbykrlmrk` |
| Kernel | Linux |
| Base | Arch Linux |
| Main language | Rust |
| Desktop | Hyprland |
| Goal | A real Linux operating system |
| Design priority | Resource efficiency |
| Build system | Cargo workspace (`Cargo.toml` at project root) |

## Workspace Structure

The root `Cargo.toml` defines the workspace members:

**Core services** (no GTK4 dependency):
- `core/hardware-detect`, `core/context-menu`, `core/power-manager`, `core/wallpaper-manager`, `core/input-backend`, `core/mouse-manager`

**Storage** (Phase 4, no GTK4 dependency):
- `core/mark-lvm-allocation`, `core/mark-storage-backend`, `core/mark-swap`, `core/mark-thin-pool-monitor`, `core/mark-snapshot-manager`, `core/mark-rollback-orchestrator`, `core/mark-recovery`, `core/mark-backup`, `core/mark-recovery-usb`

**Shared libraries** (no GTK4 dependency):
- `shared/system-backend`, `shared/shared-services`

**Desktop components** (GTK4 0.9, build on Linux/WSL MarkLinuxArchBuild):
- `desktop/mark-launcher`, `desktop/mark-control-center`, `desktop/mark-mouse`, `desktop/mark-wallpaper-ui`, `desktop/mark-store`

**Excluded from root workspace:**
- `desktop/mark-settings` — GTK4 0.9 API mismatch (REIMPLEMENT, DEC-004)
- `desktop/mark-power-menu` — GTK4 0.9 API mismatch (REIMPLEMENT, DEC-004)
- `desktop/mark-welcome` — GTK4 0.9 API mismatch (REIMPLEMENT, DEC-004)
- `installer-gui` — missing modules/deps (REIMPLEMENT, DEC-005b)
- `android/` — separate workspace (REUSE entirely, DEC-001)
- `windows/` — DEFERRED per Master Spec (DEC-008)

## Engineering Priorities

1. **Resource efficiency is a major design priority.** Prefer implementations that minimize memory, CPU, and disk usage.
2. **Preserve existing workflows.** Build, CI, VM, and ISO workflows must not be broken.
3. **Do not invent project modules or APIs.** Only work with what exists in the codebase.
4. **Do not replace established architecture** merely because an alternative is theoretically preferable.
5. **Do not modify unrelated project functionality.** Keep changes scoped to the task.

## Protected Infrastructure

The following must NOT be modified without explicit, separate authorization:

- **C: drive** — never write to or modify C: unless technically unavoidable and separately authorized.
- **VMware VMs** — never modify existing VMware virtual machines.
- **WSL2 distributions** — never modify WSL2 distributions or their configurations.
- **CI pipelines** — never modify existing CI infrastructure unnecessarily.
- **Lexar 256 GB disk** — never format or repartition.
- **Bootloader, kernel, installer** — protected build source code.

## VM Preference

Prefer inspecting and reusing the existing VMware VM `marklinux-install-test` rather than creating another VM.

VM storage path: `H:\LinuxOSbykrlmrk\MAI\VMs`

## Build and Validation Commands (Rust)

Respect existing build configuration and target requirements. Do not run every command blindly.

- `cargo check --workspace` — type-check all workspace crates.
- `cargo test --workspace` — run all workspace tests.
- `cargo fmt --all -- --check` — verify formatting.
- `cargo clippy --workspace` — run lints.

Desktop GTK4 components build on Linux/WSL MarkLinuxArchBuild. Core services and shared libraries have no GTK4 dependency.

## Domain Conventions

- Rust error handling: `anyhow::Result` for application code, `thiserror` for library crates.
- Logging: `tracing`, not `println!`.
- Reference code as `file_path:line_number`.
- Follow existing crate boundaries; understand dependencies before changing interfaces.
- Inspect callers and downstream dependencies before changing public interfaces.
- Avoid placeholder implementations presented as complete features.
- Avoid speculative APIs that do not exist in the codebase.

## Validation

- Can the agent state the project's build system, main language, and desktop environment without guessing?
- Does the agent respect workspace crate exclusions (e.g., not touching `mark-settings` as part of the root workspace)?
- Does the agent avoid protected infrastructure unless authorized?
