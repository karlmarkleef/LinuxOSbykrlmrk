# Mark Linux 0.0.3_dev Corrective Rework Report: Dedicated OS Partition Installer & SDDM-Only Login

**Date:** 2026-12-23  
**Release Track:** `0.0.3_dev` (`build_id: 021226_11911`)  
**Scope:** Corrective rework of the preceding Dual-Boot + SDDM implementation to an OS-neutral **Dedicated OS Partition / OS & Data Partition Separation** installer architecture, paired with verified **SDDM-only** login enforcement and live UEFI QEMU validation.  
**Candidate Artifact Track:** `builds/iso/candidates/partition-sddm/` and `builds/artifacts/candidates/partition-sddm/` (frozen release artifacts strictly preserved).

---

## 1. Previous Implementation Findings

An earlier pass attempted to deliver Windows Dual-Boot support and fix an observed LightDM-like login screen. While it introduced several sound low-level safety primitives (GPT/UEFI inspection, protected partition GUID constants, TOCTOU fingerprinting, and SDDM greeter hardening), a corrective audit identified that the pass was framed too narrowly around Windows dual-boot rather than the general dedicated OS partition / OS-vs-Data separation workflow required by Mark Linux users:

- **Backend (`installer/core/partition.py`, `installer/core/install.py`):** Modeled installation primarily around detecting Windows (`windows_dual_boot`, `WindowsOS` / `windows_os` role heuristics) and assumed Windows-centric workflows and remediation prompts.
- **Qt6/QML Frontend (`installer-qt/`):** Exposed a flat partition list with Windows-specific role checks and messaging rather than a hierarchical disk-to-partition browser showing free/used space and an explicit separation of modified vs. untouched partitions.
- **Live & Installed Login (`os/arch-base/profiles/desktop/`, `core/mark-recovery-usb/`):** Correctly targeted SDDM (`10-marklinux.conf`, `hyprland-uwsm.desktop` masking, `mark-session`), but left an unguarded `.bash_profile` VT1 auto-exec path and a drifted `live_rootfs_tests.rs` expectation (`Relogin=true`).
- **Real-world `lsblk` compatibility:** Had not yet been exercised against live Arch Linux `util-linux` `lsblk --json` flat-output behavior inside a booted UEFI candidate ISO.

---

## 2. Incorrect Assumptions Identified

The corrective rework uncovered and fixed the following specific defects and faulty assumptions:

1. **Windows-Dual-Boot-centric model and naming:** The installer treated "Windows Dual-Boot" as the primary non-erase installation paradigm instead of **Dedicated OS Partition / OS & Data Partition Separation** (which naturally supports Linux-only OS + Data separation, multi-disk OS + Data layouts, multi-OS Linux setups, and optional Windows coexistence without requiring Windows to exist).
2. **Mandatory Windows framing and hardcoded `C:` / `diskmgmt.msc` guidance:** User-facing copy and remediation hints assumed every user was shrinking a Windows `C:` drive via `diskmgmt.msc`, breaking clarity for Linux-only or data-disk-separated users.
3. **Flat partition list instead of hierarchical Disk → Child Partitions:** Displaying partitions in a flat list obscured physical disk boundaries, disk-level free/unallocated regions, partition table types (GPT vs. MBR), and multi-disk EFI ownership.
4. **Missing `FSUSED` / `FSAVAIL` inspection fields:** Without filesystem used/available telemetry from `lsblk`, users could not reliably distinguish empty/dedicated target partitions from populated data or OS partitions in the UI.
5. **Missing explicit `modified_partitions` vs. `untouched_partitions` plan contract:** The install plan did not emit a structured, reviewable manifest explicitly enumerating every partition that will be modified/formatted versus every partition guaranteed to remain untouched.
6. **QML `osRole === "windows_os"` bug:** `installer-qt` UI logic branched on the literal `"windows_os"` role string for warnings and badges, failing to generalize to arbitrary existing OS or data partitions.
7. **`.bash_profile` VT1 SDDM hijack risk:** `/etc/skel/.bash_profile` lacked a strict VT1 TTY guard before invoking a Hyprland session, creating a risk of unintended session launch or interference with SDDM-managed logins.
8. **`live_rootfs_tests.rs` `Relogin=true` drift:** `core/mark-recovery-usb/tests/live_rootfs_tests.rs` still asserted `Relogin=true` in `autologin.conf`, drifting from the hardened SDDM logout/re-login behavior (`Relogin=false`).
9. **Live `util-linux` `lsblk --json` flat-output bug (caught during live UEFI QEMU testing):** In live Arch Linux `util-linux`, invoking `lsblk --json` with `--paths` / certain column combinations can emit flat entries (with `pkname` referencing parent disks rather than nested `children` arrays) or omit nested hierarchies. The initial parser assumed strictly nested `children`, which caused live disk-to-partition discovery to miss child partitions until fixed and covered by a dedicated regression test in `installer/tests/test_partition.py`.

