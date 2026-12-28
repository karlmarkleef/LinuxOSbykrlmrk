# Mark Linux `0.0.3_dev` — MAI Final Acceptance Master Document

**Date:** 2026-12-28  
**Version:** `0.0.3_dev` (`BUILD_ID=021226_11911`)  
**Repository:** `/mnt/h/LinuxOSbykrlmrk` (branch `main`, HEAD `9718e29918c74126348dea7b0d939dce3a088e07`)  
**Candidate ISO:** `builds/iso/candidates/0.0.3_dev-beta-rc1/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`3b63d1b01468ab4d52bf9d637689fead5afc9e8910ee1372a4c9211544f51ca3`)  
**Release Decision:** **`BETA_CANDIDATE_RUNTIME_VALIDATION_BLOCKED`**

---

## 1. Final Architecture

- **Linux Foundation:** Arch Linux x86_64 base (`linux-zen` `7.3.11.zen1-2`, dual Intel/AMD microcode, `systemd`, `NetworkManager`, `PipeWire`, `BlueZ`, `SDDM`, `Hyprland`, `Caelestia/Quickshell`, `696` installed packages across `136` declared desktop packages + `5` cryptographically signed `[marklinux-custom]` AUR packages).
- **Android Platform:** Waydroid (Android 13 / LineageOS 20) over Linux LXC + Kernel BinderFS (`mark-binderfs.service`).
- **MAI Management & Security Layer:**
  - Least-privilege root broker daemon `mark-waydroid-brokerd` (`SO_PEERCRED` peer auth, `21` allowlisted fixed-argv ops, `47` allowlisted properties, zero `shell=True`, symlink-safe Unix socket).
  - Rust workspace (`android/`): `mai-core`, `mai-package-manager` (`mai-package-service` binary), `mai-security-manager`, `mai-waydroid-adapter` (21/21 broker parity, `BrokerDisplayBackend`, `BrokerMultitaskingBackend`, `WindowResizeCoordinator`, `MultitaskingManager`, `AppCompatibilityClass`), `apk-installer` (`mark-apk-inspector`, v1/v2/v3 APK signature verifier), plus standalone hardened `mai-bluetooth-bridge` (`SO_PEERCRED` + `--unix-socket`).
  - Desktop/Hyprland integration: `mark-waydroid-resize-daemon`, `mark-waydroid-configure`, `mark-waydroid-net-setup` / `mark-waydroid-net-check`, `mark-arm-bridge`, `mark-apk-review-install`, `mark-waydroid-verify-images`, `pyclip` Wayland clipboard bridge.

## 2. Implemented Components

| Subsystem | Components | Status |
| :--- | :--- | :---: |
| **Android Runtime & Broker** | `mark-waydroid-brokerd` (21 ops, 47 props, AOSP 13 multi-line `dumpsys` + `--activity-reorder-to-front` `task_focus`, auto-unfreeze `am_start`), `mark-binderfs-setup`, `mark-waydroid-verify-images`, `50-mark-waydroid` sleep hook | **Source & Unit Verified** |
| **Package Manager & APK Lifecycle** | `mai-package-service` (`c5cbf08c...`), `apk-installer` (v1/v2/v3 sig verify, 12/12 Google `apksigner` vectors), `mark-apk-review-install`, `mark-apk`, Launcher `.desktop` sync & cleanup, journal recovery | **Source & Mocked E2E Verified** |
| **Teto ARM64 Native Bridge** | `mark-arm-bridge` (`teto_only_arm64_policy`, default `teto`), `native_bridge.rs` (`Teto` `arm64_ready()` requiring `android-mmap-noreserve` & no `armeabi-v7a`), pre-install ARM32 rejection (`UnsupportedArchitecture`), `arm64-v8a + x86` preflight fix | **Source, Unit & AMD Chroot Verified** |
| **Android Desktop Multitasking & Resize** | `display.rs` (`BrokerDisplayBackend`, `WindowResizeCoordinator`), `multitasking.rs` (`BrokerMultitaskingBackend`, `MultitaskingManager`, `SnapLayout`, `OverviewEntry`, `CompatibilityProfile`, 6-class `AppCompatibilityClass`), `mark-waydroid-resize-daemon` (`MultiWindowResizeCoalescer`, address keying, monitor-relative coords, commit-after-success retry, 250ms drag-resize poll, `closewindow` eviction), `hyprland.lua` floating mouse binds | **Source & Unit/Mocked Verified** |
| **System Integration** | Dynamic-interface `mark-waydroid-net-setup`/`check` + NM dispatcher, hardened `mai-bluetooth-bridge` (`abd8cdfa...`), PipeWire audio, `pyclip` clipboard, notifications, shared storage boundaries | **Source & Unit/Netns Verified** |
| **Installer & First-Boot Hardening** | Qt6 `mark-installer-ui` (`d47abbe0...`, Dedicated OS Partition gate PASS), `install.py` (`2777eeeb...`: removes `10-archiso.conf` root SSH password login, restores `/etc/resolv.conf -> stub-resolv.conf`, `O_NOFOLLOW` bounded confirm-token read), non-interactive `systemd-firstboot`, 9-field `/etc/shadow`, `0750` `/etc/sudoers.d` & `/etc/polkit-1/rules.d`, `mark-profile` user-preference preservation, `mark-win-launch` injection/traversal fix | **Source, Unit & Static EROFS Verified** |

## 3. Runtime Dependencies

- **Required on Bare-Metal Host:** Linux kernel with `CONFIG_ANDROID_BINDERFS=y` (`linux-zen` `7.3.11.zen1-2` shipped in ISO), `/dev/binderfs`, LXC (`lxc-attach`, `lxc-unfreeze`), Waydroid 1.6.x + Android 13 / LineageOS 20 `system.img`/`vendor.img`, Hyprland Wayland compositor (`hyprctl` + `.socket2.sock`), PipeWire, NetworkManager, BlueZ (when Bluetooth hardware is present), GPU EGL/GLES/Vulkan stack.
- **Not Present in Current Build Host (WSL2):** `/dev/binderfs`, `/dev/kvm`, `waydroid`, `hyprctl`, `pactl`, `bluetoothctl`, `nmcli`, bare-metal RTX 2060 SUPER GPU, physical Intel CPU.

## 4. Supported ABI Policy (Strictly Enforced)

| APK ABI | Active MAI Policy | Verification |
| :--- | :--- | :--- |
| **`x86_64`** | Native execution | Unit/E2E + AMD Ryzen 5 5600X chroot (`VLC-Android-3.7.1-x86_64`) **PASS** |
| **`arm64-v8a`** | **Teto (`libberberis_arm64.so`, Apache-2.0)** — sole active Native Bridge | Unit/E2E + AMD Ryzen 5 5600X chroot (4/4 ARM64 APKs, 0/20 crashes) **PASS**; bare-metal ART `nbpoke` **BLOCKED (WSL2)** |
| **`armeabi-v7a` / `armeabi`** | **Unsupported** — no active ARM32 fallback; rejected pre-install with `UnsupportedArchitecture` | Enforced in `mark-arm-bridge`, `native_bridge.rs`, `waydroid_backend.rs`, verified in unit tests **PASS**; zero proprietary ARM blobs in ISO (`proprietary_arm_translators_absent=true`) |

## 5. Multitasking Behavior

- Strictly separates **Android Display geometry** (`wm size` / `wm density` — single-window full-UI mode only) from **per-Task bounds** (`task_resize` / `am task resize` — `waydroid.<package>` windows in `persist.waydroid.multi_windows=true` mode), **host window geometry**, **rendering surface**, and **input coordinate transformation**.
- Android 13 `task_list` parses multi-line `dumpsys activity activities` blocks (`Task{... #<id> ... A=<uid>:<pkg>}`, indented `mBounds=Rect(...)`, `topActivity=ComponentInfo{...}`).
- Android 13 `task_focus` replaces nonexistent `am task focus` with `dumpsys`-verified `--activity-reorder-to-front` (returning structured `ERR_TASK_NOT_FOUND` on stale/missing tasks without restarting the session).
- Live multi-window GUI & `SurfaceFlinger` verification remains **BLOCKED** in WSL2 (requires bare-metal Mark Linux).

## 6. Installer & First-Boot Integration

- Live ISO suppresses `systemd-firstboot` interactive prompts (`10-marklinux-no-prompt.conf`) while keeping timezone/locale/keyboard/hostname/user setup inside Mark Linux's Qt6 installer (`mark-installer-ui` + `install.py`).
- Dedicated OS Partition installation gate (`INSTALLER_UI_DEDICATED_PARTITION_GATE=PASS`) verified in binary & embedded EROFS.
- Installed-target cleanup removes `10-live`, `49-marklinux-installer.rules`, `autologin.conf`, and `etc/ssh/sshd_config.d/10-archiso.conf`, and restores `/etc/resolv.conf -> /run/systemd/resolve/stub-resolv.conf` when `systemd-resolved.service` is enabled.

## 7. Security Model

- `mark-waydroid-brokerd`: `SO_PEERCRED` UID authorization, `21/21` strict `ALLOWED_OPS` (exact Rust/Python parity), `47/47` `ALLOWED_PROPS` (exact Rust/Python parity), fixed-argv `shell=False`, symlink-safe socket creation, 4096-byte JSON framing.
- `mai-bluetooth-bridge`: Hardened Dec 25 `mai-finalization` binary (`SO_PEERCRED`, `--unix-socket`, `--allow-uid`/`--allow-gid`, connection/request bounds).
- APK verification: Cryptographic v1/v2/v3 verification (`12/12` official `apksigner` test vectors), zero hardware-attestation spoofing or Play Integrity bypass (`AppCompatibilityClass` accurately reports all 6 categories).
- Custom repo & Pacman trust: Ed25519 key `CBEFE99BB25746A8D6B19D7338E5507BA2570E73`, `12/12` SHA256SUMS + `6/6` GPG `VALIDSIG`, zero private keys in repo/ISO, strict `SigLevel` preservation.
- Hardened `/etc/sudoers.d` (`0750`), `/etc/polkit-1/rules.d` (`0750`), 9-field `/etc/shadow`, `O_NOFOLLOW` confirm-token read, `mark-win-launch` injection/traversal elimination.

## 8. Automated Test Results (All Executed, Exit Code 0)

- **Rust (`android/` workspace):**
  - `cargo fmt --all -- --check`: **PASS (exit 0, 0 diffs)**
  - `cargo clippy --offline --no-deps --workspace --all-targets -- -D warnings`: **PASS (exit 0, 0 warnings across all 5 crates)**
  - `cargo test --offline --workspace`: **PASS (exit 0 — 392 passed, 0 failed, 2 ignored helper tests [invoked 3x by parent tests])**
- **Python (`PYTHONDONTWRITEBYTECODE=1 python3 -B`):**
  - `tests/validate_source.py`: **PASS (exit 0)**
  - Full `tests/` (11 `unittest` suites) + `installer/tests/` (3 suites): **339 ran, 337 passed, 0 failed, 2 skipped** (`166.850s`)
  - `tests/test_mai_e2e.py` (against newly rebuilt release `mai-package-service` `c5cbf08c...`): **16 passed, 0 failed**
  - Combined Python total: **355 executed (353 passed, 0 failed, 2 skipped)**
- **Shell & Python AST:** `13/13` critical shell scripts `bash -n` **PASS**, `4/4` critical Python daemons/installers `ast.parse` **PASS**.
- **Handoff, Custom Repo & Deep ISO Static Verification:** `verify-native-arch-handoff.sh` **PASS**, `verify-custom-repo.sh` **PASS**, `verify-desktop-iso-deep.sh --verify-mai-rebuild` **PASS** (`sha256=3b63d1b0...`, `installed_pkgs=696`, `raw_erofs_suid=4755`, `AIROOTFS_PYCACHE=0`).

## 9. Hardware & Live Runtime Results

- **AMD Ryzen 5 5600X OverlayFS Bionic Chroot Harness (prior verified evidence):** `x86_64` native (`VLC`) + `arm64-v8a` Teto (4/4 APKs, 0/20 crashes) **PASS** *(explicitly NOT counted as full Android Framework/GUI proof)*.
- **Live Android 13 Waydroid Framework, Multi-Window GUI, Resize Soak, Real `pm install`/`uninstall`, Teto ART `nbpoke`:** **BLOCKED** in WSL2 (`BINDERFS=NO`, `KVM=NO`, `WAYDROID=NO`, `HYPRCTL=NO`).
- **Bare-Metal Hardware (RTX 2060 SUPER GPU, Audio, Input, Live Network/DNS, BlueZ Bluetooth, 30-Min Soak, Physical Intel `x86_64` Host):** **NOT TESTED** (requires bare-metal Mark Linux boot; full procedure in [MAI_PHYSICAL_HARDWARE_VALIDATION.md](MAI_PHYSICAL_HARDWARE_VALIDATION.md)).

## 10. Known Limitations

1. ARM32 (`armeabi-v7a`) applications are unsupported by design under the Teto-only FOSS policy.
2. Apps requiring Google Play Services, Play Integrity, hardware-backed StrongBox attestation, or certified ChromeOS/Android hardware are not universally supported and are classified transparently by `AppCompatibilityClass`.
3. `SDDM` (`10-marklinux.conf` `Current=maya`) runs on a Qt6-only rootfs (`sddm 0.21.0-7` without `qt5-declarative`), relying on SDDM's built-in Qt6 fallback greeter on installed systems until `dependency-lock.json` and `10-marklinux.conf` are updated together in `0.0.4_dev`.
4. `systemd-networkd` (`20-ethernet.network`) and `NetworkManager` coexistence, plus stale static `mark-power`/`mark-store` ELFs and excluded experimental crates outside `android/Cargo.toml`, remain documented P2 hygiene items.

## 11. Outstanding Issues

- **No unresolved P0 source/build defects remain.**
- **Critical Environment Blocker:** Real Android 13 Waydroid runtime, multi-window GUI, live Teto ART `nbpoke`, and bare-metal RTX 2060 SUPER / Intel hardware validation cannot execute on WSL2 and must be executed on physical hardware using the generated Beta Candidate ISO.

## 12. Release Decision

**Verdict:** **`BETA_CANDIDATE_RUNTIME_VALIDATION_BLOCKED`**

Per Mission Section 11's Runtime Gate, although all source, security, Rust workspace, Python, shell, custom-repo, ISO-build, and deep static EROFS verification gates passed with zero errors, critical bare-metal Android 13 runtime and hardware tests remain **BLOCKED / NOT TESTED** in WSL2. Therefore this release is **not** declared `BETA_STABLE_ACCEPTED`; the newly built, deeply verified ISO is preserved as a clearly identified Beta Candidate (`builds/iso/candidates/0.0.3_dev-beta-rc1/marklinux-0.0.3_dev_021226_11911-x86_64.iso`) ready for bare-metal validation.
