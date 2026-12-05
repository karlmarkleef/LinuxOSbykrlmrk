# REBUILD ROADMAP — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Roadmap Date**: 2026-11-23  
**Build ID**: 021226_11911  
**Target Version**: 0.0.3_dev  
**Status**: Phase 0 Complete — Phase 1 Starting

---

## Implementation Order (per Master Spec §22)

| Phase | Work | Milestone State | Dependencies |
|-------|------|-----------------|--------------|
| 0 | Full project audit and source reuse matrix | ✅ COMPLETE | — |
| 1 | New architecture and workspace | 🔄 IN PROGRESS | Phase 0 |
| 2 | Arch Linux build system | NOT STARTED | Phase 1 |
| 3 | Bootable core OS | NOT STARTED | Phase 2 |
| 4 | Storage, snapshots and recovery | 🔄 IN PROGRESS | Phase 3 |
|   | 4.1 LVM Allocation Engine | ✅ COMPLETE / VERIFIED | mark-lvm-allocation crate |
|   | 4.2 Storage Backend | ✅ COMPLETE / VERIFIED | mark-storage-backend crate |
|   | 4.3 ZRAM + Disk Swap | ✅ COMPLETE / VERIFIED | mark-swap crate |
|   | 4.4 Thin Pool Monitoring | ✅ COMPLETE / VERIFIED | mark-thin-pool-monitor crate |
|   | 4.5 Mark Snapshot Manager | PLANNED | — |
|   | 4.6 Rollback Orchestrator | PLANNED | — |
|   | 4.7 Recovery LV | PLANNED | — |
|   | 4.8 Restic Backup | PLANNED | — |
|   | 4.9 Recovery USB | PLANNED | — |
|   | 4.10 End-to-End Validation | PLANNED | — |
| 5 | Hyprland and LEOS Shell | NOT STARTED | Phase 3 |
| 6 | Theme and Wallpaper Engines | NOT STARTED | Phase 5 |
| 7 | LARRS and GPU Manager | NOT STARTED | Phase 5 |
| 8 | LEOS Launch Boost | NOT STARTED | Phase 7 |
| 9 | LEOS Terminal | NOT STARTED | Phase 5 |
| 10 | MAI reintegration | NOT STARTED | Phase 7 |
| 11 | Graphical Installer | NOT STARTED | Phase 10 |
| 12 | ISO packaging | NOT STARTED | Phase 11 |
| 13 | End-to-end validation | NOT STARTED | Phase 12 |

## Phase 1 — Architecture and Workspace (Current)

**Goal**: Establish unified build workspace and component boundaries.

Tasks:
- [x] Phase 0 audit complete (docs/rebuild/)
- [x] VERSION → 0.0.3_dev
- [x] BUILD_ID → 021226_11911
- [ ] Create root `Cargo.toml` workspace (DEC-010)
- [ ] Define component boundaries per Master Spec
- [ ] Set up unified `cargo fmt/check/clippy/test` CI in WSL
- [ ] Create BUILD-PROGRESS.md and KNOWN-ISSUES.md

## Phase 2 — Arch Linux Build System

Tasks:
- [ ] Package manifests (base + desktop)
- [ ] Build dependencies pinned
- [ ] Versioning consistent with 0.0.3_dev / 021226_11911
- [ ] Build scripts extended with validation
- [ ] Kernel configuration
- [ ] Initramfs with archiso hooks
- [ ] GRUB configuration
- [ ] Checksums and build manifests

## Phase 3 — Bootable Core OS

Tasks:
- [ ] Base Arch installation via pacstrap
- [ ] systemd services
- [ ] mkinitcpio
- [ ] GRUB bootloader
- [ ] Bootable live ISO (try mode)
- [ ] First boot verification

## Phase 4 — Storage, Snapshots and Recovery

