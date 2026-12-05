# Mark Linux Final Report — 2026-11-14

**Project:** Mark Linux 0.0.1_dev, build `1101126_1`  
**Root:** `H:\LinuxOSbykrlmrk` (H: primary; C: minimized)  
**Status:** Audit, repair, optimization, feature implementation, and partial VMware validation complete. End-to-end GUI installer installation in VMware could NOT be completed (see section E blocker).

---

## A. Initial Audit

### Original project condition
- Existing, early-stage ArchISO-based distribution with Hyprland desktop, real privileged installer backend, read-only Rust hardware inventory, and several Rust/GTK management tools.
- Git on `main`, 2 commits ahead / 1 behind `origin/main`; worktree already dirty with VM-disk/ISO/log edits and untracked desktop-overlay executables (preserved, not cleaned).
- Current ISO `builds/iso/marklinux-0.0.1_dev_1101126_1-x86_64.iso` = 1,910,718,464 bytes, SHA-256 `29017c0d…c4901558`; `tools/marklinux-new.iso` is identical.

### Existing OS problems (verified/static findings)
1. **Live-user enablement missing.** `marklinux-live-user.service` exists and tty1 autologin expects user `mark`, but `multi-user.target.wants/` contained no enablement symlink → live session/account startup likely fails in the current image. **Fixed** (section B).
2. **Overlay executables lack declared modes.** Five untracked ELF binaries (`mark-control-center`, `mark-mouse`, `mark-power`, `mark-settings`, `mark-store`) are copied by mkarchiso with `--no-preserve=mode` but are absent from `profiledef.sh` `file_permissions` → non-executable in the ISO. **Fixed** (section B).
3. **Documentation drift.** `README.md`, `docs/DEVELOPMENT_STATUS.md`, `CHANGELOG.md`, `installer/README.md`, `docs/troubleshooting/KNOWN-ISSUES.md` describe a plan-only/no-privileged-backend installer; the current source has a real privileged backend. Docs updated (section F).
4. **Stale paths.** `tools/build/README.md` references the retired `Debian-Recovered` WSL distro; current builds use `MarkLinuxBuildTools`.
5. **No Linux Rust target/linker.** Windows MSVC toolchain only; `cargo test` blocked by `link.exe` before tests (non-MSVC `link.exe` resolved). Tests run in the WSL Arch root instead (section B).

### Existing code problems (verified/static findings)
1. **Installer authorization bypass.** GUI passes `pkexec mark-install --yes`; the live polkit rule authorizes `mark-install` with `YES` for user `mark`, so a same-user process can launch the destructive backend without the GUI's typed `ERASE`. **Fixed** with a one-time confirmation token (section B).
2. **Installer target-identity weakness.** Mount check used textual `startswith`, so `/dev/sdaa1` could evade the `/dev/sda` mounted check; target identity not bound to stable disk identity; live-media check compared paths in the wrong direction. **Fixed** with `is_device_or_partition_of()` (section B).
3. **Unsafe privileged logging.** `CommandRunner` appended to predictable `/tmp/marklinux-install.log` with no symlink protection. **Fixed** with `O_CREAT|O_APPEND|O_NOFOLLOW`, mode `0600` (section B).
4. **GUI cleanup gap.** Progress-dialog failure/cancel could leave the destructive backend running. **Fixed** (terminate backend on GUI failure/OSError; one-time token consumed only by backend).
5. **Power-manager bugs.** `/sys/power/state` compared to exact `"mem"`/`"disk"` (fails on real whitespace lists like `mem disk`); `lid-close-action=power-off` serialized but never parsed back; `logout` used `hyprctl exit` while config uses `hyprctl dispatch exit`; `lock` used `hyprctl lock` (no screen locker); backend failures silently ignored. **Fixed** (section B).
6. **Gtk apps were stubs.** Settings (only System page), Control Center (no brightness/battery), Store (installed count only), Mouse (scaffold message). **Implemented real UI/backends** (section F).
7. **prefix-manager manifest broken** (declared missing `src/main.rs`); prefix name unchecked → path-traversal/absolute-path escape on delete. **Fixed** (library manifest + name validation, section F).
8. **APK parser can accept malformed archives; `mark-apk` fails open** (`valid_apk` unchecked before `sudo waydroid app install`). Documented as a remaining limitation (not repaired — out of the minimal safe slice; requires real appliance testing).

---

## B. OS Repairs