---

## 3. Task-Specific Changes Removed/Replaced vs. Retained Primitives

### Replaced / Reworked Components

| Area | Files | What Was Removed / Replaced |
| :--- | :--- | :--- |
| Storage & Partition Engine | `installer/core/partition.py` | Replaced Windows-centric classification and flat-list assumptions with hierarchical `Disk` → `Partition` + unallocated-region discovery, `FSUSED`/`FSAVAIL` parsing, flat-`lsblk` (`pkname`) parent reconstruction, OS-neutral `PartitionInstallPlan`, and explicit `modified_partitions` vs. `untouched_partitions` lists. |
| Install Execution Engine | `installer/core/install.py` | Replaced Windows-centric mode dispatch with OS-neutral Mode A (`existing_partition`), Mode B (`manual`), Mode C (`unallocated`), and optional `erase_disk`; decoupled EFI mounting/GRUB installation from Windows detection; enforced fail-closed checks on ambiguous multi-EFI and protected partitions. |
| Qt6/QML Installer UI | `installer-qt/src/InstallerController.h`, `InstallerController.cpp`, `installer-qt/qml/steps/StorageStep.qml`, `ReviewStep.qml`, `installer-qt/qml/Main.qml`, `installer-qt/tests/tst_installer_controller.cpp` | Replaced flat partition selector and `osRole === "windows_os"` branching with hierarchical Disk → Child Partitions UI, `FSUSED`/`FSAVAIL` indicators, OS-neutral Mode A/B/C selection, and ReviewStep explicit `Modified` vs. `Untouched` partition tables. |
| Zenity / Fallback & Docs | `installer/README.md`, desktop launcher/fallback integration | Removed `C:` / `diskmgmt.msc` hardcoded framing; aligned fallback messaging with OS-neutral dedicated partition workflows. |
| SDDM & Session Hardening | `os/arch-base/profiles/desktop/airootfs/etc/skel/.bash_profile`, `etc/sddm.conf.d/10-marklinux.conf`, `etc/sddm.conf.d/autologin.conf`, `etc/pacman.d/hooks/97-marklinux-sddm-sessions.hook`, `usr/local/bin/mark-session`, `usr/share/marklinux/sddm/hyprland-uwsm.disabled.desktop`, `usr/share/wayland-sessions/mark-hyprland.desktop` | Added VT1 TTY guard in `.bash_profile`, per-user `mark-session` logging, `Relogin=false` in `autologin.conf`, ALPM hook masking `hyprland-uwsm.desktop`, and `sddm:sddm` `0750` ownership for `/var/lib/sddm/state.conf`. |
| Tests | `installer/tests/test_partition.py`, `installer/tests/test_install.py`, `installer/tests/test_plan.py`, `core/mark-recovery-usb/tests/live_rootfs_tests.rs`, `tests/test_desktop_iso_profile.py` | Replaced Windows-only test fixtures with OS+Data separation, multi-disk, multi-EFI, flat-`lsblk` regression, and LightDM-prohibition assertions; updated `live_rootfs_tests.rs` to assert `Relogin=false`. |

### Retained Low-Level Primitives

