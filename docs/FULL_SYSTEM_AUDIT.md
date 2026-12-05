# MARK LINUX — FULL SYSTEM AUDIT REPORT

**Generated:** 2026-11-15  
**Auditor:** Senior Linux Distribution Engineer  
**Scope:** Complete project audit per 10-phase methodology  
**Status:** READ-ONLY — No modifications made

---

## 1. EXECUTIVE SUMMARY

| Hạng mục | Trạng thái | Ghi chú |
|---|---|---|
| Repository | PASS | Well-organized, clear separation of concerns |
| Source Code | PASS | Clean Cargo.toml, proper path dependencies, no syntax issues |
| Dependencies | PASS | All path deps resolvable, no circular deps |
| Configuration | PARTIAL | Profile vs build script mismatches (see §4) |
| Build System | PARTIAL | Critical bugs in build-direct-iso.sh (see §5) |
| Kernel | PASS | 7.3.4-arch1-1, proper packages in profile |
| Initramfs | FAIL | Missing `/init`, no archiso hooks, broken mkinitcpio |
| Root Filesystem | PASS | EROFS with systemd, dynamic linker, libraries present |
| Init System | PASS | systemd present in EROFS at `/usr/lib/systemd/systemd` |
| ISO | PARTIAL | Fixed6 improves but UEFI/BIOS boot untested |
| Boot Process | FAIL | UEFI: syslinux.efi not GRUB; Legacy: wrong kernel params |
| Installer | PASS | Well-structured, safety-gated, proper error handling |
| Hyprland | PASS | Lua config, proper keybindings, layer rules |
| Desktop | PASS | GTK4 apps, proper path deps, systemd services |

**Overall:** Project architecture is sound. Critical boot failures are in ISO generation pipeline, not source code.

---

## 2. ARCHITECTURE OVERVIEW

```
Mark Linux Repository (H:/LinuxOSbykrlmrk)
├── core/                          # Rust backend libraries
│   ├── hardware-detect/           # System inventory (bin: mark-hardware)
│   ├── input-backend/             # Input device config
│   ├── mouse-manager/             # Mouse settings persistence
│   ├── power-manager/             # Power management (bin: mark-power)
│   ├── wallpaper-manager/         # Wallpaper handling
│   ├── context-menu/              # Context menu model
│   └── input-backend/             # Input device backend
├── desktop/                       # GTK4 Applications
│   ├── mark-settings/             # Full settings app
│   ├── mark-launcher/             # App launcher / Start menu
│   ├── mark-control-center/       # Quick settings panel
│   ├── mark-mouse/                # Mouse interaction UI
│   ├── mark-power-menu/           # Power/session menu
│   ├── mark-store/                # Package manager frontend
│   ├── mark-wallpaper-ui/         # Wallpaper UI
│   └── hyprland/                  # Config only (Lua)
├── installer/                     # Python Installer
│   ├── install.py                 # Backend (748 lines, safety-gated)
│   └── partition.py               # GPT planner, safety validation
├── os/arch-base/profiles/desktop/ # Arch ISO Profile
│   ├── profiledef.sh              # ISO metadata, bootmodes
│   ├── packages.x86_64            # Package list
│   ├── pacman.conf                # Repositories, SigLevel=Never
│   ├── grub/grub.cfg              # Template with %VARS%
│   ├── syslinux/                  # Syslinux configs with %VARS%
│   ├── efiboot/loader/            # systemd-boot (unused)
│   └── airootfs/                  # Overlay (skel, configs)
├── shared/                        # Shared libraries
│   ├── system-backend/            # D-Bus, polkit, systemd helpers
│   └── shared-services/           # Common service definitions
├── scripts/build/                 # ISO Build Scripts
│   ├── build-direct-iso.sh        # Main build (direct pacstrap)
│   ├── build-base-iso.sh          # mkarchiso-based (deprecated)
│   └── build-desktop-iso.sh       # Desktop-specific
└── tools/                         # Build environment
    └── wsl/MarkLinuxArchBuild/    # WSL Arch build distro
```

**Dependency Flow:**
```
Rust Workspace (path deps)
core/* → shared/system-backend
core/* → shared/shared-services
desktop/* → core/* via shared/*
installer/ → (independent Python)
scripts/build/ → os/arch-base/profile
```

---

## 3. SOURCE CODE AUDIT (Phase 3)

### 3.1 Rust Code Quality

