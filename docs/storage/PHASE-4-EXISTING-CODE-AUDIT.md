# PHASE 4 EXISTING CODE AUDIT — Storage, Snapshots, Recovery & Backup

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Audit Date**: 2026-11-23  
**Milestone**: 4.0 — Storage Architecture Audit  
**Status**: COMPLETE

---

## Scope

This audit inspects all existing storage-related code in the Mark Linux source tree
to determine what can be reused for Phase 4. The audit covers:

- Rust storage/system crates in `core/` and `shared/`
- Installer storage backend in `installer/core/` (Python)
- Installer tests in `installer/tests/`
- Package manifests in `os/packages/` and `os/arch-base/profiles/`
- Hyprland/desktop configuration in `os/arch-base/profiles/desktop/`
- Build scripts in `scripts/build/`
- MAI storage-related crates in `android/`

---

## Component Inventory & Classification

### Core Rust Storage/System Crates

| Component | Path | Language | Status | Classification | Reason |
|-----------|------|----------|--------|----------------|--------|
| mark-hardware-detect | `core/hardware-detect/src/lib.rs` | Rust | ✅ Compiles | **REUSE** | Provides read-only storage device inventory (model, size, rotational, read-only). Suitable for hardware detection before LVM operations. |
| mark-system-backend | `shared/system-backend/src/lib.rs` | Rust | ✅ Compiles | **REUSE** | Provides sysfs/procfs reading, safe command execution, atomic writes, directory creation. Suitable as a low-level primitive for LVM tool invocation. |
| mark-shared-services | `shared/shared-services/src/lib.rs` | Rust | ✅ Compiles | **REUSE** | Shared logging/config helpers. Suitable for logging in storage service. |
| mark-power-manager | `core/power-manager/src/lib.rs` | Rust | ✅ Compiles | **REUSE** | Power state management. Not directly storage but relevant to suspend/resume and hibernate swap integration. |
| mark-input-backend | `core/input-backend/src/lib.rs` | Rust | ✅ Compiles | **DEFER** | Input device configuration. Not storage-related. |
| mark-mouse-manager | `core/mouse-manager/src/lib.rs` | Rust | ✅ Compiles | **DEFER** | Mouse settings. Not storage-related. |
| mark-context-menu | `core/context-menu/src/lib.rs` | Rust | ✅ Compiles | **DEFER** | Context menu data model. Not storage-related. |
| mark-wallpaper-manager | `core/wallpaper-manager/src/lib.rs` | Rust | ✅ Compiles | **DEFER** | Wallpaper backend. Not storage-related. |

### Installer Storage Backend (Python)

| Component | Path | Language | Status | Classification | Reason |
|-----------|------|----------|--------|----------------|--------|
| partition.py | `installer/core/partition.py` | Python | ✅ Complete | **REFACTOR** | Complete GPT partition planner with ESP, BIOS boot, swap, root. Well-structured with safety validation. Does NOT implement LVM Thin — must be extended for Phase 4 LVM structure (mark-vg, mark-pool, lv-root, lv-home, etc.). Current implementation puts root directly on a partition, not on LVM Thin. |
| install.py | `installer/core/install.py` | Python | ✅ Complete | **REFACTOR** | Full installation engine with safety checks, fstab generation, GRUB install, mkinitcpio, verification. Does NOT implement LVM Thin, snapshot manager, recovery LV, or restic integration. Must be extended. |
| sgdisk_commands | `installer/core/install.py` | Python | ✅ Complete | **REUSE** | Safe argument-array sgdisk command generation. Suitable for GPT partition creation in Phase 4. |
| render_fstab | `installer/core/install.py` | Python | ✅ Complete | **REUSE** | fstab generation with UUID entries. Suitable for LVM-backed root/fstab generation. |
| CommandRunner | `installer/core/install.py` | Python | ✅ Complete | **REUSE** | Safe subprocess execution with logging. Suitable for invoking LVM tools. |

### Installer Tests

| Component | Path | Language | Status | Classification | Reason |
|-----------|------|----------|--------|----------------|--------|
| test_partition.py | `installer/tests/test_partition.py` | Python | ✅ 11 tests | **REUSE** | Covers alignment, validation, swap calculation, layout calculation. Extend for LVM Thin tests. |
| test_install.py | `installer/tests/test_install.py` | Python | ✅ 7 tests | **REUSE** | Covers partition path, fstab, sgdisk commands, validation, confirmation tokens. Extend for LVM/snapshot tests. |
| test_plan.py | `installer/tests/test_plan.py` | Python | — | **INVESTIGATE** | Need to inspect coverage. |

### Package Manifests

