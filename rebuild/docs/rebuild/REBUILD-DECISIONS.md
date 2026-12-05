# REBUILD DECISIONS LOG

**Project**: Mark Linux
**Log Date**: 2026-11-23
**Source**: Phase 0 Audit Findings
**Authority**: Master Specification v0.2

---

## DECISION FRAMEWORK

Each decision follows the format:
- **DECISION ID**: Unique identifier
- **DECISION**: The architectural/implementation choice
- **RATIONALE**: Technical justification based on audit evidence
- **IMPACT**: Affected components and timeline
- **STATUS**: CONFIRMED / PENDING / SUPERSEDED

---

## CONFIRMED DECISIONS

### DEC-001: MAI Architecture Preservation
**DECISION**: Preserve entire MAI (M3.7–M3.20) architecture and source code without modification.
**RATIONALE**: 
- All 13 MAI crates compile successfully
- 80+ documentation files (M3.7–M3.20) represent completed work
- MAI is a first-class component per Master Spec v0.2 §4.5
- Full AOSP build and MAI runtime validation are separate workstreams (§4.5)
**IMPACT**: Zero changes to `android/` source; documentation preserved read-only
**STATUS**: CONFIRMED

### DEC-002: Core Services Reuse
**DECISION**: Reuse all 8 core service crates without modification.
**RATIONALE**:
- All 8 crates compile cleanly (warnings only)
- Well-defined boundaries: hardware, power, input, wallpaper, mouse, context-menu, system-backend, shared-services
- Used by desktop components and installer
**IMPACT**: Zero changes to `core/`, `shared/` source
**STATUS**: CONFIRMED

### DEC-003: Working Desktop Components Reuse
**DECISION**: Reuse 6 working desktop crates (launcher, control-center, mouse, wallpaper-ui, store, mouse).
**RATIONALE**:
- All compile with only minor unused-variable warnings
- GTK4 0.9 compatible
- Implement required LEOS Shell modules per Master Spec v0.2 §5
**IMPACT**: Zero changes to working desktop crates
**STATUS**: CONFIRMED

### DEC-004: Broken Desktop Components Reimplement
**DECISION**: Reimplement `mark-settings`, `mark-power-menu`, `mark-welcome` from scratch.
**RATIONALE**:
- `mark-settings`: 6 GTK4 0.9 API errors (Widget trait bounds, Stack API)
- `mark-power-menu`: 1 error — `PowerCapabilities::logind_available` field removed
- `mark-welcome`: 8 GTK4 0.9 API errors (StrV, Button::set_min_width/height)
- Fixing would require extensive API archaeology; clean reimplement is faster
- Must implement per Master Spec §11 (Theme Engine, Settings, Lock Screen)
**IMPACT**: New implementations in rebuild workspace; originals preserved
**STATUS**: CONFIRMED

### DEC-005: Installer Backend Reuse
**DECISION**: Reuse Python installer backend (`install.py`, `partition.py`) entirely.
**RATIONALE**:
- Complete implementation with safety validation
- GPT + LVM Thin + dynamic allocation implemented
- ext4 filesystem, ZRAM + disk swap hybrid
- 20 GiB minimum, reserve space preservation
- GRUB + systemd-boot support
**IMPACT**: Zero changes to `installer/core/`
**STATUS**: CONFIRMED

### DEC-005: Installer Frontend Reimplement
**DECISION**: Reimplement GTK4 installer GUI from scratch.
**RATIONALE**:
- 2 compilation errors: missing `app` module, missing `env_logger` dep
- 30 warnings indicate structural issues
- Module structure incomplete (`crate::app` not found)
- Must implement per Master Spec §17 (17 screens, Try Mode, hardware detection)
**IMPACT**: New implementation in rebuild workspace; original preserved
**STATUS**: CONFIRMED

### DEC-006: Build System Reuse + Extend
**DECISION**: Reuse `build-direct-iso.sh` (Fixed7 proven), extend with validation and root workspace.
**RATIONALE**:
- Fixed7 ISO builds successfully (2.0 GB, SHA-256 verified)
- UEFI GRUB + Legacy SYSLINUX + marklinux/boot/x86_64/ structure correct
- Static validation of all boot artifacts implemented
- Needs: root Cargo.toml workspace, unified verification, CI integration
**IMPACT**: Extend `scripts/build/`; add root workspace
**STATUS**: CONFIRMED

### DEC-007: MAI Documentation Preservation
**DECISION**: Zero modifications to M3.7–M3.20 documentation (80+ files).
**RATIONALE**: 
- Explicitly required by Master Spec v0.2 §4.5
- Represents completed MAI workstreams
- Historical evidence of development process
**IMPACT**: Read-only access; new docs in `rebuild/docs/`
**STATUS**: CONFIRMED