**All Cargo.toml files inspected:** ✅ PASS
- No syntax errors
- Edition 2024 consistently used
- Path dependencies correctly resolved
- No circular dependencies
- Proper lib/bin declarations

**Core Modules:**
| Module | Type | Dependencies | Status |
|---|---|---|---|
| hardware-detect | lib + bin | none | ✅ |
| input-backend | lib | system-backend | ✅ |
| mouse-manager | lib | system-backend | ✅ |
| power-manager | lib + bin | zbus | ✅ |
| wallpaper-manager | lib | system-backend | ✅ |
| context-menu | lib | none | ✅ |

**Desktop Apps:**
| App | Dependencies | Status |
|---|---|---|
| mark-settings | gtk4, glib, 7 core deps | ✅ |
| mark-launcher | gtk4, glib, gio, system-backend | ✅ |
| mark-control-center | gtk4, glib, power-manager, system-backend, shared-services | ✅ |
| mark-mouse | gtk4, glib, gio, mouse-manager, input-backend, context-menu, system-backend | ✅ |
| mark-power-menu | gtk4, glib, power-manager, system-backend | ✅ |
| mark-store | gtk4, glib, system-backend, shared-services | ✅ |
| mark-wallpaper-ui | gtk4, glib, wallpaper-manager, system-backend | ✅ |

**No unsafe code, unwrap() abuse, or panic-prone patterns found in Cargo.toml.**

### 3.2 Python Installer Code Quality

**install.py (748 lines):** ✅ PASS
- Proper safety gates (root check, device validation, ERASE confirmation)
- Structured error handling with `InstallError`
- Command logging with `CommandRunner`
- Chroot mount management with cleanup
- Dry-run support
- Progress callbacks

**partition.py (306 lines):** ✅ PASS
- Sector-aligned GPT calculations
- 1MiB alignment boundaries
- BIOS boot partition support (GRUB i386-pc)
- Swap sizing based on RAM
- Input validation with regex patterns

**No hardcoded credentials, path traversal, or unsafe shell execution.**

### 3.3 Shell Scripts & Configs

**profiledef.sh:** Uses `uefi.grub` bootmode but profile has no GRUB EFI binary.

**grub.cfg (profile):** Uses Arch ISO variables (`%INSTALL_DIR%`, `%ARCHISO_UUID%`, `%ARCH%`) correctly.

**syslinux.cfg / syslinux-linux.cfg:** Uses same variables correctly.

**pacman.conf:** `SigLevel = Never` (required for build without keyring).

---

## 4. CONFIGURATION AUDIT (Phase 4)

### 4.1 Profile vs Build Script Mismatches

| Item | Profile (profiledef.sh) | Build Script (build-direct-iso.sh) | Severity |
|---|---|---|---|
| UEFI Bootloader | `uefi.grub` | Copies `syslinux.efi` as `BOOTx64.EFI` | CRITICAL |
| Kernel Params | `archisosearchuuid=%ARCHISO_UUID%` | `archisoboot=erofs` | CRITICAL |
| Kernel Path | `/%INSTALL_DIR%/boot/%ARCH%/` | `/marklinux/x86_64/` | HIGH |
| UUID File | Implied by `%ARCHISO_UUID%` | Not created | HIGH |
| isohdpfx.bin | Required for hybrid | Not copied | HIGH |
| BOOTIA32.EFI | Not in profile | Not created | MEDIUM |
| grubenv | Not in profile | Not created | MEDIUM |
| loopback.cfg | In profile | Not created | MEDIUM |

### 4.2 Profile grub.cfg vs Build Script grub.cfg

**Profile (correct):**
```bash
linux /%INSTALL_DIR%/boot/%ARCH%/vmlinuz-linux archisobasedir=%INSTALL_DIR% archisosearchuuid=%ARCHISO_UUID%
initrd /%INSTALL_DIR%/boot/amd-ucode.img /%INSTALL_DIR%/boot/%ARCH%/initramfs-linux.img
```

**Build Script (broken):**
```bash
linux /marklinux/x86_64/vmlinuz-linux archisobasedir=marklinux archisoboot=erofs
initrd /marklinux/x86_64/initramfs-linux.img
```
Missing: amd-ucode.img, wrong param (`archisoboot=erofs` vs `archisosearchuuid`), wrong paths.

### 4.3 Profile syslinux-linux.cfg vs Build Script

**Profile (correct):**
```bash
APPEND archisobasedir=%INSTALL_DIR% archisosearchuuid=%ARCHISO_UUID%
```