- **Protected partition GUID & filesystem deny-lists:** GPT Type GUID protections for ESP (`C12A7328-F81F-11D2-BA4B-00A0C93EC93B`), Microsoft Reserved / MSR (`E3C9E316-0B5C-4DB8-817D-F92DF00215AE`), Windows Recovery Environment / WinRE (`DE94BBA4-06D1-4D40-A16A-BFD50179D6AC`), Microsoft Basic Data / NTFS protection rules, BitLocker, Windows LDM, and Storage Spaces.
- **`StorageFingerprint` TOCTOU verification:** Pre-flight vs. execution-time device fingerprint verification across root, EFI, optional `/home`, and swap targets.
- **Destructive-operation isolation:** Complete unreachability of `wipefs`, `sgdisk --zap-all`, `mkfs.fat`, `grub-install --removable`, and `i386-pc` in all non-erase partition modes.
- **Optional Windows Boot Manager chainload helper:** Deterministic `/etc/grub.d/40_custom` entry generation and `bootmgfw.efi` SHA-256 verification retained strictly as an *optional* post-install enhancement when Windows Boot Manager is actually present on the selected ESP.
- **SDDM Maya greeter theme configuration:** `10-marklinux.conf` with `Current=maya` and Wayland session entry `mark-hyprland.desktop`.

---

## 4. Unrelated Changes Preserved

The corrective rework strictly avoided touching unrelated subsystems, documentation, CI workflows, and frozen release artifacts:

- **MAI / Waydroid subsystem:** Untouched (`tests/test_mai_broker_and_runtime.py`: 9/9 PASS).
- **Desktop ISO package list (`os/arch-base/profiles/desktop/packages.x86_64`):** Untouched (no new packages added or removed; 136 declared packages verified, 701 installed packages total).
- **Historical milestone docs (`docs/M3.7`–`docs/M3.20`):** Untouched (`git diff --name-only -- docs/M3.*` = `0` files).
- **CI workflows (`.github/workflows/`):** Untouched (`git diff --name-only -- .github/workflows/` = `0` files).
- **Frozen release artifacts (`builds/iso/` and `builds/artifacts/`):** Untouched; all new build outputs were written exclusively under `builds/iso/candidates/partition-sddm/` and `builds/artifacts/candidates/partition-sddm/`.

---

## 5. Corrected Installation Architecture

The installer is now architected around **Dedicated OS Partition / OS & Data Partition Separation** as a first-class, OS-neutral model:

- **Installation Modes:**
  - **Mode A (`existing_partition`):** Install Mark Linux onto a user-selected existing dedicated target partition (e.g., an empty or designated OS partition on a disk that also holds separate Data or OS partitions). Formats *only* the chosen target partition; mounts the selected existing ESP without formatting it.
  - **Mode B (`manual`):** Explicit partition assignment allowing the user to designate root (`/`), existing EFI (`/boot/efi`), and optional separate `/home` or swap partitions while locking all other partitions as untouched.
  - **Mode C (`unallocated`):** Creates a new GPT partition strictly within a validated unallocated free-space region on a GPT disk, formats only the newly created partition, and reuses the selected existing ESP without touching neighboring partitions.
  - **Optional `erase_disk`:** Retained as an explicit, gated full-disk option separated from partition modes.
- **Hierarchical Disk → Child Partitions UI:**
  - `installer-qt` (`StorageStep.qml`, `InstallerController.cpp`) renders physical disks as top-level containers with child partitions and unallocated space segments nested underneath, displaying filesystem type, size, `FSUSED`, `FSAVAIL`, mount state, and protection badges.
  - Zenity fallback remains available with aligned OS-neutral wording.
- **Explicit Plan Contract (`PartitionInstallPlan`):**
  - Every validated plan emits two disjoint sets: `modified_partitions` (exact devices to be created/formatted) and `untouched_partitions` (all remaining partitions across all attached disks, guaranteed untouched).
  - `ReviewStep.qml` surfaces both lists directly to the user before execution.

---

## 6. Supported Disk / Partition Layouts