| Component | Path | Format | Status | Classification | Reason |
|-----------|------|--------|--------|----------------|--------|
| base.x86_64 | `os/packages/base.x86_64` | Text | ✅ Exists | **REUSE** | Base package list includes `linux`, `mkinitcpio`, `grub`, `dosfstools`, `efibootmgr`, `gptfdisk`, `parted`. Missing `lvm2`, `zram-generator`, `restic`. |
| desktop.x86_64 | `os/packages/desktop.x86_64` | Text | ✅ Exists | **REUSE** | Desktop package list includes `lvm2`, `dmraid`, `mdadm`, `cryptsetup`, `smartmontools`, `nvme-cli`, `rclone`, `restic`. Good coverage. |
| base profile packages | `os/arch-base/profiles/base/packages.x86_64` | Text | ✅ Exists | **REUSE** | Base airootfs packages. |
| desktop profile packages | `os/arch-base/profiles/desktop/packages.x86_64` | Text | ✅ Exists | **REUSE** | Desktop airootfs packages. Same list as desktop.x86_64. |

### Hyprland/Desktop Config

| Component | Path | Format | Status | Classification | Reason |
|-----------|------|--------|--------|----------------|--------|
| Hyprland config | `os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua` | Lua | ✅ Exists | **REUSE** | Hyprland configuration. Not storage-related but needed for desktop integration. |
| performance-profiles.toml | `desktop/motion/performance-profiles.toml` | TOML | ✅ Exists | **REUSE** | Performance profiles. Not storage-related. |

### Build Scripts

| Component | Path | Language | Status | Classification | Reason |
|-----------|------|--------|--------|----------------|--------|
| build-direct-iso.sh | `scripts/build/build-direct-iso.sh` | Bash | ✅ Working | **REUSE** | ISO builder. Already updated with Phase 3 version identity. No changes needed for Phase 4 storage. |
| build-manifest.template | `os/packages/build-manifest.template` | Text | ✅ Created | **REUSE** | Build manifest template. Includes storage architecture section. |

### MAI Storage-Related Crates

| Component | Path | Language | Status | Classification | Reason |
|-----------|------|----------|--------|----------------|--------|
| mai-storage-bridge | `android/mai-storage-bridge/` | Rust | ✅ Compiles | **DEFER** | MAI storage integration. Not needed for core OS storage Phase 4. |

---

## Key Findings

1. **No existing LVM Thin implementation.** The installer creates GPT partitions with root directly on a partition (ext4/btrfs). Phase 4 requires LVM Thin with VG `mark-vg`, thin pool `mark-pool`, and thin LVs.

2. **No existing snapshot manager.** No Mark Snapshot Manager code exists. Must be implemented from scratch in Rust.

3. **No existing thin pool monitoring.** No dmeventd integration or thin pool monitoring exists.

4. **No existing rollback orchestrator.** No rollback code exists.

5. **No existing recovery LV or recovery environment.** No recovery code exists.

6. **No existing restic backup integration.** Package list includes `restic` and `rclone`, but no backup code exists.

7. **Existing installer is partition-based, not LVM-based.** The `partition.py` and `install.py` implement direct partition layout, not LVM Thin. Must be extended or a new LVM allocation layer added.

8. **Existing code is safe and well-structured.** The installer uses argument-safe subprocess execution, confirmation tokens, device validation, and logging. These patterns should be reused for Phase 4 Rust components.

9. **Package coverage is mostly adequate.** `lvm2`, `dosfstools`, `efibootmgr`, `gptfdisk`, `grub`, `mkinitcpio`, `restic`, `rclone` are in package lists. `zram-generator` may need to be added.

---

## Reuse Decision Summary

| Category | Count |
|----------|-------|
| REUSE | Core Rust crates (hardware-detect, system-backend, shared-services), installer safety utilities (sgdisk_commands, render_fstab, CommandRunner), installer tests, package manifests, Hyprland config |
| REFACTOR | partition.py (extend for LVM Thin), install.py (extend for LVM, snapshots, recovery, restic) |
| REIMPLEMENT | None for Phase 4 core storage — extend existing installer instead |
| DEFER | input-backend, mouse-manager, context-menu, wallpaper-manager, MAI storage bridge |
| INVESTIGATE | test_plan.py coverage |

---

## Components to Extend for Phase 4

1. **`installer/core/partition.py`** — Add LVM Thin layout calculation (VG, thin pool, thin LVs)
2. **`installer/core/install.py`** — Add LVM PV/VG/thin pool/LV creation, fstab for LVM, initramfs LVM hooks
3. **New Rust crate** — `mark-lvm-allocation` for LVM allocation engine (Milestone 4.1)
4. **New Rust crate** — `mark-snapshot-manager` for snapshot management (Milestone 4.5)
5. **New Rust crate** — `mark-rollback-orchestrator` for rollback (Milestone 4.6)
6. **New Rust crate** — `mark-thin-pool-monitor` for thin pool monitoring (Milestone 4.4)
7. **New Rust crate** — `mark-recovery` for recovery environment (Milestone 4.7)
8. **New Rust crate** — `mark-restic-backup` for restic integration (Milestone 4.8)

---

## Safety Observations

- Existing installer refuses read-only disks, mounted devices, and the live medium source.
- Confirmation token pattern (`ERASE`) should be reused for all destructive Phase 4 operations.
- All subprocess execution uses argument arrays (not shell interpolation).
- All operations are logged.
- These safety patterns must be carried into all new Rust storage code.

---

*This audit completes Milestone 4.0. Proceed to Milestone 4.1 (LVM Allocation Engine).*