Tasks:
- [ ] GPT + EFI (FAT32) + /boot (ext4) + root (ext4 on LVM Thin)
- [ ] VG `mark-vg`, thin pool `mark-pool`
- [ ] LVs: lv-root, lv-home, lv-swap, lv-recovery, lv-mai-data
- [ ] ZRAM + disk swap hybrid
- [ ] Mark Snapshot Manager (create, retain, health, rollback)
- [ ] Recovery LV + recovery environment
- [ ] Restic backup integration

## Phase 5 — Hyprland and LEOS Shell

Tasks:
- [ ] Hyprland configuration (end-4 inspired)
- [ ] LEOS Shell Quickshell/QML + Rust backend
- [ ] Modules: Desktop, Panel, Dock, Launcher, Overview, Workspace Manager,
      Notification Center, Quick Settings, System Monitor, Settings, Lock Screen
- [ ] Shell restart and diagnostic logging
- [ ] LEOS Terminal (Rust)

## Phase 6 — Theme and Wallpaper Engines

Tasks:
- [ ] LEOS Theme Engine (light/dark/system, accents, presets, import/export)
- [ ] LEOS Wallpaper Engine (PNG/JPEG/WebP, MP4 video, per-monitor, spanning)

## Phase 7 — LARRS and GPU Manager

Tasks:
- [ ] LARRS resource management (cgroups v2, systemd controls)
- [ ] GPU Compatibility Manager (NVIDIA/AMD/Intel detection)
- [ ] Effect tiers: Minimal/Balanced/Advanced/Cinematic

## Phase 8 — LEOS Launch Boost

Tasks:
- [ ] CPU Burst Boost, I/O Boost, Smart Prefetch
- [ ] First Frame Priority, Launch Monitor, Boost Controller

## Phase 9 — LEOS Terminal

Tasks:
- [ ] PTY management, rendering, tabs, split panes
- [ ] Bash/Zsh, scrollback, copy/paste, Unicode, ANSI

## Phase 10 — MAI Reintegration

Tasks:
- [ ] MAI runtime on demand with resource checks
- [ ] `/usr/lib/mai/`, `/usr/share/mai/`, `/etc/mai/`, `/var/lib/mai/`,
      `/var/log/mai/`, `/run/mai/`
- [ ] Checkpoint, backup, restore
- [ ] LEOS Shell window integration

## Phase 11 — Graphical Installer

Tasks:
- [ ] 17 screens (Welcome → Completion)
- [ ] Hardware detection, dynamic LVM layout
- [ ] Try Mode (non-destructive)
- [ ] Error reporting, log preservation
- [ ] Explicit confirmation before destructive changes

## Phase 12 — ISO Packaging

Tasks:
- [ ] Live ISO with Mark Linux branding
- [ ] Fastfetch showing Mark Linux logo
- [ ] Checksums, build manifests
- [ ] Recovery USB/Live ISO

## Phase 13 — End-to-End Validation

Tasks:
- [ ] All subsystem tests executed (not just documented)
- [ ] Rust: cargo fmt, check, test, clippy
- [ ] Storage: LVM, thin pool, snapshot, rollback, ext4, backup, restore
- [ ] Desktop: Hyprland, LEOS Shell, theme, wallpaper, multi-monitor
- [ ] Resource: RAM, CPU, GPU, VRAM, frame time, thermal, power
- [ ] MAI: startup, lifecycle, graphics, window integration, security
- [ ] Installer: UEFI, Live ISO, Try Mode, installation, first boot, recovery
- [ ] Recovery: damaged root detection, LVM detection, snapshot verification,
      boot repair, restic access

---

## Milestone States

- NOT STARTED — No work begun
- AUDITING — Existing code under review
- PLANNED — Design complete, implementation not started
- IMPLEMENTING — Code being written
- BUILDING — Compilation in progress
- TESTING — Tests being executed
- BLOCKED — Progress prevented by blocker
- COMPLETE — Implementation finished (not necessarily verified)
- VERIFIED — Required tests pass

**Rule**: COMPLETE does not mean VERIFIED. A feature is VERIFIED only after
its required tests pass.

---

*Update this roadmap as each phase transitions state.*