| Topology / Layout | Supported? | Mode(s) | Behavior & Safety Guarantee |
| :--- | :--- | :--- | :--- |
| **Linux-only OS + Data separation (single GPT disk)** | Yes | Mode A, Mode B, Mode C | Formats only the dedicated OS partition (or creates one in unallocated space); preserves Data partition(s) and existing ESP. |
| **Multi-disk OS + Data separation** | Yes | Mode A, Mode B, Mode C | Target OS partition on Disk A or B; Data disk completely untouched; requires explicit ESP selection if multiple ESPs exist. |
| **Existing OS + Data + dedicated target partition** | Yes | Mode A, Mode B | Existing OS and Data partitions classified as untouched; only the dedicated target partition is formatted. |
| **Optional Windows + Mark Linux coexistence** | Yes | Mode A, Mode B, Mode C | ESP, MSR, WinRE, NTFS/BitLocker partitions protected; optional GRUB `40_custom` entry added only if `bootmgfw.efi` is present. |
| **Unallocated space on GPT disk with existing ESP** | Yes | Mode C | Allocates new partition strictly inside verified free segment; neighboring partitions untouched. |
| **MBR / non-GPT disk in partition mode** | Rejected (Fail-Closed) | — | Blocked before planning/execution. |
| **No EFI System Partition (ESP)** | Rejected (Fail-Closed) | — | Blocked in partition modes (does not silently create/reformat ESP). |
| **Ambiguous multi-EFI topology (2+ ESPs without explicit selection)** | Rejected (Fail-Closed) | — | Blocked until caller/user explicitly specifies the single target ESP (`REJECTED_AMBIGUOUS_MULTI_EFI=PASS`). |
| **Mounted target partition** | Rejected (Fail-Closed) | — | Blocked to prevent live/active filesystem corruption. |
| **Undersized target partition / unallocated region** | Rejected (Fail-Closed) | — | Blocked below minimum root size threshold. |
| **Protected partition (ESP, MSR, WinRE, NTFS/BitLocker, LDM, Storage Spaces)** | Rejected (Fail-Closed) | — | Blocked from being selected as a format target. |
| **Whole-disk path passed to partition mode (e.g., `/dev/vda`)** | Rejected (Fail-Closed) | — | Blocked (`REJECTED_FAIL_CLOSED=/dev/vda`). |
| **Storage topology drift between plan and execution (TOCTOU)** | Rejected (Fail-Closed) | — | Blocked by `StorageFingerprint` mismatch check. |

---

## 7. Partition Safety Evidence

### Static & Algorithmic Safeguards
- **Protected GUIDs & Signatures:** ESP, MSR, WinRE, NTFS, BitLocker, LDM, and Storage Spaces are non-selectable as format targets in partition modes.
- **TOCTOU Protection (`StorageFingerprint`):** Captures and re-verifies partition table/UUID/size/offset fingerprints across root, EFI, optional `/home`, and swap devices immediately before destructive writes.
- **Destructive Command Isolation:** `wipefs`, `sgdisk --zap-all`, `mkfs.fat`, `grub-install --removable`, and `i386-pc` are structurally unreachable in Mode A, Mode B, and Mode C (verified by unit tests in `installer/tests/test_install.py`).

### Live UEFI QEMU Safety Proof (`builds/logs/qemu-partition-sddm-live.json`)
Executed inside the booted candidate UEFI ISO (`step_02.sh` and `step_03.sh`) against dual virtual GPT disks representing OS + Data separation and Multi-OS topologies (`EFI_COUNT=2`, `INSPECT_STORAGE_DUAL_TOPOLOGY=PASS`):

- **6/6 Fail-Closed Rejections Verified:**
  1. `REJECTED_AMBIGUOUS_MULTI_EFI=PASS` (2 ESPs without explicit disambiguation)
  2. `REJECTED_FAIL_CLOSED=/dev/vdb3` (protected/invalid target)
  3. `REJECTED_FAIL_CLOSED=/dev/vdb2` (protected/invalid target)
  4. `REJECTED_FAIL_CLOSED=/dev/vdb4` (protected/invalid target)
  5. `REJECTED_FAIL_CLOSED=/dev/vdb1` (ESP)
  6. `REJECTED_FAIL_CLOSED=/dev/vda` (whole disk path)
- **Live Execution & Untouched Sentinel Integrity:**
  - `VALIDATE_MODE_A_DEDICATED_PARTITION=PASS` → `MODE_A_EXECUTED=/dev/vda3` (`ext4` UUID `6e9b80b9-2706-406d-92b1-013fd197e854`)
  - `VALIDATE_MODE_C_UNALLOCATED=PASS` → `MODE_C_CREATED_AND_FORMATTED=/dev/vdb5` (`ext4` UUID `9e849e8b-3004-4417-9312-edcc2970e732`)
  - **`ALL_5_UNTOUCHED_SENTINELS_SHA256=EXACT_MATCH`:** All 5 pre-seeded sentinel partitions across both virtual disks matched their pre-execution SHA-256 digests byte-for-byte after both Mode A and Mode C ran.

---

## 8. EFI and Bootloader Handling

EFI is modeled as an **independent boot responsibility** rather than a Windows-specific artifact:

