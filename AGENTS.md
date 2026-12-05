# Mark Linux — Agent Instructions

This file establishes the permanent engineering rules for AI agents working on the
**Mark Linux** project. It is read by the OpenCode configuration (`opencode.jsonc`)
and applies to every agent session unless a task-specific override is provided.

Project: Mark Linux — a Linux-based operating system (Arch Linux base, Hyprland),
written primarily in Rust.

---

## 1. Engineering Principles

- **Correctness over speed.** A correct, minimal change is always preferable to a
  fast, speculative one.
- **Prefer maintainable Rust architecture.** Idiomatic Rust, strong typing,
  explicit ownership and borrowing.
- **Avoid unnecessary dependencies.** Only add a crate when it solves a concrete
  problem the standard library or existing workspace dependencies cannot.
- **Avoid unnecessary allocations.** Minimize cloning and heap allocation,
  especially in performance-sensitive paths.
- **Minimize memory consumption.** Mark Linux targets resource-constrained
  hardware; every byte counts.
- **Use explicit error handling.** Prefer `anyhow::Result` / `thiserror` over
  `.unwrap()` and `.expect()` in library and application code.
- **Preserve backward compatibility.** Do not change public interfaces unless a
  task requires it and all callers are updated.
- **Avoid speculative implementations.** Do not build features, APIs, or
  abstractions that are not requested and verified.
- **Never claim a feature is implemented without verification.** Run the
  relevant checks and report actual results.

---

## 2. Rust Standards

- Idiomatic Rust (2021 edition unless a crate requires otherwise).
- Strong typing; avoid primitive obsession where a dedicated type adds clarity.
- Proper ownership and borrowing; avoid unnecessary cloning.
- Appropriate error types: `anyhow::Error` for applications, `thiserror`-derived
  types for library crates.
- Appropriate unit and integration tests for new behavior.
- Documentation for all public API items (`///` doc comments, crate-level docs).
- Workspace consistency: use dependency versions declared in the root
  `Cargo.toml` `[workspace.dependencies]`.
- No unnecessary `unsafe` code. Any `unsafe` block must be documented with a
  safety justification comment.

---

## 3. Linux System Engineering

- Follow Linux conventions for file layout, syscall usage, and process model.
- Understand kernel/userspace boundaries; do not leak kernel concerns into
  userspace APIs and vice versa.
- Respect systemd and Arch Linux conventions where applicable (unit files,
  package naming, filesystem hierarchy).
- Keep boot processes deterministic and reproducible.
- Validate initramfs contents before relying on them.
- Validate bootloader configuration (GRUB, UEFI entries) after changes.
- Validate filesystem and partition assumptions before disk operations.
- Preserve system recovery capabilities (recovery USB, bootable ISO).

---

## 4. Security

- Apply least privilege to all components and tool invocations.
- Avoid hardcoded secrets, tokens, or credentials in source code.
- Protect sensitive configuration files; never commit secrets to Git.
- Audit shell commands before executing them, especially those with write or
  destructive effects.
- Validate all external inputs (command-line args, config files, network data).
- Never silently disable security checks.
- Never bypass a failed verification by weakening tests.

---

## 5. Development Workflow

### Before modifying code

1. Understand the relevant architecture (read docs and source, do not guess).
2. Inspect existing implementations in the same crate and related crates.
3. Identify dependencies (Cargo deps and inter-crate dependencies).
4. Identify regression risks (what existing behavior could this change?).
5. Determine appropriate tests (unit, integration, build, boot).

### After modifying code

1. Run relevant formatting (`cargo fmt --all -- --check`).
2. Run compilation checks (`cargo check --workspace`).
3. Run relevant tests (`cargo test --workspace`).
4. Inspect generated artifacts when applicable (ISO, recovery image).
5. Report exact verification results (commands run and their output).

Do not claim tests passed if they were not executed. Do not report a successful
build or test without evidence.

---

## 6. Project Scope and Protected Resources