### DEC-008: Windows Compatibility Deferred
**DECISION**: Keep Windows compatibility crates but do not integrate.
**RATIONALE**: 
- Explicitly deferred per Master Spec v0.2 §4.6
- "Windows Compatibility Platform is explicitly outside the current implementation scope"
- 3 crates compile but target Windows (x86_64-pc-windows-gnu)
**IMPACT**: Zero integration; crates remain in `windows/`
**STATUS**: CONFIRMED

### DEC-009: Hyprland Configuration Reuse
**DECISION**: Reuse existing Hyprland configuration with end-4 dots inspiration.
**RATIONALE**:
- Configuration exists in `os/arch-base/profiles/desktop/`
- end-4 dots referenced as design inspiration per Master Spec §4.2
- Motion configs in `desktop/motion/` (TOML) are valid
**IMPACT**: Zero changes; extend in rebuild workspace
**STATUS**: CONFIRMED

### DEC-010: Root Workspace Creation
**DECISION**: Create root `Cargo.toml` workspace for unified build.
**RATIONALE**:
- Currently 4 independent workspaces (android, core, desktop, installer-gui) + independent crates
- Cross-crate dependencies exist (desktop → core/shared, installer-gui → core/shared)
- Unified `cargo check --workspace` needed for CI/CD
- Enables dependency graph visualization
**IMPACT**: New `Cargo.toml` at project root; sub-workspaces preserved
**STATUS**: CONFIRMED

### DEC-011: GTK4 0.9 Target for Desktop
**DECISION**: Target GTK4 0.9 for all desktop components (current in WSL).
**RATIONALE**:
- WSL Arch provides GTK4 0.9.7
- Broken components written for older GTK4 API
- Reimplementations must target current GTK4 0.9
**IMPACT**: Reimplementations use GTK4 0.9 API
**STATUS**: CONFIRMED

### DEC-012: Build Environment = WSL Arch
**DECISION**: All Linux-targeted builds run in WSL `MarkLinuxArchBuild` distro.
**RATIONALE**:
- Windows host cannot build Linux GTK4 binaries (mingw cross-compile fails)
- WSL provides native Arch Linux with pacman, cargo, GTK4 devel
- Fixed7 ISO built successfully in WSL
**IMPACT**: All Linux builds via `wsl.exe -d MarkLinuxArchBuild`
**STATUS**: CONFIRMED

### DEC-013: ISO Structure Standardization
**DECISION**: Enforce `marklinux/boot/x86_64/` kernel/initramfs layout (Fixed7 proven).
**RATIONALE**:
- Fixed7 ISO boots correctly in VMware
- Structure: `marklinux/boot/x86_64/vmlinuz-linux`, `initramfs-linux.img`, `amd-ucode.img`
- `airootfs.erofs` in `marklinux/x86_64/`
- GRUB/SYSLINUX configs reference these paths correctly
**IMPACT**: All future ISOs use this layout; validation enforced in build script
**STATUS**: CONFIRMED

### DEC-014: ext4 + LVM Thin Filesystem Stack
**DECISION**: Enforce ext4 root on LVM Thin (no Btrfs).
**RATIONALE**:
- Master Spec v0.2 §4.1 confirms: ext4 root, LVM Thin, separate ext4 `/boot`
- Installer backend implements this correctly
- Btrfs explicitly excluded per spec
**IMPACT**: All partitioning/installation code uses ext4 + LVM Thin
**STATUS**: CONFIRMED

### DEC-015: ZRAM + Disk Swap Hybrid
**DECISION**: ZRAM (min(50% RAM, 4 GiB)) + 4 GiB disk swap, hibernate disabled.
**RATIONALE**: 
- Master Spec v0.2 §4.4 specifies hybrid policy
- Development machine: 24 GiB RAM → 4 GiB ZRAM + 4 GiB disk swap
- Hibernate disabled by default
**IMPACT**: Installer and runtime use this policy
**STATUS**: CONFIRMED

---

## PENDING DECISIONS (Require Implementation)

### DEC-P01: Unified Logging Framework
**STATUS**: PENDING
**OPTIONS**: 
- A: Use `tracing` + `tracing-subscriber` (already in android workspace)
- B: Use `log` + `env_logger` (simpler, used in installer-gui)
**RECOMMENDATION**: A — `tracing` already in android workspace, structured logging

### DEC-P02: IPC Protocol for LEOS Shell ↔ Backend
**STATUS**: PENDING
**OPTIONS**:
- A: DBus (system bus, used by core services)
- B: Unix sockets + custom protocol (used by MAI)
- C: gRPC (overkill for local)
**RECOMMENDATION**: A — DBus integrates with systemd, core services already use it

### DEC-P03: Configuration Format
**STATUS**: PENDING
**OPTIONS**:
- A: TOML (used in motion configs, Cargo.toml)
- B: JSON (used in fastfetch config)
- C: RON (Rust-native)
**RECOMMENDATION**: A — TOML already used, human-readable, Rust-native