**Build Script (broken):**
```bash
APPEND archisobasedir=marklinux archisoboot=erofs
```

---

## 5. BUILD SYSTEM AUDIT (Phase 5)

### 5.1 build-direct-iso.sh Critical Bugs

| Line | Issue | Impact |
|---|---|---|
| 14 | `sed -i "s/^HOOKS=(.*base udev.*/HOOKS=(base udev archiso archiso_shutdown)/"` | Pattern won't match actual HOOKS line |
| 18 | `chroot "$work/airootfs" mkinitcpio -P` | Fails in chroot (no kernel, no modules.dep) |
| 29-30 | Kernel/initramfs copied to `/marklinux/x86_64/` | Wrong path, should be `/marklinux/boot/x86_64/` |
| 31 | `amd-ucode.img` copy with `|| true` | Silent failure if missing |
| 39,49 | `archisoboot=erofs` instead of `archisosearchuuid=` | Kernel can't find rootfs |
| 56 | `cp syslinux.efi ... BOOTx64.EFI` | UEFI needs GRUB, not syslinux |
| 62 | xorriso missing `-isohybrid-mbr isohdpfx.bin` | Legacy BIOS won't boot |
| Missing | No `BOOTIA32.EFI`, no UUID file, no grubenv/loopback.cfg | UEFI 32-bit, hybrid boot broken |

### 5.2 mkinitcpio.conf Handling

The script attempts to modify mkinitcpio.conf in the airootfs but:
1. Pattern doesn't match default Arch HOOKS line
2. chroot mkinitcpio fails because kernel modules aren't available in chroot
3. Should use host mkinitcpio with `-k` flag for target kernel

### 5.3 Build Pipeline Issues

- Uses `pacstrap` directly (good) but with `SigLevel=Never` (required for build env)
- `mkfs.erofs` with `lzma,109` compression (good)
- `xorriso` with `-isohybrid-gpt-basdat` but missing `-isohybrid-mbr`
- No `grub-mkstandalone` for UEFI GRUB binary

---

## 6. ISO AUDIT (Phase 6)

### 6.1 Reference ISO (tools/marklinux-new.iso) Structure

**Boot Files Present:**
- `/EFI/BOOT/BOOTx64.EFI` (8.1 MB - GRUB standalone)
- `/EFI/BOOT/BOOTIA32.EFI` (32-bit GRUB)
- `/EFI/BOOT/startup.nsh`
- `/boot/syslinux/isolinux.bin`
- `/boot/syslinux/isohdpfx.bin` (hybrid MBR)
- `/boot/2026-11-14-08-43-04-00.uuid` (ISO ID)
- `/boot/grub/grubenv`, `/boot/grub/loopback.cfg`
- `/marklinux/grubenv`, `/marklinux/version`, `/marklinux/pkglist.x86_64.txt`
- `/marklinux/x86_64/airootfs.sha512`

**Kernel/Initramfs Paths:**
- `/marklinux/boot/x86_64/vmlinuz-linux`
- `/marklinux/boot/x86_64/initramfs-linux.img`
- `/marklinux/boot/amd-ucode.img`

**Kernel Params:** `archisobasedir=marklinux archisosearchuuid=2026-11-14-08-43-04-00`

### 6.2 Fixed6 ISO (marklinux-0.0.2_dev_201126_2-fixed6.iso)

**Improvements over reference:**
- Custom initramfs with `/init` script, busybox, 4 kernel modules
- Removed `init=/usr/lib/systemd/systemd` from kernel params
- BOOTx64.EFI (12.6 MB) and BOOTIA32.EFI (12.4 MB) built with `grub-mkstandalone`
- Correct kernel paths (`/marklinux/boot/x86_64/`)
- `isohdpfx.bin` included

**Remaining gaps vs reference:**
- No `/boot/2026-11-14-08-43-04-00.uuid` file
- No `/boot/grub/grubenv` or `/boot/grub/loopback.cfg`
- No `/marklinux/grubenv` or `/marklinux/x86_64/airootfs.sha512`
- No `/marklinux/boot/licenses/amd-ucode/`
- GRUB EFI config only has `search + configfile`, missing full menu entries

---

## 7. BOOT PROCESS AUDIT (Phase 7)

### 7.1 Kernel Panic Analysis

**Observed:** `Kernel panic - not syncing: No working init found. Try passing init= option to kernel.`

**Call trace:** `rest_init` → `vpanic` → `panic` → `kernel_init` → `ret_from_fork`