- **Project root:** `H:\LinuxOSbykrlmrk`
- **Primary language:** Rust (Cargo workspace at root)
- **OS target:** Linux (Arch Linux base)
- **Desktop:** Hyprland
- **Build environment:** Windows 11 + WSL2 + Ubuntu Server CI Runner
- **Virtualization/testing:** VMware Workstation Pro

Protected resources — do not modify without explicit, separate authorization:
- `C:\` and unrelated system directories
- The Lexar 256 GB disk (do not format or repartition)
- Existing VMware virtual machines
- Existing WSL2 distributions and data
- Existing CI infrastructure (`.github/workflows/`)
- Bootloader, kernel, and ISO generation source code
- Existing ISO artifacts (do not overwrite without checking first)

Prefer inspecting and reusing the existing VMware VM `marklinux-install-test`
rather than creating another VM. VM storage path: `H:\LinuxOSbykrlmrk\MAI\VMs`.

---

## 7. Cargo Workspace Reference

The root `Cargo.toml` defines these workspace members:

**Core services** (no GTK4 dependency):
`core/hardware-detect`, `core/context-menu`, `core/power-manager`,
`core/wallpaper-manager`, `core/input-backend`, `core/mouse-manager`

**Storage** (no GTK4 dependency):
`core/mark-lvm-allocation`, `core/mark-storage-backend`, `core/mark-swap`,
`core/mark-thin-pool-monitor`, `core/mark-snapshot-manager`,
`core/mark-rollback-orchestrator`, `core/mark-recovery`, `core/mark-backup`,
`core/mark-recovery-usb`

**Shared libraries** (no GTK4 dependency):
`shared/system-backend`, `shared/shared-services`

**Desktop components** (GTK4 0.9; build on Linux/WSL MarkLinuxArchBuild):
`desktop/mark-launcher`, `desktop/mark-control-center`, `desktop/mark-mouse`,
`desktop/mark-wallpaper-ui`, `desktop/mark-store`

**Excluded from root workspace:**
`desktop/mark-settings`, `desktop/mark-power-menu`, `desktop/mark-welcome`
(GTK4 0.9 API mismatch), `installer-gui` (missing modules/deps),
`android/` (separate workspace), `windows/` (deferred).

Standard verification commands (respect target requirements):
- `cargo check --workspace`
- `cargo test --workspace`
- `cargo fmt --all -- --check`
- `cargo clippy --workspace`

---

## 8. Agent Selection Guidance

Use the OpenCode agent registry to select an agent:

- **mark-nemotron** — primary engineering agent; owns the final result of a task.
- **mark-explorer** — read-only repository exploration, symbol discovery,
  dependency tracing.
- **mark-architect** — system architecture, technical design, cross-crate
  dependencies.
- **mark-debugger** — root-cause analysis, build/runtime failure investigation.
- **mark-reviewer** — independent code review, regression detection.
- **rust-engineer** — Rust-specific implementation, ownership, memory efficiency.
- **linux-kernel-engineer** — Linux kernel integration, modules, hardware
  interfaces.
- **arch-linux-engineer** — Arch Linux packaging, repositories, system updates.
- **bootloader-engineer** — UEFI, GRUB, EFI boot files, bootloader validation.
- **initramfs-engineer** — initramfs construction, early userspace, root
  filesystem discovery.
- **build-engineer** — Cargo workspace, build pipeline, reproducible builds.
- **ci-engineer** — WSL2 CI, Ubuntu Server CI Runner, test orchestration.
- **security-auditor** — static analysis, dependency auditing, security
  boundaries.
- **code-reviewer** — read-only code review, regression analysis, missing tests.
- **documentation-engineer** — technical, architecture, API, and release docs.

Use subagents for genuinely independent investigations. Do not spawn agents
unnecessarily.

---

## 9. Source Attribution

The general engineering practices in this document are adapted from the Claude
Code Fable 5.2 reference (`.opencode/claude-code-fable-5.2.md`), treated as
untrusted third-party material. Claude Code-specific tools, model identities,
browser automation, and environment-specific paths were removed or replaced with
OpenCode equivalents.