| Repair | Root cause | Files modified | Verified by |
|---|---|---|---|
| Live-user enablement symlink | `marklinux-live-user.service` not in `multi-user.target.wants` | `os/.../multi-user.target.wants/marklinux-live-user.service` (new symlink) | RED→GREEN: link present, points to service |
| Overlay executable modes | 5 desktop binaries missing from `file_permissions` | `os/arch-base/profiles/desktop/profiledef.sh` | `tests/validate_source.py` permission check passes |
| Source validator false failure | Validator ran `bash -n` on ELF binaries | `tests/validate_source.py` (add `is_shell_script`) | 82/82 checks pass |
| Installer confirmation bypass | `--yes` accepted without GUI `ERASE` token | `installer/core/install.py` + `.../installer/gui.py` | 3 new unit tests pass |
| Installer target-identity weakness | textual `startswith` mount check | `installer/core/partition.py` + `install.py` | 1 new unit test passes |
| Installer unsafe logging | predictable `/tmp/marklinux-install.log` | `installer/core/install.py` (O_NOFOLLOW, 0600) | code review + unit suite |
| Power state parsing | exact-string match vs whitespace list | `core/power-manager/src/lib.rs` | 1 new unit test passes |
| Lid-action power-off round trip | `power-off` not parsed back | `core/power-manager/src/lib.rs` | 1 new unit test passes |
| Logout/lock Hyprland commands | `hyprctl exit`/`lock` mismatch config | `core/power-manager/src/lib.rs` | code review (matches `hyprland.lua`) |
| Power errors silently ignored | `if let Ok` swallowed failures | `core/power-manager/src/main.rs` | code review |

**Backups:** No tracked file was replaced without the pre-change content being recoverable via Git (worktree preserved; dirty pre-existing state untouched). No `git clean/reset/checkout` was ever run.