- **Mount & Preservation:** The explicitly selected existing ESP is mounted at `/boot/efi` and is **never formatted by default** in partition modes (`mkfs.fat` is unreachable).
- **GRUB EFI Installation:** Invokes `grub-install` with `--bootloader-id=MarkLinux` and **never** uses `--removable` (preserving any existing `/EFI/BOOT/BOOTX64.EFI` fallback loader).
- **NVRAM Resilience:** Attempts standard UEFI NVRAM registration first, with a controlled `--no-nvram` fallback if firmware NVRAM variables are read-only or unavailable in a given environment.
- **OS-Neutral Operation:** Functions identically on Linux-only single-disk or multi-disk systems without Windows.
- **Optional Windows Coexistence:** Only when `EFI/Microsoft/Boot/bootmgfw.efi` is actually discovered on the ESP does the installer generate a deterministic `/etc/grub.d/40_custom` chainload entry and verify `bootmgfw.efi` SHA-256 integrity before and after installation.

---

## 9. SDDM / LightDM Root Cause Analysis & Fix

### Forensic Proof
- Neither `lightdm*` packages nor `xfce4-session` ever existed in the repository, package lists (`packages.x86_64`), or build logs.
- The user-reported "LightDM-like login screen" and session bounce-back were caused by two compounding defects in the live/installed SDDM stack:
  1. **Unthemed SDDM default greeter:** Without a properly applied `Current=maya` theme drop-in and valid `/var/lib/sddm/state.conf` permissions, SDDM fell back to its stark default greeter visually resembling LightDM.
  2. **Broken alphabetically-first Wayland session (`hyprland-uwsm.desktop`):** `hyprland` ships `/usr/share/wayland-sessions/hyprland-uwsm.desktop`, which sorts alphabetically before `mark-hyprland.desktop`. Because `uwsm` is not installed in the profile, selecting/defaulting to `hyprland-uwsm.desktop` immediately failed and bounced the user back to the greeter.

### Implemented Fixes
1. **SDDM Greeter Configuration:** `os/arch-base/profiles/desktop/airootfs/etc/sddm.conf.d/10-marklinux.conf` sets `Current=maya` and explicitly selects the Mark Linux Hyprland session.
2. **Pacman ALPM Session Masking Hook:** `os/arch-base/profiles/desktop/airootfs/etc/pacman.d/hooks/97-marklinux-sddm-sessions.hook` automatically masks `hyprland-uwsm.desktop` (backed by `usr/share/marklinux/sddm/hyprland-uwsm.disabled.desktop`) on install and upgrades so it can never hijack session selection.
3. **SDDM State Ownership:** `/var/lib/sddm/state.conf` directory and state permissions enforced as `sddm:sddm` `0750`.
4. **VT1 TTY Guard:** `os/arch-base/profiles/desktop/airootfs/etc/skel/.bash_profile` strictly guards manual TTY1 launch so it cannot hijack SDDM-managed sessions.
5. **Per-User Session Logging:** `os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-session` writes per-user diagnostics instead of colliding on a shared path.
6. **Autologin & Recovery Test Alignment:** `autologin.conf` uses `Relogin=false` (so logging out returns cleanly to SDDM rather than loop-relogging), and `core/mark-recovery-usb/tests/live_rootfs_tests.rs` was updated to assert `Relogin=false`.
7. **Deep-ISO LightDM Prohibition:** Automated profile checks verify zero `lightdm` packages or systemd unit files exist in the profile or built ISO.

---

## 10. Login Test Results

Verified live inside UEFI QEMU (`builds/logs/qemu-partition-sddm-live.json`, `step_01.sh`, duration `12.59s`, `rc=0`):