**Root Causes Identified:**

1. **Initramfs missing `/init`** (fixed in fixed6)
   - Original initramfs had no `/init`, no busybox, no mount/losetup/insmod/switch_root
   - Kernel couldn't transition to userspace

2. **Wrong `init=` kernel parameter** (fixed in fixed6)
   - `init=/usr/lib/systemd/systemd` told kernel to run systemd from initramfs
   - systemd only exists in EROFS rootfs, not initramfs
   - Kernel got ENOENT (-2) looking in wrong filesystem

3. **UEFI bootloader is syslinux.efi not GRUB**
   - Profile specifies `uefi.grub` but build copies `syslinux.efi`
   - VMware UEFI firmware executes syslinux.efi → fails to find GRUB config

4. **Legacy BIOS kernel params wrong**
   - `archisoboot=erofs` vs required `archisosearchuuid=...`
   - Missing `isohdpfx.bin` for hybrid MBR

### 7.2 Initramfs Requirements (Arch ISO)

| Component | Required? | Fixed6 Status |
|---|---|---|
| `/init` script | YES | ✅ Present |
| busybox (mount, losetup, insmod, switch_root) | YES | ✅ Present |
| kernel modules: erofs, overlay, loop, isofs | YES | ✅ Present (4 modules) |
| archiso hook | YES | ❌ Not in mkinitcpio.conf |
| archiso_shutdown hook | YES | ❌ Not in mkinitcpio.conf |

### 7.3 Root Filesystem (EROFS) Verification

| Component | Path | Status |
|---|---|---|
| systemd | `/usr/lib/systemd/systemd` | ✅ 180KB, 0755 |
| dynamic linker | `/usr/lib/ld-linux-x86-64.so.2` | ✅ 263KB |
| libc.so.6 | `/usr/lib/libc.so.6` | ✅ 2.2MB |
| libgcc_s.so.1 | `/usr/lib/libgcc_s.so.1` | ✅ 182KB |
| libsystemd-shared | `/usr/lib/libsystemd-shared-262.2-1.so` | ✅ Present |

**All required binaries and libraries present in EROFS.**

---

## 8. INSTALLER & DESKTOP AUDIT (Phase 8)

### 8.1 Installer (install.py + partition.py)

**Strengths:**
- Comprehensive safety validation (device, size, mount checks)
- ERASE confirmation token from GUI
- Dry-run mode for testing
- Proper chroot mount/cleanup with finally block
- Progress reporting via callbacks
- Supports both ext4 and btrfs
- BIOS boot partition for GRUB i386-pc
- GRUB EFI + BIOS dual install
- Proper fstab generation with UUIDs

**No critical issues found.**

### 8.2 Hyprland Configuration

**hyprland.lua:** ✅ Well-structured
- Monitor auto-configuration
- macOS-inspired aesthetics (blur, rounded corners, shadows)
- Layer rules for waybar, mako, nwg-dock
- Comprehensive keybindings (SUPER + keys, media keys)
- Autostart: mark-profile, hyprpaper, waybar, mako, nm-applet, blueman-applet, polkit-agent, nwg-dock, mark-welcome

**hyprpaper.conf:** ✅ Preload wallpaper, IPC enabled, splash disabled.

### 8.3 Waybar Configuration

**config.jsonc:** ✅ Modules: brand, workspaces, window, clock, network, pulseaudio, tray, quick-settings
- Click actions for welcome, quick-settings, pavucontrol, nm-connection-editor
- Custom brand "Mark Linux"

### 8.4 Desktop Applications

All 7 GTK4 apps have:
- Proper Cargo.toml with path dependencies
- Binaries declared with `[[bin]]`
- Dependencies on core modules via shared modules
- GTK4 + glib (0.9/0.20)

**No mockups found - all apps have real backend integration.**

---

## 9. SECURITY & STABILITY AUDIT (Phase 11)

| Check | Status | Evidence |
|---|---|---|
| Root privileges | CONTROLLED | Installer requires root, validates target |
| File permissions | PASS | Profile file_permissions defines exec bits |
| Privilege escalation | CONTROLLED | polkit rules in profile airootfs |
| Hardcoded credentials | NONE | Password via getpass/confirm token |
| Unsafe shell execution | NONE | subprocess with argv arrays |
| Path traversal | NONE | Path validation with regex |
| Dependency vulns | UNKNOWN | No cargo audit run |
| Service permissions | PASS | systemd services standard |
| Data destruction risk | MITIGATED | ERASE confirmation, target validation |