### DEC-P04: Error Handling Strategy
**STATUS**: PENDING
**OPTIONS**:
- A: `thiserror` + `anyhow` (used in android workspace)
- B: Custom error types per crate
**RECOMMENDATION**: A — Consistent with android workspace

### DEC-P05: Async Runtime
**STATUS**: PENDING
**OPTIONS**:
- A: `tokio` (used in android, installer-gui)
- B: `async-std` (used in installer-gui)
**RECOMMENDATION**: A — `tokio` dominant in codebase

### DEC-P06: GUI Theme System Architecture
**STATUS**: PENDING
**OPTIONS**:
- A: CSS-based (GTK4 native)
- B: Custom theme engine with runtime switching
**RECOMMENDATION**: B — Master Spec §11.1 requires presets, import/export, scheduled switching

### DEC-P06: Video Wallpaper Engine Backend
**STATUS**: PENDING
**OPTIONS**:
- A: `gstreamer` + GTK4 video widget
- B: `mpv` JSON IPC + custom rendering
- C: `ffmpeg` + custom OpenGL/Vulkan texture upload
**RECOMMENDATION**: A — GTK4 native, hardware decode support

---

## SUPERSEDED / REJECTED DECISIONS

### REJ-001: Full Btrfs Migration
**REJECTED**: Master Spec v0.2 §4.1 explicitly confirms ext4 + LVM Thin

### REJ-002: Snapper as Primary Snapshot Manager
**REJECTED**: Master Spec §4.3 — Snapper optional, subject to PoC; Mark Snapshot Manager is primary

### REJ-003: Systemd-boot as Default Bootloader
**REJECTED**: GRUB is specified in Master Spec §4.1; systemd-boot supported as alternative in installer

### REJ-004: Rewrite Core Services in C++
**REJECTED**: Master Spec §4.1 — Rust is main systems language

### REJ-005: Replace Hyprland with Custom Compositor
**REJECTED**: Master Spec §4.2 — Hyprland is the compositor across all profiles

### REJ-006: MAI as Separate VM
**REJECTED**: Master Spec §4.5 — MAI is integrated, not a generic Android VM

### REJ-007: Windows Compatibility in Current Scope
**REJECTED**: Master Spec §4.6 — Explicitly deferred

---

## DECISION TRACKING

| ID | Description | Status | Owner | Target Phase |
|----|-------------|--------|-------|--------------|
| DEC-001 | MAI Preservation | CONFIRMED | Architect | Phase 1 |
| DEC-002 | Core Services Reuse | CONFIRMED | Architect | Phase 1 |
| DEC-003 | Working Desktop Reuse | CONFIRMED | Architect | Phase 1 |
| DEC-004 | Broken Desktop Reimplement | CONFIRMED | Desktop Lead | Phase 5 |
| DEC-005 | Installer Backend Reuse | CONFIRMED | Installer Lead | Phase 2 |
| DEC-005b | Installer Frontend Reimplement | CONFIRMED | Installer Lead | Phase 12 |
| DEC-006 | Build System Extend | CONFIRMED | Build Lead | Phase 2 |
| DEC-007 | MAI Docs Preserve | CONFIRMED | Architect | Phase 0 |
| DEC-008 | Windows Compat Defer | CONFIRMED | Architect | N/A |
| DEC-009 | Hyprland Config Reuse | CONFIRMED | Desktop Lead | Phase 5 |
| DEC-010 | Root Workspace | CONFIRMED | Build Lead | Phase 1 |
| DEC-011 | GTK4 0.9 Target | CONFIRMED | Desktop Lead | Phase 5 |
| DEC-012 | WSL Build Env | CONFIRMED | Build Lead | Phase 1 |
| DEC-013 | ISO Layout | CONFIRMED | Build Lead | Phase 2 |
| DEC-014 | ext4+LVM Thin | CONFIRMED | Installer Lead | Phase 4 |
| DEC-015 | ZRAM+Swap Hybrid | CONFIRMED | Installer Lead | Phase 4 |
| DEC-P01 | Logging Framework | PENDING | Architect | Phase 1 |
| DEC-P02 | IPC Protocol | PENDING | Architect | Phase 1 |
| DEC-P03 | Config Format | PENDING | Architect | Phase 1 |
| DEC-P04 | Error Handling | PENDING | Architect | Phase 1 |
| DEC-P05 | Async Runtime | PENDING | Architect | Phase 1 |
| DEC-P06 | Theme System | PENDING | Desktop Lead | Phase 6 |
| DEC-P07 | Video Wallpaper | PENDING | Desktop Lead | Phase 6 |

---

## CHANGE LOG

| Date | Decision IDs | Author | Notes |
|------|-------------|--------|-------|
| 2026-11-23 | DEC-001 through DEC-015, DEC-P01-P07 | Principal Engineer | Initial decisions from Phase 0 Audit |

---

**Log Maintained**: Phase 0 Complete — Ready for Phase 1
**Authority**: Master Specification v0.2 is source of truth for all CONFIRMED decisions