| Check | Observed Live Result |
| :--- | :--- |
| UEFI Firmware Boot | `FIRMWARE_EFI=YES` |
| Display Manager Active | `SDDM_ACTIVE=active` |
| `display-manager.service` Symlink | `DM_LINK=/usr/lib/systemd/system/sddm.service` |
| LightDM Package Presence | `LIGHTDM_PKG=ABSENT` |
| LightDM Systemd Units | `LIGHTDM_UNITS=0` |
| SDDM `10-marklinux.conf` | `SDDM_10_MARKLINUX=OK` |
| `hyprland-uwsm.desktop` Masked | `UWSM_HIDDEN=OK` |
| `mark-hyprland.desktop` Present | `MARK_HYPRLAND_DESKTOP=OK` |
| `.bash_profile` VT1 TTY Guard | `BASH_PROFILE_TTY_GUARD=OK` |
| Live Hyprland Session Running | `HYPRLAND_PID=780` |
| SDDM State After Logout | `SDDM_AFTER_LOGOUT=active` |
| LightDM Absent After Logout | `NO_LIGHTDM_AFTER_LOGOUT=OK` |
| Bundled `mark-installer-ui` SHA-256 | `6bcc43660dfc9d8f7a6f22de0efca317a19ab54f059545a0f140e0be7dba6ec1` |
| Bundled `mark-installer-ui` Shared Libs | `INSTALLER_UI_MISSING_LIBS=NONE` |
| Step Result | `STEP_01=PASS` |

> **Honest Scope Note:** Full end-to-end reboot into a newly installed disk followed by interactive GUI password authentication at the SDDM greeter was **not** executed under headless QEMU TCG. That step remains for bare-metal / interactive GUI verification (see Section 15).

---

## 11. Test Totals

| Test Suite / Gate | Result | Details |
| :--- | :--- | :--- |
| `installer/tests/` (total) | **83/83 PASS** | `test_partition.py`: **35/35** (incl. flat `lsblk` regression), `test_install.py`: **40/40**, `test_plan.py`: **8/8** |
| `installer-qt` (`ctest` in Arch ext4) | **1/1 target — 100% PASS** | `tst_installer_controller` passed |
| `tests/test_desktop_iso_profile.py` | **25 OK** (`1` skipped) | Profile, SDDM, and LightDM-prohibition assertions |
| `tests/test_custom_repo.py` | **16/16 PASS** | Custom repo packaging & metadata checks |
| `tests/test_native_arch_handoff.py` | **13/13 PASS** | Native Arch handoff verification |
| `tests/test_pacman_gpg_trust.py` | **5/5 OK** (`1` skipped) | Pacman GPG trust verification |
| `tests/test_mai_broker_and_runtime.py` | **9/9 PASS** | Unrelated MAI subsystem preservation check |
| `tests/validate_source.py` | **PASS** | Repository source validation |
| Live UEFI QEMU (`builds/logs/qemu-partition-sddm-live.json`) | **3/3 steps PASS** | `overall=PASS`, `boot_seconds=122.02` (`step_01.sh`: 12.59s, `step_02.sh`: 15.38s, `step_03.sh`: 7.60s) |
| Workstream J Independent Security & Preservation Review | **`APPROVED`** | `0` HIGH, `0` MEDIUM, `3` LOW informational findings |

---

## 12. Candidate ISO Path, Size, and SHA-256

All rework artifacts were built into isolated candidate directories without modifying frozen release paths:

### Candidate Desktop ISO
- **Path:** `builds/iso/candidates/partition-sddm/marklinux-0.0.3_dev_021226_11911-x86_64.iso`
- **Manifest:** `builds/iso/candidates/partition-sddm/marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json`
- **Size:** `2,778,873,856` bytes
- **ISO SHA-256:** `d7754108a105fc988c304fde56b7f51a94d10c3a88e0d22acbbcbb9872f4ccbe`
- **`airootfs.erofs` SHA-256:** `fefc6ba82c9ed0c346410142700c1641cd2c6f0c792a59e4e1ced47c2bdc417d` (`2,660,159,488` bytes)
- **Kernel:** `7.3.9.zen1-1` (`vmlinuz-linux-zen`: `18,768,384` bytes; `initramfs-linux-zen.img`: `41,310,623` bytes)
- **Packages:** `declared_packages_verified=136`, `installed_packages_total=701`
- **EROFS SUID Check:** `raw_erofs_suid=4755` (`direct_erofs_v1_inode_i_mode_cross_checked_with_dump_erofs`)
- **GPG Custom Repo Key:** `CBEFE99BB25746A8D6B19D7338E5507BA2570E73`

### Candidate Qt6 Installer UI Binary
- **Path:** `builds/artifacts/candidates/partition-sddm/mark-installer-ui-x86_64-unknown-linux-gnu`
- **SHA-256 File:** `builds/artifacts/candidates/partition-sddm/mark-installer-ui-x86_64-unknown-linux-gnu.sha256`
- **SHA-256:** `6bcc43660dfc9d8f7a6f22de0efca317a19ab54f059545a0f140e0be7dba6ec1` (also verified identically inside the live booted ISO in `step_01.sh` with `INSTALLER_UI_MISSING_LIBS=NONE`)