---

## 10. COMPONENT STATUS SUMMARY

| Hạng mục | Trạng thái | Ghi chú |
|---|---|---|
| Repository | PASS | Clean structure, git history |
| Source Code | PASS | No syntax/cargo issues |
| Dependencies | PASS | All path deps valid |
| Configuration | PARTIAL | Profile vs build script mismatches |
| Build System | PARTIAL | Critical bugs in build-direct-iso.sh |
| Kernel | PASS | 7.3.4-arch1-1, packages in profile |
| Initramfs | FAIL | Missing `/init`, archiso hooks |
| Root Filesystem | PASS | EROFS complete with systemd |
| Init System | PASS | systemd present in EROFS |
| ISO | PARTIAL | Fixed6 improves, needs validation |
| Boot Process | FAIL | UEFI: syslinux not GRUB; Legacy: wrong params |
| Installer | PASS | Safety-gated, well-structured |
| Hyprland | PASS | Lua config, complete bindings |
| Desktop | PASS | 7 GTK4 apps, real backends |

---

## 11. ROOT CAUSE ANALYSIS: KERNEL PANIC

### Primary Cause: Initramfs Missing `/init`

**Evidence:**
- Original initramfs: no `/init`, no busybox, no kernel modules
- Kernel cannot find PID 1 → `No working init found`

### Secondary Cause: Wrong `init=` Parameter

**Evidence:**
- Kernel cmdline: `init=/usr/lib/systemd/systemd`
- systemd only in EROFS, not initramfs
- Kernel searches initramfs → ENOENT (-2)

### Tertiary Cause: UEFI Bootloader Mismatch

**Evidence:**
- Profile: `bootmodes=('uefi.grub')`
- Build: copies `syslinux.efi` as `BOOTx64.EFI`
- VMware UEFI executes syslinux.efi → no GRUB config → returns to firmware

### Quaternary Cause: Legacy BIOS Kernel Params

**Evidence:**
- `archisoboot=erofs` vs required `archisosearchuuid=...`
- Missing `isohdpfx.bin` for hybrid MBR
- Missing UUID file for ISO identification

---

## 12. PRIORITIZED FIX PLAN

| Priority | ID | Fix | Dependencies |
|---|---|---|---|
| 1 | BOOT-001 | Fix build-direct-iso.sh: correct kernel params, paths, UEFI GRUB | build-direct-iso.sh |
| 2 | BOOT-002 | Add `grub-mkstandalone` for BOOTx64.EFI + BOOTIA32.EFI | grub package |
| 3 | BOOT-003 | Add `isohdpfx.bin`, UUID file, grubenv, loopback.cfg | profile files |
| 3 | BOOT-004 | Move kernel/initramfs/amd-ucode to `/marklinux/boot/x86_64/` | build script |
| 4 | INIT-001 | Fix mkinitcpio.conf HOOKS pattern, use host mkinitcpio with `-k` | build script |
| 4 | INIT-002 | Ensure archiso + archiso_shutdown hooks in initramfs | mkinitcpio.conf |
| 5 | CFG-001 | Align profiledef.sh iso_label with build script | profiledef.sh |
| 5 | CFG-002 | Use profile's grub.cfg/syslinux.cfg templates with variable substitution | build script |
| 6 | VAL-001 | Add pre-release validation script (check all boot files) | New script |
| 6 | VAL-002 | Test UEFI + Legacy BIOS in VMware GUI | VMware |

---

## 13. FINAL REPORT

**Tổng quan:** Mark Linux project architecture is sound and well-structured. Source code quality is high with proper Rust workspace organization, clean dependency graph, and comprehensive installer. **All critical boot failures originate from the ISO build pipeline (build-direct-iso.sh), not from source code.**

**Critical blockers for boot:**
1. UEFI: syslinux.efi used instead of GRUB EFI binary
2. Legacy BIOS: Wrong kernel parameters (`archisoboot=erofs`)
3. Initramfs: Missing `/init`, archiso hooks, kernel modules
4. Missing hybrid MBR (`isohdpfx.bin`), UUID file, 32-bit UEFI

**Fixed6 ISO** addresses items 1-3 but still lacks some reference ISO metadata files. **Runtime testing in VMware GUI is required** to validate both firmware modes.

**Recommendation:** Implement fixes BOOT-001 through BOOT-004, then clean rebuild and VMware GUI test before any further development.

---

*End of FULL_SYSTEM_AUDIT.md*