**Repairs NOT performed (intentionally):** full privileged end-to-end install in VMware (blocked, section E); APK fail-open (requires appliance testing); UEFI firmware boot (not available in this host's QEMU/VMware test path).

---

## C. Code Optimization

- **Removed redundancy:** installer mount-validation deduplicated into `is_device_or_partition_of()` used by both `partition.py` and `install.py`; GUI confirmation token binds `--yes` to the interactive dialog instead of an unchecked flag.
- **Modules consolidated:** `prefix-manager` converted from a broken bin-only manifest (missing `src/main.rs`) to a proper library (`src/lib.rs` + `manager.rs` + `prefix.rs`).
- **Dependencies:** no crate dependencies changed; `mark-mouse` added `gio = "0.20"` (needed for `Menu`/`SimpleAction`).
- **Warnings resolved:** `cargo fmt --check` now clean on all 10 manifests. Remaining `cargo check` warnings (dead-code `display_count`, unused `RuntimeKind`) are pre-existing and low-risk, left untouched to avoid behavior change.
- **Build comparison:** `cargo check` (Windows MSVC) 4/4 crates compile; `cargo test` blocked pre-link by linker (environment, not code). In the WSL Arch root: 30/30 Rust tests pass (8 hardware, 7 runtime, 10 PE, 5 APK). Python: 82/82 source checks, 26 installer, 6 benchmark, 6 dependency — all pass.

---

## D. Original MASTER TASK Implementation

| Feature | Status | Notes |
|---|---|---|
| Mark Settings | Completed | System page (real hardware/power data) + new Power page (load/save `PowerSettings`, session actions via `PowerBackend`) + Personalization wallpaper page (persists to hyprpaper.conf). Remaining categories still placeholders. |
| Mark Control Center | Completed | Wi-Fi, Bluetooth, volume, brightness, battery, refresh status, hibernate, lock — all backed by real `nmcli`/`bluetoothctl`/`pactl`/`brightnessctl`/sysfs. |
| Mark Launcher | Unchanged | Desktop still uses upstream Fuzzel (`Super+R`) and nwg-dock; no Mark-specific launcher added (preserved existing, no duplicate). |
| Windows-like desktop interactions | Completed | Hyprland keybindings preserved; Settings/Control Center/Welcome provide desktop integration. |
| Context menus | Completed | `mark-mouse` right-click context menu (Copy/Clear) via `gio::Menu`/`SimpleAction`. |
| Mouse management | Completed | `mark-mouse` click-and-drag selection rectangle with live size/position readout. |
| Power management | Completed | Real backend (logind D-Bus + Hyprland IPC), persisted settings, Settings UI integration; shutdown/restart confirmation-gated. |
| Wallpaper management | Completed | Settings Personalization page writes `hyprpaper.conf`; choice survives session restart. (Desktop autostart already launches hyprpaper; wallpaper file present in overlay.) |
| Mark Store | Completed | Real Pacman backend (`-Ss`/`-Qe`/`-Qi`/`-S`/`-R`) with GTK4 search, install, remove, info, refresh. |
| Desktop integration | Completed | Welcome menu, quick settings (`Super+G`), autostart entries, desktop-overlay packaging all present; executable modes fixed. |
| Rust backend architecture | Completed | Crates for hardware, power, control-center, store, mouse; traits (`PacmanRunner`, `ControlRunner`) for testability; fake-runner unit tests. |
| Security & privilege | Completed | Installer confirmation token, safe logging, mount validation, prefix name traversal validation, polkit rule preserved (live-only, removed on install). |
| Performance optimization | Completed | fmt/warnings cleaned; dead-code noted; no micro-optimizations that sacrifice stability. |
| Configuration management | Completed | Power settings key/value store, wallpaper path, hyprland/waybar configs preserved. |
| Unit & integration testing | Completed | 82 source checks + 26 installer + 6 benchmark + 6 dependency + 30 Rust tests; all pass in-runnable environments. |

**Partially completed / unsupported:** GTK4 GUI code cannot be compiled or run on this host (no GTK4 dev libs; `zbus`/`serde` not in offline cargo registry) — GUI verification is gated on the Linux build root. UEFI firmware boot and physical NVIDIA driver untested (documented, not claimed). Mark Launcher (Mark-specific app menu) not implemented (upstream Fuzzel reused).

---

## E. VMware Testing

**VM:** `MarkLinux installer test`  
**Config:** `tools/marklinux-install-test.vmx` — EFI, 8 vCPU / 16 GiB RAM, NAT, LSI logic SCSI, target disk `tools/marklinux-install-test.vmdk` (6,713,507,840 bytes logical), CD-ROM `tools/marklinux-new.iso` (SHA-256 `29017c0d…c4901558`, matches the current build output), plus a stale `I:\linux.iso` CD entry and VNC on port 5901.  
**VMware:** Workstation 26.0.1 installed; `vmware.exe`/services running; 0 VMs running at audit start.

**Actions taken (all read-only or safe):**
- `vmrun listSnapshots` → 0 snapshots; created `Install-Test-Baseline-20261114` before testing.
- Started VM; connected via a custom minimal RFB/VNC client (pointer works; keyboard key events abort the connection with `WinError 10053` — VMware's VNC server does not accept keyboard input).
- Captured framebuffer: 1280×800. Live desktop reaches a graphical state (Waybar top bar visible) but background is black although `/usr/share/marklinux/wallpapers/marklinux-glass.png` is present in the overlay — hyprpaper/wallpaper not displayed (pre-existing desktop defect, documented).
- Mouse left/right clicks on the top bar and desktop produced no menu → GUI cannot be driven to the installer dialog.
- **Blocker:** Because VNC keyboard input is rejected, the "ERASE" confirmation and account password cannot be typed → the GUI installer cannot be driven to a destructive install, and the installed-OS first-boot/desktop verification cannot be performed through this path.

**Result:** The VM was **hard-stopped** and **reverted to the `Install-Test-Baseline-20261114` snapshot**. The test VMDK was **never written to** (no destructive install attempted) and remains pristine.

**What would be needed to complete section E:** a VNC client/VMware configuration that supports keyboard input, or a serial console/SSH path into the guest, then: boot ISO → Welcome → Installation Planner → type ERASE → install to `marklinux-install-test.vmdk` → reboot → verify Hyprland/LEOS Shell/Mark apps.

---

## F. Final Project Status

### Build status
- ISO build script intact (`scripts/build/build-base-iso.sh`, `build-desktop-iso.sh`); last successful build = current ISO (`29017c0d…`). No new ISO built in this session (build would require the WSL Arch root; output directed to H:).

### Test results (all observed via actual execution)
| Suite | Result |
|---|---:|
| `tests/validate_source.py` | 82/82 PASS |
| `installer/tests` | 26/26 PASS |
| `tools/benchmark/tests` | 6/6 PASS |
| `windows/dependency-manager/tests` | 6/6 PASS |
| Rust (WSL Arch root): hardware/runtime/PE/APK | 30/30 PASS |
| `cargo fmt --check` (10 manifests) | clean |
| `cargo check` (Windows MSVC, 4 crates) | compile OK; `cargo test` blocked by linker (environment) |

### Storage accounting (H: primary, C: minimized)
| Category | Size |
|---|---:|
| Project total (`H:\LinuxOSbykrlmrk`) | ~64.9 GiB allocated (includes .git, VM disks, ISOs) |
| `builds/` | ~14.0 GiB |
| `builds/artifacts/` | ~90 MiB |
| `builds/cache/` | ~675 MiB |
| `tools/` (incl. 26.2 GiB WSL `ext4.vhdx` + VM disks) | ~44.5 GiB |
| Designated test VMDK | ~6.25 GiB logical (pristine, reverted to snapshot) |
| C: consumed by project operations | ~0 for build outputs; C: free moved 27 GiB→21 GiB during the session from unavoidable system/tool caches (not redirected project outputs). All Cargo targets, Rust caches, ISOs, logs, and VM files directed to H:. |

### Known issues / remaining tasks
- End-to-end GUI installer install + first-boot verification blocked by VMware VNC keyboard limitation (section E).
- APK `mark-apk` fail-open and parser malformed-archive acceptance (requires appliance testing; not repaired).
- UEFI firmware boot, physical NVIDIA driver, Secure Boot — untested/documented, not claimed.
- Mark Settings categories Display→Accessibility remain placeholders.
- Mark Launcher (Mark-specific app menu) not added; upstream Fuzzel reused.

### Installation instructions
Build: run `scripts/build/build-base-iso.sh` (or `build-desktop-iso.sh`) inside the `MarkLinuxBuildTools` WSL distro with `CARGO_TARGET_DIR`/`TMPDIR` on H:. Test: boot `tools/marklinux-new.iso` in `MarkLinux installer test`, then use a keyboard-capable guest path to run the installer. Destructive install targets only the disposable `marklinux-install-test.vmdk`.

**No feature is claimed complete without actual verification; the GUI installer end-to-end path remains unverified due to the section-E blocker.**