---

## 13. Frozen Artifact Preservation

All frozen release artifacts, manifests, milestone documentation, and CI workflows were verified intact and unmodified:

| Frozen Resource | Verified SHA-256 / Status |
| :--- | :--- |
| `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (Frozen Desktop ISO) | `9a15ad2fccdb7d05d53b7fca840752dd0268ed6e62672afafc06a509cfe47818` (EXACT MATCH) |
| `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` | `4cb95f3278a277beaf6dc61f7d26fe32de3bda0f3fddec364d71e35fd05d84ac` (EXACT MATCH) |
| `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (Frozen Base ISO) | `5b59593a34ae4107e004576696723fc74f93972d00e36118a6f9a1ff557b46a9` (EXACT MATCH) |
| `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` | `54904629b6b1b972ffd9273d0b753d8c25e58ad077d67df2e1a537ed0eddd74d` (EXACT MATCH) |
| `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` | `9ed7bc57ce7d822aa60e87cac535fe930ce3a582037d784bcd5328b15b39a1bd` (EXACT MATCH) |
| `builds/artifacts/mark-installer-ui-x86_64-unknown-linux-gnu` (Frozen UI) | `2079443e23546d24507939e0513e660ffc96f240c6d80f6730f3c8c717622d04` (EXACT MATCH) |
| `builds/artifacts/mai-release-manifest.json` | `1ab6304371548b1b5fe3e0ffbc5c0e9a790747bedcef7709b09ac75cc8d5588f` (EXACT MATCH) |
| All 5 frozen manifests verified | EXACT MATCH |
| Milestone docs diff (`docs/M3.7`–`docs/M3.20`) | `M3_DIFF=0` |
| GitHub Actions workflows diff (`.github/workflows/`) | `GH_WF_DIFF=0` |
| Arch build environment mount hygiene | `ARCH_ENV_MOUNTED=NO` |

---

## 14. VMware Limitations

Per explicit user confirmation, **VMware Workstation Pro MAI/Waydroid black-screen behavior and degraded graphics performance are excluded from this rework's scope**:

- Virtualized VMware GPU/virgl/Wayland stacks do not represent Mark Linux's target hardware acceleration path for Hyprland + MAI/Waydroid.
- **Bare metal** is the authoritative verification environment for graphics rendering, Wayland compositor smoothness, and MAI/Waydroid display output.

---

## 15. Remaining Blockers & Honest Limitations

Before promoting `builds/iso/candidates/partition-sddm/marklinux-0.0.3_dev_021226_11911-x86_64.iso` to replace the frozen release ISO, the following validations remain outside headless QEMU TCG capabilities and must be performed on interactive GUI / bare-metal hardware:

1. **Full Installed-System Reboot & Interactive SDDM Greeter Auth:** Complete a full install onto a dedicated partition, reboot into the installed OS, and verify interactive password entry at the SDDM Maya greeter launching directly into `mark-hyprland.desktop` on bare metal (or interactive VMware GUI).
2. **Real Windows Boot Manager UEFI Handoff:** Validate the optional `/etc/grub.d/40_custom` Windows Boot Manager entry and firmware UEFI boot-menu coexistence on a physical machine or VM containing an actual Windows UEFI installation.
3. **Bare-Metal GPU & Compositor Validation:** Confirm Hyprland, SDDM Maya greeter rendering, and MAI/Waydroid display behavior on physical GPU hardware before release promotion.

---

## 16. Swarm Accounting

### Corrective Rework Pass (Dedicated OS Partition Installer + SDDM-Only Login)
- **Planned Workstreams / Task Units:** `11`
- **Subagents Actually Executed:** `9` (`75168d88`, `c6acd667`, `65421f13`, `cef47612`, `64fba8a2`, `311ea036`, `420bc1d0`, `6242741d`, plus Workstream K)
- **Peak Concurrent Workers:** `3`
- **Completed:** `9`
- **Failed:** `0`
- **Blocked:** `0`

### Preceding Dual-Boot + SDDM Pass (Audited & Reworked)
- **Subagents Executed:** `9`
- **Peak Concurrent Workers:** `3`
- **Completed:** `9`
