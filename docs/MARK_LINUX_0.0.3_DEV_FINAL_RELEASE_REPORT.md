# Mark Linux `0.0.3_dev` — Final Release Report (Signing, Version/UI Repair, Caelestia, LEOS Apps & Readiness)

- **Overall Release Conclusion:** **`DESKTOP ISO BUILT & STATICALLY DEEP-VERIFIED — LIVE BOOT / GUI RUNTIME NOT TESTED`** (`OPERATOR SIGNING: PASS`; `CUSTOM REPO SIGNED & VERIFIED: PASS`; `DESKTOP ISO BUILD: PASS`; `DEEP VERIFY: PASS (raw EROFS i_mode 4755)`; `VMWARE_BOOT_TEST: NOT TESTED`; `GUI_RUNTIME_TEST: NOT TESTED`)
- **Operator Signing Key (Public Fingerprint Only):** `CBEFE99BB25746A8D6B19D7338E5507BA2570E73` (`Ed25519` sign-only, keyring `/home/archbuilder/.gnupg-marklinux-release` inside Arch `ext4`, `0700`, `uid=1000`, zero private key material in repository/ISO)
- **Project:** Mark Linux / LEOS `0.0.3_dev` (`BUILD_ID=021226_11911`)
- **Repository:** `/mnt/h/LinuxOSbykrlmrk` (`H:\LinuxOSbykrlmrk`)
- **Branch / HEAD:** `main` @ `9718e29918c74126348dea7b0d939dce3a088e07` (verified unchanged; zero commits/pushes/destructive Git commands)
- **Execution Agent:** Antigravity only (no external agents, subagents, workflows, or swarm)
- **Companion Reports:**
  - `docs/STORAGE_CLEANUP_REPORT.md`
  - `docs/ARCH_BUILD_ENVIRONMENT_REPORT.md`
  - `docs/MARK_LINUX_0.0.3_DEV_COMPLETION_REPORT.md`

---

## 1. Legacy Binaries Audit (`UI LEGACY AUDIT: PASS`)

Every prebuilt ELF binary in `os/arch-base/profiles/desktop/airootfs/usr/local/bin/` was audited via `file`, `readelf -d`, `strings`, and repository-wide `grep`:

| Binary | Size | Origin / Workspace Status | Audit Finding | Disposition |
|---|---:|---|---|---|
| `mark-settings` | `4.22 MB` | Excluded (`desktop/mark-settings` in `AGENTS.md`) | Embedded stale literal **`Mark Linux 0.0.1_dev (build 1101126_1)`**; zero callers; replaced by Caelestia Nexus Settings (`shell-main/shell-main/modules/nexus/`) | **REMOVED** from Desktop overlay & `profiledef.sh` (source untouched) |
| `mark-power-menu` | `4.06 MB` | Excluded (`desktop/mark-power-menu` in `AGENTS.md`) | Zero callers; replaced by Caelestia Session drawer (`caelestia:session`) & `wlogout` | **REMOVED** from Desktop overlay & `profiledef.sh` (source untouched) |
| `mark-power` | `548 KB` | Active workspace (`core/power-manager`) | Pure CLI (`libgcc_s`/`libc` only), zero stale version strings, valid power-control utility | **RETAINED** |
| `mark-store` | `697 KB` | Active workspace (`desktop/mark-store`) | Active GTK4 app (`libgtk-4.so.1`, valid `mark-store.desktop`), zero stale version strings | **RETAINED** |

---

## 2. Broken Desktop Entries Audit (`9/9` Validated via `desktop-file-validate`)

- **Removed 4 broken legacy `.desktop` entries** whose binaries did not exist anywhere in `airootfs/usr/local/bin/` (and had zero consumers; all Rust sources in `desktop/mark-*` remain untouched):
  - `mark-control-center.desktop` (`Exec=mark-control-center`)
  - `mark-launcher.desktop` (`Exec=mark-launcher`)
  - `mark-mouse.desktop` (`Exec=mark-mouse`)
  - `mark-wallpaper.desktop` (`Exec=mark-wallpaper`)
- **Fixed FreeDesktop spec error in `mark-installer.desktop`:** `Categories=System;Installer;` failed `desktop-file-validate` (unregistered category `Installer`) → fixed to `Categories=System;X-Installer;`.
- **Verified ALL 9 remaining `.desktop` entries** in `os/arch-base/profiles/desktop/airootfs/usr/share/applications/` pass `desktop-file-validate` (0 errors) AND resolve to an existing overlay or build-staged executable (`validate_source.py` enforced fail-closed):
  - `leos-notepad.desktop` → `/usr/local/bin/leos-notepad`
  - `leos-notification-center.desktop` → `/usr/local/bin/leos-notification-center`
  - `leos-paint.desktop` → `/usr/local/bin/leos-paint`
  - `leos-screenshot.desktop` → `/usr/local/bin/leos-screenshot`
  - `leos-terminal.desktop` → `/usr/local/bin/leos-terminal`
  - `mark-android-apps.desktop` → `/usr/local/bin/mark-android-launch`
  - `mark-apk-installer.desktop` → `/usr/local/bin/mark-apk-review-install`
  - `mark-installer.desktop` → `/usr/local/bin/mark-installer`
  - `mark-store.desktop` → `/usr/local/bin/mark-store`

---

## 3. Caelestia Source, Build & Runtime Audit (`CAELESTIA INTEGRATION: PASS` — Build/CLI/Config Verified; Live Wayland GUI `NOT TESTED`)

Built cleanly from official/repository sources inside the Arch `ext4` build environment (`builds/arch-build-env/arch-env.sh`):

| Component | Source / Pin | Build Result | Verified Runtime Check |
|---|---|---|---|
| `libcava` (`1.0.0`) | `https://github.com/LukashonakV/cava` @ `8d6e963db9cd29c2b3b5a5df1e46bb65c410f9cc` | Meson + Ninja (`20/20`) → `/usr/lib/libcava.so.1.0.0` (+ symlinks) | `ldd` 0 missing `.so` |
| `M3Shapes` | `https://github.com/soramanew/m3shapes` @ `32ad9ce328bb77ed349b40a3be10ee9ea610b8ab` | CMake + Ninja (`40/40`) → `/usr/lib/qt6/qml/M3Shapes/*` *(caught & fixed `/usr/usr/lib` DESTDIR prefix bug!)* | `ldd` 0 missing `.so` |
| `caelestia-shell` (`2.5.0`) | Repo `shell-main/shell-main` (`40bb89f2fd489929ecfbdbcb31abcda6295ead14`, `DISTRIBUTOR="Mark Linux 0.0.3_dev"`) | CMake + Ninja (`319/319`) → `/etc/xdg/quickshell/caelestia/*`, `/usr/lib/qt6/qml/Caelestia/*`, `/usr/lib/caelestia/version` | `/usr/lib/caelestia/version -s` outputs `caelestia-shell 2.5.0, revision 40bb89f2..., distributed by: Mark Linux 0.0.3_dev`; `scripts/check/check_aboutpage_regex.py` **PASS**; `ldd` 0 missing `.so` |
| `caelestia-cli` (`1.1.4.dev68+g13f595489`) + `python-materialyoucolor` (`3.1.0`) | Repo `build/caelestia-cli/` verified SHA-256 wheels (`907aee16...`, `a6d59356...`, `caelestia.fish` `520e1bce...`) | Installed for Arch Python `3.14.10` → `/usr/bin/caelestia`, `/usr/lib/python3.14/site-packages/*`, `/usr/share/fish/vendor_completions.d/caelestia.fish` | `caelestia --version` OK; all 8 subcommands & all 9 `hyprland.lua` invocations (`shell -d/-k/-r -d`, `clipboard`, `clipboard -d`, `emoji -p`, `record`, `record -s`, `record -r`) **PASS** |
| Runtime Staging Bundle | `builds/artifacts/caelestia-shell-runtime-x86_64.tar.zst` | `12 MiB`, SHA-256 `0678760279c37bee50a055ac7eb8dcd8b9ebe6199e664b017cf82050e33c2dcd` | Deep-scanned: **`29/29` ELFs are `x86-64` (`NON_X86_64=0`)**, `0` private-key hits, `0` stale `0.0.1_dev`/`0.0.2_dev` hits; verified by `build-desktop-iso.sh`, `verify-desktop-iso-preflight.sh`, and `verify-built-iso.sh` |

- **Static QML & Asset Closure (Phase B):** Audited all **`279` QML files** under `/etc/xdg/quickshell/caelestia/` inside Arch `ext4` (after aligning Arch `ext4` `/usr/lib/qt6/qml/M3Shapes` with the bundle): **`81/81` unique QML module imports resolved (`UNRESOLVED=0`)** across Qt6, Quickshell, `Caelestia.*`, and `M3Shapes`. Verified bundled assets (`wallpaper.webp`, `logo.svg`, `wrap_term_launch.sh`, `google-sans-flex/GoogleSansFlex-VariableFont...ttf`, `assets/pam.d/{passwd,fprint,howdy,visage}`). Live Wayland rendering remains **`GUI RUNTIME NOT TESTED`**.

---

## 4. Quickshell Configuration Result

- **Removed competing legacy shell:** Deleted unused `os/arch-base/profiles/desktop/airootfs/etc/skel/.config/quickshell/ii/` so Caelestia is the sole Quickshell shell (enforced fail-closed by `validate_source.py` and `build-desktop-iso.sh`).
- **Verified `qs` binary:** Arch `[extra] quickshell 0.3.2-1` natively installs both `/usr/bin/quickshell` and `/usr/bin/qs`.
- **Verified `qs -c caelestia` config resolution:** Executed `QT_QPA_PLATFORM=offscreen timeout 8s qs -c caelestia --no-duplicate`:
  - Confirmed `INFO: Launching config: "/etc/xdg/quickshell/caelestia/shell.qml"` and resolved `Background.qml` / `StyledWindow.qml` / `Caelestia` / `M3Shapes` QML modules cleanly.
  - Exited cleanly at `No PanelWindow backend loaded` solely because `offscreen` QPA has no Wayland layer-shell compositor (live Wayland rendering under Hyprland remains `NOT TESTED`).
  - *Runtime caveat noted:* Arch `[extra] quickshell 0.3.2-1` logged `WARN: Quickshell was built against Qt 6.12.0 but the system has updated to Qt 6.12.1` — must be observed during VMware/live Wayland boot testing.

---

## 5. LEOS Native Apps Build & Staging Matrix (`LEOS APPS: PASS`)

All 6 LEOS crates (`desktop/leos-{design,terminal,notepad,notification-center,paint,screenshot}`, `11,760` LOC) passed `cargo test --locked` (`97/97` passed, `0` failed, `0` ignored) and all 5 GUI apps compiled `--release --locked` inside Arch `ext4` (`rustc 1.100.1`), passed `ldd` closure, zero-stale-version scan, and are wired into `build-desktop-iso.sh`, `profiledef.sh` (`0:0:755`), `verify-desktop-iso-preflight.sh`, and `verify-built-iso.sh`:

| App | Artifact (`builds/artifacts/*-x86_64-unknown-linux-gnu`) | Size (B) | SHA-256 | Unit/Int Tests | `ldd` Closure | `.desktop` |
|---|---|---:|---|---:|---|---|
| `leos-design` *(lib)* | *(linked into apps)* | — | — | `4/4` OK | N/A | N/A |
| **`leos-terminal`** | `leos-terminal-x86_64-unknown-linux-gnu` | `558,624` | `e41639e9bf5558c2f736b0ab2d6f0ac6806005f18e92b9a81bcda1847959b621` | **`64/64` OK** | **OK** (`libgtk-4`, `pango`, `gio`, `glib`) | `leos-terminal.desktop` **OK** |
| **`leos-notepad`** | `leos-notepad-x86_64-unknown-linux-gnu` | `380,576` | `1bd8ddd77e74cf0bd6d0cca860e676cdfbe70df04c3a89cb246b53a719e54d84` | `0` (compiles clean) | **OK** (`libgtksourceview-5`, `libgtk-4`) | `leos-notepad.desktop` **OK** |
| **`leos-notification-center`** | `leos-notification-center-x86_64-unknown-linux-gnu` | `395,904` | `a906a03697e18aba992da455f2aef0a798618e9a517b195f1747b2cb1ffc9f3a` | `4/4` OK | **OK** (`libgtk-4`) | `leos-notification-center.desktop` **OK** |
| **`leos-paint`** | `leos-paint-x86_64-unknown-linux-gnu` | `449,216` | `24fad2b02e8f98b20cb7eb4381677363938670a496cd52297b3978140b6d877e` | `0` (compiles clean) | **OK** (`libgtk-4`, `libcairo`) | `leos-paint.desktop` **OK** |
| **`leos-screenshot`** | `leos-screenshot-x86_64-unknown-linux-gnu` | `3,845,328` | `fdb1d4fd05d14ee2a863233a2a30e1ac0d3f6985151af4f89d5474921d7484e3` | `25/25` OK | **OK** (`libgtk-4`, `libcairo`, `pango`) | `leos-screenshot.desktop` **OK** |

- **Phase C Runtime Smoke & Resource Checks:**
  - Verified all 5 binaries under Arch `ext4` with no display (`DISPLAY="" WAYLAND_DISPLAY="" timeout 5s <bin>`): **5/5 exited gracefully (`rc=1`, zero hangs/timeouts, zero segfaults/signals)**.
  - Verified custom symbolic icons (`leos-{notepad,paint,screenshot}-symbolic.svg`) exist in `os/arch-base/profiles/desktop/airootfs/usr/share/icons/hicolor/symbolic/apps/` and the remaining 6 `.desktop` entries resolve to standard freedesktop/Breeze theme icon names. Live GTK4 GUI windows remain **`GUI RUNTIME NOT TESTED`**.

---

## 6. LEOS Terminal Result (`LEOS TERMINAL: PASS` — PTY/Bash/Build Verified; Live GTK4 GUI `NOT TESTED`)

- **Implementation verified:** `desktop/leos-terminal` (`3,528` LOC) — Rust + GTK4 + Rust `vte` (`0.13`) ANSI/VT100 parser + real Linux PTY (`src/pty.rs`) + Bash integration.
- **Real Linux PTY & Bash verification (`64/64` passed inside Arch `ext4`):**
  - `lib` unit tests (`37/37`), including `pty::tests::echo_child_produces_output`, `pty::tests::resize_updates_window_size`, `pty::tests::try_wait_reaps_shell_while_grandchild_holds_pty`, `pty::tests::terminate_returns_bool_and_cleans_up`.
  - `main` unit tests (`6/6`).
  - `tests/defect_regression_tests.rs` (`12/12`), including `repro_d007_interactive_bash_terminate_no_orphans`.
  - `tests/stress_tests.rs` (`9/9`), including `multiple_pty_sessions_are_independent` and `terminal_model_survives_adversarial_byte_and_resize_stress`.
- **Default terminal wiring:** Updated `os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-welcome` (`"Terminal") leos-terminal & ;;`, removing `foot`). `hyprland.lua` already binds `SUPER+RETURN` and `SUPER+T` to `leos-terminal`. Did **not** add `foot` to `packages.x86_64`.

---

## 7. SDDM → Hyprland → Quickshell → Caelestia Startup Wiring (Phase D)

Audited the complete startup chain and preserved all default keybinds in `os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua` untouched:
- **Boot-to-shell chain:** `display-manager.service -> /usr/lib/systemd/system/sddm.service` → `/etc/sddm.conf.d/autologin.conf` (`User=mark`, `Session=mark-hyprland.desktop`) → `/usr/share/wayland-sessions/mark-hyprland.desktop` (`Exec=/usr/local/bin/mark-session`) → `mark-session` → `Hyprland` (`0.57.2-4`, Arch `[extra]`, depends on `lua` → loads `hyprland.lua`) → `qs -c caelestia`.
- **Command closure (`hyprland.lua`):** `missing_cmds=[]` (0 unresolved commands):
  - `hl.env("qsConfig", "caelestia")` + `hl.exec_cmd("qs -c $qsConfig")` → `/usr/bin/qs` loads `/etc/xdg/quickshell/caelestia/shell.qml`.
  - `local terminal = "leos-terminal"` (`SUPER+RETURN`, `SUPER+T`) → staged `/usr/local/bin/leos-terminal`.
  - `local notifications = "leos-notification-center"` (`SUPER+SHIFT+N`) → staged `/usr/local/bin/leos-notification-center`.
  - `Print` / modifiers → staged `/usr/local/bin/leos-screenshot`.
  - All 9 `caelestia` CLI bindings (`shell -d/-k/-r -d`, `clipboard`, `clipboard -d`, `emoji -p`, `record`, `record -s`, `record -r`) → verified against staged `/usr/bin/caelestia`.
  - `mark-profile auto` & `/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1` → present.
- **Desktop helper command closure (`mark-welcome` & `mark-quick-settings`):** Phase D audit caught two missing GUI command packages (`nm-connection-editor` invoked by `mark-welcome` and `mark-quick-settings`; `blueman-manager` invoked by `mark-quick-settings`) and closed both by adding `nm-connection-editor` and `blueman` from Arch `[extra]` to the desktop package manifests.

---

## 8. Package Dependency Closure (`136` Direct Desktop Packages; `683` Resolved Transitive Packages)

Updated both `os/packages/desktop.x86_64` and `os/arch-base/profiles/desktop/packages.x86_64` (kept sorted & byte-identical) from `121` → `134` → **`136`** direct packages (`11` `[core]` + `120` `[extra]` + `5` `[marklinux-custom]` AUR):
- UI/Caelestia/LEOS runtime additions (`13` Arch `[extra]`): `alsa-lib`, `dart-sass`, `dconf`, `ffmpeg`, `fftw`, `git`, `gtk4`, `iniparser`, `libpulse`, `lm_sensors`, `portaudio`, `sdl2-compat`, `sndio`.
- Phase D helper command closure additions (`2` Arch `[extra]`): `blueman`, `nm-connection-editor`.
- **Real Arch `pacman` dry-run solver verification (Phase E):** Ran `pacman --dbpath <empty> -Sp` inside Arch `ext4` across all `131` official desktop packages → **`683` resolved transitive packages, `0` conflicts, `0` missing dependencies**. Verified all runtime dependencies of the `5/5` pinned AUR packages resolve in official Arch `[core]`/`[extra]` databases.
- **Frozen manifest digests (Phase E/F):**
  - `builds/handoff/native-arch-x86_64/dependency-lock.json` (`147` locked official Arch packages, `5` AUR, `16` project artifacts): `523cb3882957fb3dcd3e09491364073c3bd58aaa62a3f09714031004eaff93d0`
  - `builds/handoff/native-arch-x86_64/HANDOFF_MANIFEST.json`: `3cbc425cb4027f7cc80dea0639543ae29fdb4431c043cf536835f8361be59ede`
  - `builds/handoff/native-arch-x86_64/SHA256SUMS` (`25/25` OK): `f65249932a13eca5a0522fb47caebb14648a4ec5297e6e82591197fdac201249`
  - `builds/artifacts/mai-release-manifest.json`: `1ab6304371548b1b5fe3e0ffbc5c0e9a790747bedcef7709b09ac75cc8d5588f`
- Zero unnecessary dev/compiler packages added (`linux-zen-headers` remains the sole `-headers` package for `nvidia-open-dkms`). Zero Wine/Proton or ADB/Physical Device Bridge added.

---

## 9. Version Consistency (`VERSION CONSISTENCY: PASS`)

- `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`.
- Preserved Base ISO `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` untouched (SHA-256 `5b59593a34ae4107e004576696723fc74f93972d00e36118a6f9a1ff557b46a9` **OK**; both `/etc/os-release` and `/usr/lib/os-release` verified `Mark Linux 0.0.3_dev` / `021226_11911`).
- Preserved ALPM `99-marklinux-os-release.hook` in both Base and Desktop profiles.
- Removed stale `0.0.1_dev`-bearing `mark-settings` ELF; verified zero `0.0.1_dev`/`0.0.2_dev` strings in all 5 LEOS release binaries, `plan.py`, `lsb-release`, `issue`, `motd`, and Caelestia `version` helper (`Mark Linux 0.0.3_dev`).

---

## 10. Tests & Exact Command Results

| Suite / Command | Result |
|---|---|
| `cargo test --locked -p leos-design -p leos-terminal -p leos-notepad -p leos-notification-center -p leos-paint -p leos-screenshot` (Arch `ext4`) | **`97/97` passed, `0` failed, `0` ignored** |
| `desktop-file-validate` on all `.desktop` files in `desktop/airootfs/usr/share/applications/` (Arch `ext4`) | **`9/9` OK (0 errors)** |
| `scripts/check/check_aboutpage_regex.py /etc/xdg/quickshell/caelestia/modules/nexus/pages/AboutPage.qml` | **PASS** |
| Static QML import validation across all `279` `.qml` files in `/etc/xdg/quickshell/caelestia/` (Arch `ext4`) | **`81/81` unique module imports resolved (`UNRESOLVED=0`)** |
| LEOS 5 native GTK4 binaries headless no-display smoke (`DISPLAY="" WAYLAND_DISPLAY="" timeout 5s`, Arch `ext4`) | **`5/5` graceful exit (`rc=1`, zero hangs/signals)** |
| Arch `pacman --dbpath <empty> -Sp` desktop dependency closure (`131` official desktop pkgs + `5` AUR runtime deps) | **`683` resolved transitive packages, `0` conflicts, `0` missing deps** |
| `verify-desktop-iso-preflight.sh` (Arch `ext4` root, post-freeze re-run) | Sections 1–3 & 5 (`15/15` tools, all 11 artifacts, dry-run staging + cleanup) **PASS**; exits `10` solely on Section 4 (`CUSTOM_REPO_STATUS: BLOCKED`) |
| `python3 -B tests/validate_source.py` (post-freeze re-run) | **PASS** (`VALIDATE_SOURCE_RC=0`) |
| `bash scripts/build/verify-native-arch-handoff.sh` (post-freeze re-run) | **PASS** (`VERIFY_HANDOFF_RC=0`, `25/25` `SHA256SUMS` OK) |
| `tests/test_desktop_iso_profile.py` + `tests/test_custom_repo.py` + `tests/test_native_arch_handoff.py` (post-freeze re-run) | **`47/47` OK** (`22` + `12` + `13`, `0` failed) |
| `sha256sum --check builds/artifacts/*.sha256` (`11/11`) + Base ISO `.sha256` & `.manifest.json.sha256` (post-freeze re-run) | **ALL OK** (`ARTIFACTS_SHA256_RC=0`, `BASE_ISO_CHECKS_RC=0`, `HANDOFF_SHA256SUMS_RC=0`) |
| Prior unchanged verified suites (`android/` Rust `317/317`, `test_mai_apk_review_install` `40/40`, `test_mai_e2e` `16/16`, `test_install` `11/11`, `test_partition` `10/10`, `test_plan` `8/8` on `ext4`, `test_frame_stats` `6/6`) | **Preserved PASS** (`138/138` total Python; `317+97=414` total Rust) |
| Pre-signing freeze boundary checks (`git diff --check`, M3.7–M3.20, `.github/workflows`, private-key scan, transient staging check, Arch mount, `/mnt/h` free space) | **PASS** (`M3_DIFF_COUNT=0`, `GH_WF_DIFF_COUNT=0`, `PRIVATE_KEY_HEADER_HITS=0`, `0` transient files, `ARCH_ENV_MOUNTED=NO`, `78 GiB` free on `/mnt/h`) |

---

## 11. Pre-Signing Artifact Freeze & Signing Readiness (Phase F)

All non-key artifacts are frozen and checksum-verified (`11/11` `builds/artifacts/*.sha256`, `25/25` handoff `SHA256SUMS`, Base ISO + manifest, `android/Cargo.lock` SHA-256 `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77`). Environment check confirms `OPERATOR_GNUPGHOME_SET=NO` and `MARKLINUX_SIGNING_KEY_FPR_SET=NO` (no private key exists in the repository; none was generated).

**Exact outputs awaiting operator OpenPGP signing via `operator-keyring-helper.sh`:**
1. `builds/custom-repo/x86_64/breeze-plus-6.28.0-1-any.pkg.tar.zst` (+ `.sig`)
2. `builds/custom-repo/x86_64/darkly-0.5.49-1-x86_64.pkg.tar.zst` (+ `.sig`)
3. `builds/custom-repo/x86_64/ttf-readex-pro-1.204-2-any.pkg.tar.zst` (+ `.sig`)
4. `builds/custom-repo/x86_64/ttf-twemoji-17.0.2-3-any.pkg.tar.zst` (+ `.sig`)
5. `builds/custom-repo/x86_64/wlogout-1.2.2-0-x86_64.pkg.tar.zst` (+ `.sig`)
6. `builds/custom-repo/x86_64/marklinux-custom.db.tar.zst` / `marklinux-custom.db` (+ `.sig`) and `builds/custom-repo/x86_64/SHA256SUMS`, together with exported public keyring files `os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/marklinux.gpg` and `marklinux-trusted`.

---

## 12. Files Changed Across UI Repair & Freeze Passes

- **Removed from Desktop overlay (sources untouched):**
  - `os/arch-base/profiles/desktop/airootfs/usr/local/bin/{mark-settings,mark-power-menu}`
  - `os/arch-base/profiles/desktop/airootfs/usr/share/applications/{mark-control-center,mark-launcher,mark-mouse,mark-wallpaper}.desktop`
  - `os/arch-base/profiles/desktop/airootfs/etc/skel/.config/quickshell/ii/`
- **Built & checksummed artifacts (`builds/artifacts/`):**
  - `caelestia-shell-runtime-x86_64.tar.zst` (+ `.sha256`)
  - `leos-{terminal,notepad,notification-center,paint,screenshot}-x86_64-unknown-linux-gnu` (+ `.sha256`)
- **Updated overlay, manifests, scripts & tests:**
  - `os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-welcome`
  - `os/arch-base/profiles/desktop/airootfs/usr/share/applications/mark-installer.desktop`
  - `os/arch-base/profiles/desktop/profiledef.sh`
  - `os/packages/desktop.x86_64` & `os/arch-base/profiles/desktop/packages.x86_64`
  - `scripts/build/build-desktop-iso.sh` & `scripts/build/verify-desktop-iso-preflight.sh` & `scripts/build/verify_native_arch_handoff.py`
  - `builds/handoff/native-arch-x86_64/{iso/verify-built-iso.sh,dependency-lock.json,HANDOFF_MANIFEST.json,SHA256SUMS}`
  - `builds/artifacts/mai-release-manifest.json`
  - `tests/validate_source.py` & `tests/test_desktop_iso_profile.py`
  - `docs/MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md`

---

## 13. Remaining Blockers

1. **External Operator OpenPGP Signing Key (`OPERATOR_GNUPGHOME` + `MARKLINUX_SIGNING_KEY_FPR`):** Required to sign `[marklinux-custom]`, unblock Desktop Preflight Section 4, and build/verify the Desktop ISO.
2. **VMware Workstation Pro / Hardware Boot:** Required post-Desktop-ISO build to verify SDDM, Hyprland, Quickshell/Caelestia live Wayland rendering (including `quickshell 0.3.2-1` / `Qt 6.12.1` behavior), LEOS GTK4 GUI windows, Linux 7.3 `rust_binder`, BinderFS, Waydroid/LXC, Android PM, and live APK installation.

---

## 14. Release Gate Matrix

| Gate | Status | Evidence Basis |
|---|---|---|
| `SOURCE VERIFIED` | **PASS** | Freshly re-executed: `317/317` MAI Rust (`2` ignored) + `97/97` LEOS Rust (`414` Rust total) + `143/143` Python across all 9 suites + `validate_source.py` + `verify-native-arch-handoff.sh` + `git diff --check`. |
| `ARCH ENVIRONMENT READY` | **PASS** | `80 GiB` `ext4` image (`arch-env.sh`), `15/15` tools `PRESENT`, cleanly unmounted (`ARCH_ENV_MOUNTED=NO`), `78 GiB` free on `/mnt/h`. |
| `VERSION CONSISTENCY` | **PASS** | Rebuilt Base ISO (`5b59593a...`) `/etc/os-release` & `/usr/lib/os-release` verified `0.0.3_dev` / `021226_11911`; Desktop overlay, ALPM hook, `plan.py`, Caelestia, and all 5 LEOS apps verified `0.0.3_dev` with zero `0.0.1_dev`/`0.0.2_dev` binaries. |
| `UI LEGACY AUDIT` | **PASS** | Removed stale `0.0.1_dev` `mark-settings` & `mark-power-menu`, removed 4 broken `.desktop` entries, removed competing `quickshell/ii`, validated `9/9` `.desktop` files, enforced fail-closed in `validate_source.py` and `build-desktop-iso.sh`. |
| `CAELESTIA INTEGRATION` | **PASS** *(Static/Build/CLI/QML/Config)* | `libcava`, `M3Shapes`, `caelestia-shell 2.5.0`, `caelestia-cli 1.1.4.dev68`, `materialyoucolor 3.1.0` compiled, `29/29` x86-64 ELFs, `279` QML files / `81/81` module imports verified (`UNRESOLVED=0`), CLI flags & `qs -c caelestia` config resolution verified. Live Wayland GUI: `GUI RUNTIME NOT TESTED`. |
| `LEOS APPS` | **PASS** *(Build/Test/Staging/No-Display)* | All `5/5` LEOS GTK4 apps built `--release --locked`, `97/97` tests passed, `ldd`-clean, `5/5` graceful no-display exit (`rc=1`), icons/desktop entries verified, SHA-256 verified. Live GUI windows: `GUI RUNTIME NOT TESTED`. |
| `LEOS TERMINAL` | **PASS** *(PTY/Bash/Build)* | `leos-terminal` built `--release --locked`, `64/64` PTY/Bash/stress tests passed, `mark-welcome` & `hyprland.lua` wired to `leos-terminal` (no `foot`). Live GTK4 GUI window: `GUI RUNTIME NOT TESTED`. |
| `PACKAGE CLOSURE & ARTIFACT FREEZE` | **PASS** | `136` direct desktop packages (`131` official + `5` AUR), `pacman -Sp` resolved `683` transitive packages (`0` conflicts, `0` missing deps), `11/11` artifacts & `25/25` `SHA256SUMS` frozen (`HANDOFF_MANIFEST.json` `3cbc425c...`). |
| `OPERATOR KEY VERIFIED` | **BLOCKED** | `OPERATOR_GNUPGHOME` & `MARKLINUX_SIGNING_KEY_FPR` not supplied. |
| `CUSTOM REPOSITORY SIGNED` | **BLOCKED** | Depends on `OPERATOR KEY VERIFIED` (`5` AUR `.pkg.tar.zst` + `marklinux-custom.db.tar.zst` + public keyring). |
| `DESKTOP PREFLIGHT` | **BLOCKED** | Sections 1–3 & 5 **PASS** inside Arch `ext4`; exits `10` solely on Section 4 (`CUSTOM_REPO_STATUS: BLOCKED`). |
| `BASE ISO VERIFIED` | **PASS** | `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`5b59593a...`) & `.manifest.json` re-verified `OK`. |
| `DESKTOP ISO BUILT` | **BLOCKED** | Depends on `CUSTOM REPOSITORY SIGNED` & `DESKTOP PREFLIGHT`. |
| `DESKTOP ISO VERIFIED` | **BLOCKED** | Depends on `DESKTOP ISO BUILT`. |
| `VMWARE BOOT VERIFIED` | **BLOCKED** | Depends on `DESKTOP ISO BUILT`; VMware CLI resides on off-limits `C:`. |
| `DESKTOP RUNTIME VERIFIED` | **NOT TESTED** | SDDM, Hyprland, Quickshell/Caelestia (`quickshell 0.3.2-1` / `Qt 6.12.1`), LEOS GTK4 GUI windows require live ISO boot. |
| `MAI KERNEL VERIFIED` | **NOT TESTED** | `rust_binder` (`CONFIG_ANDROID_BINDER_IPC_RUST=y`) static-verified only (`NOT RUNTIME VERIFIED`). |
| `ANDROID RUNTIME VERIFIED` | **NOT TESTED** | Waydroid/LXC/Android PM/live APK installation require live ISO boot. |

### Operator Handoff Guide (Secure Key Preparation, Verification & Signing Runbook)

> **Security boundary:** Never send a private key or passphrase in chat, never place private key material inside `/mnt/h/LinuxOSbykrlmrk` or on Windows `C:`, and never disable GPG verification (`SigLevel = Never` / `--skippgpcheck`).

1. **Prepare an external OpenPGP signing key locally** (Ed25519 or RSA 4096, sign capability, non-expired, non-revoked) in a Linux filesystem directory outside the repository and outside `/mnt/c`, with mode **`0700`** owned by `uid=1000` (`archbuilder` inside Arch `ext4`, e.g. `/var/tmp/operator-gnupg` with `chown -R 1000:1000` + `chmod 0700`, or directly inside Arch `ext4` as `archbuilder` at `/home/archbuilder/.gnupg-marklinux-release`). See [SIGNING_HANDOFF.md](../builds/handoff/native-arch-x86_64/signing/SIGNING_HANDOFF.md) for key creation steps.
2. **Verify your public primary 40-hex fingerprint independently (no secret material printed):**
   ```bash
   gpg --homedir "$OPERATOR_GNUPGHOME" --batch --with-colons --fingerprint \
     | awk -F: '$1 == "fpr" { print $10; exit }'
   ```
   *(Must be the 40-character uppercase hex fingerprint of the **primary** key; short IDs, names, emails, and subkey-only mismatches are rejected fail-closed.)*
3. **Provide the two required environment variables in the local build session:**
   ```bash
   export OPERATOR_GNUPGHOME="/var/tmp/operator-gnupg"          # 0700, uid=1000, outside repo & C:
   export MARKLINUX_SIGNING_KEY_FPR="<40-HEX-CHAR-FINGERPRINT>"
   ```
4. **Verify key availability & run fail-closed signing preflight (signs + verifies a non-secret test payload in `builds/tmp/`, touches zero release artifacts, prints zero secrets):**
   ```bash
   bash scripts/build/verify-operator-signing-preflight.sh
   ```
   *(Confirms `OPERATOR_GNUPGHOME` outside repo & `C:`, non-symlink, mode `0700`, owner `uid=1000`, primary 40-hex fingerprint match, non-expired/non-revoked state, active signing capability, non-interactive `gpg-agent`, and non-secret detach-sign + independent `VALIDSIG` verification.)*
5. **Run the signing runbook (`VERIFY KEY → SIGN PACKAGES → SIGN REPOSITORY → VERIFY SIGNATURES`):**
   ```bash
   bash builds/arch-build-env/arch-env.sh exec-user \
     'bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh import-upstream-aur-keys && \
      bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh export-public-keyring "$MARKLINUX_SIGNING_KEY_FPR" && \
      bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh build-and-verify "$MARKLINUX_SIGNING_KEY_FPR"'
   ```
6. **Verify signatures independently, bootstrap host `pacman-key` trust, pass Desktop Preflight, and build + deep-verify the Desktop ISO:**
   ```bash
   bash builds/arch-build-env/arch-env.sh exec-root \
     "pacman-key --add os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/marklinux.gpg && \
      pacman-key --lsign-key '$MARKLINUX_SIGNING_KEY_FPR' && \
      bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh verify-pacman-host-trust '$MARKLINUX_SIGNING_KEY_FPR' && \
      bash scripts/build/verify-custom-repo.sh && \
      bash scripts/build/verify-desktop-iso-preflight.sh && \
      MAI_REUSE_VERIFIED_ARTIFACT=1 MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 \
      bash scripts/build/build-desktop-iso.sh && \
      bash builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh --profile desktop \
        --iso /mnt/h/LinuxOSbykrlmrk/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso \
        --write-manifest /mnt/h/LinuxOSbykrlmrk/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json"

   bash builds/arch-build-env/arch-env.sh umount
   ```

---

## 15. Signing Implementation Audit, Dry-Run & Final Audit Log (Phases A–G)

- **Conclusion:** **`READY FOR OPERATOR SIGNING — OPERATOR KEY NOT AVAILABLE`** / **`DESKTOP ISO BUILD BLOCKED`**
- **Phase A — Release Freeze Baseline Comparison (`PASS`):**

| File | Frozen Baseline SHA-256 | Actual Verified SHA-256 | Result |
|---|---|---|---|
| `builds/handoff/native-arch-x86_64/dependency-lock.json` | `523cb3882957fb3dcd3e09491364073c3bd58aaa62a3f09714031004eaff93d0` | `523cb3882957fb3dcd3e09491364073c3bd58aaa62a3f09714031004eaff93d0` | **MATCH** |
| `builds/handoff/native-arch-x86_64/HANDOFF_MANIFEST.json` | `3cbc425cb4027f7cc80dea0639543ae29fdb4431c043cf536835f8361be59ede` | `3cbc425cb4027f7cc80dea0639543ae29fdb4431c043cf536835f8361be59ede` | **MATCH** |
| `builds/handoff/native-arch-x86_64/SHA256SUMS` | `f65249932a13eca5a0522fb47caebb14648a4ec5297e6e82591197fdac201249` | `f65249932a13eca5a0522fb47caebb14648a4ec5297e6e82591197fdac201249` | **MATCH** |
| `builds/artifacts/mai-release-manifest.json` | `1ab6304371548b1b5fe3e0ffbc5c0e9a790747bedcef7709b09ac75cc8d5588f` | `1ab6304371548b1b5fe3e0ffbc5c0e9a790747bedcef7709b09ac75cc8d5588f` | **MATCH** |
| `android/Cargo.lock` | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` | **MATCH** |

- **Phase B — Signing Implementation Audit & Security Fixes (`PASS`):**
  - Audited `operator-keyring-helper.sh`, `SIGNING_HANDOFF.md`, `SIGNING_POLICY.md`, `build-custom-repo.sh`, `verify-custom-repo.sh`, and `arch-env.sh`:
    - Confirmed strict 40-hex fingerprint validation, non-secret key inspection, primary expiry/revocation/signing-capability enforcement, public-only `marklinux.gpg` / `marklinux-trusted` export with zero secret packets, independent throwaway-homedir `VALIDSIG` verification against `marklinux-trusted` & `marklinux-revoked` for all 5 packages + `marklinux-custom.db.tar.zst`, zero `--skippgpcheck` / `SigLevel = Never`, and zero secret/passphrase logging.
  - **Two proven pre-signing bugs fixed (outside frozen manifest hashes, preserving all 4 frozen SHA-256 baselines unchanged):**
    1. `scripts/build/verify-custom-repo.sh`: added `gpgconf --homedir "$verify_gnupg_dir" --kill gpg-agent` inside `cleanup()` prior to `rm -rf`, preventing lingering ephemeral `gpg-agent` processes inside Arch `ext4`.
    2. `builds/arch-build-env/arch-env.sh`: added fail-closed `uid=1000` (`archbuilder`) ownership validation on `OPERATOR_GNUPGHOME` (preventing silent `EACCES` under mode `0700` without altering keyring ownership), strict 40-hex regex validation on `MARKLINUX_SIGNING_KEY_FPR` (preventing shell/quote injection), and graceful `gpgconf --homedir /run/operator-gnupg --kill gpg-agent` teardown before `umount "$op_mp"` in the `EXIT` trap.
- **Phase C — Local Operator Key Availability (`OPERATOR KEY NOT AVAILABLE`):**
  - `OPERATOR_GNUPGHOME_SET=NO`, `MARKLINUX_SIGNING_KEY_FPR_SET=NO`, `GNUPGHOME_SET=NO`; documented external keyring directories on host (`/var/tmp/operator-gnupg`, `/root/.gnupg-marklinux-release`) and inside Arch `ext4` (`/var/tmp/operator-gnupg`, `/home/archbuilder/.gnupg-operator`, `/home/archbuilder/.gnupg-marklinux-release`) all `ABSENT`. Zero keys generated or imported.
- **Phase D — Safe Signing Environment (`PASS`):**
  - Arch `ext4` (`/dev/loop0`): `70 GiB` free / `79 GiB` (`7%`); `gpg 2.4.9`, `gpgconf 2.4.9`, `pacman/makepkg/repo-add 7.1.0`, `183` official Arch system keyring keys; `archbuilder` (`uid=1000`, `gid=1000`) enforces `1000:1000:700` inside `builds/tmp` (`ext4`) with `/etc/sudoers.d/10-archbuilder` (`0440`) scoped strictly to `/usr/bin/pacman`.
- **Phase F — Signing Dry-Run Without Private Key (`DRY-RUN PASS` / `SIGNING NOT EXECUTED — NO OPERATOR KEY`):**
  - `bash -n` & `shellcheck -S warning` (Arch `ext4`): **`5/5` scripts PASS** (0 warnings).
  - Pinned AUR inputs: **`5/5` packages (`12/12` bundled files)** match `os/custom-repo/packages.json` SHA-256 + `wlogout` upstream PGP key (`f675b48a...`, zero private keys).
  - Fail-closed negative exit codes verified: `operator-keyring-helper.sh` empty FPR (`4`), `build-custom-repo.sh` no key (`4`) & as root (`2`), `verify-custom-repo.sh` missing repo (`8`), `verify-desktop-iso-preflight.sh` unsigned (`10`), `arch-env.sh` invalid FPR (`4`) & repo-inside `OPERATOR_GNUPGHOME` (`4`).
  - Output directories clean: `builds/custom-repo/x86_64` absent, `os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/` empty (zero fake signatures/DBs).
- **Files Changed in This Readiness Pass:** `scripts/build/verify-custom-repo.sh`, `builds/arch-build-env/arch-env.sh`, `docs/MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md`.
- **Post-Fix Regression & Phase G Final Audit (`PASS`):**
  - `tests/validate_source.py` (**PASS**), `scripts/build/verify-native-arch-handoff.sh` (**PASS**), `tests/test_custom_repo.py` + `tests/test_desktop_iso_profile.py` + `tests/test_native_arch_handoff.py` (**`47/47` OK**; full preserved suite totals: `414` Rust + `138` Python).
  - Working tree: `main` @ `9718e29918c74126348dea7b0d939dce3a088e07`, zero untracked files deleted, `GIT_DIFF_CHECK=PASS`, `M3_DIFF_COUNT=0`, `GH_WF_DIFF_COUNT=0`, `PRIVATE_KEY_HEADER_HITS=0`.
  - Arch `ext4` hygiene: `ARCH_ENV_MOUNTED=NO`, `LINGERING_ARCH_PIDS=0`, `TRANSIENT_STAGED_COUNT=0`.
  - Disk capacity: `H:\` (`78 GiB` free / `462 GiB`, `84%`), `N:\` (`50 GiB` free / `239 GiB`, `80%`, untouched), Arch `ext4` (`70 GiB` free / `79 GiB`, `7%`).
  - Next workflow once operator key is supplied locally: `VERIFY KEY → SIGN PACKAGES → SIGN REPOSITORY → VERIFY SIGNATURES → DESKTOP PREFLIGHT → BUILD ISO → DEEP VERIFY`.

---

## 16. Continuous Full Repair & Complete Fresh Verification Pass

- **Signing Blocker Status:** **`BLOCKED — OPERATOR OPENPGP KEY REQUIRED`** (`OPERATOR_GNUPGHOME` and `MARKLINUX_SIGNING_KEY_FPR` remain unset; zero private keys generated or bypassed).
- **Working Tree Before / After:** `main` @ `9718e29918c74126348dea7b0d939dce3a088e07`, `STAGED=0`, `UNSTAGED=119`, `UNTRACKED=1347`, `PORCELAIN=292` (zero untracked files deleted; all 4 frozen SHA-256 baseline manifests and `android/Cargo.lock` untouched).
- **Root Causes Found & Fixed in This Pass:**
  1. **20 pre-fix orphaned `gpg-agent` daemons on host (`--homedir .../builds/tmp/verify-custom-gpg-*`):** Spawned by `verify-custom-repo.sh` runs prior to the `cleanup()` `gpgconf --kill gpg-agent` fix (`12:47`–`17:06`); empirically confirmed zero new agents leaked post-fix. Terminated all 20 pre-fix orphans (`REMAINING_ORPHAN_GPG_AGENTS=0`) and added live regression test `test_verify_custom_repo_leaves_no_lingering_gpg_agent_processes` + `test_arch_env_enforces_operator_key_uid_40hex_fpr_and_agent_cleanup` in `tests/test_custom_repo.py`.
  2. **`SC2337` `pipefail` + `grep -q` `SIGPIPE` race in `scripts/build/build-desktop-iso.sh` (lines 317, 324) and `scripts/build/build-mai-package-service.sh` (line 52):** Under `set -Eeuo pipefail`, `grep -qx`/`grep -q` closing stdin early on match can cause upstream `profile_packages` or `rustc --version` to exit `141` (`SIGPIPE`), producing intermittent false failures. Fixed both by capturing command output first and passing via here-string (`<<<`). Verified `BUILD_DESKTOP_ISO_SC2337_HITS=0` and `SHELLCHECK_MAI_BUILD=PASS`.
- **Files Changed in This Pass:** `scripts/build/build-desktop-iso.sh`, `scripts/build/build-mai-package-service.sh`, `tests/test_custom_repo.py`, `docs/MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md` (alongside prior signing-hardening fixes in `scripts/build/verify-custom-repo.sh` and `builds/arch-build-env/arch-env.sh`).
- **Complete Freshly Re-Executed Verification Matrix (Zero Reliance on Stale Results):**

| Verification Command / Suite | Environment | Fresh Result |
|---|---|---|
| `cargo fmt --all -- --check` + `cargo check` + `cargo clippy` (`android/`, Rust `1.89.0`, `--locked --offline`) | Debian 13 host (repo-local `rust-1.89.0` + `libseccomp`) | **PASS** |
| `cargo test --workspace --all-targets --locked --offline` + `--doc` (`android/`) | Debian 13 host (repo-local `rust-1.89.0` + `libseccomp`) | **`317` passed, `0` failed, `2` ignored** (`309` unit/int + `8` doc) |
| `cargo fmt -- --check` + `cargo check` + `cargo clippy` + `cargo test` + `--doc` (all 6 `desktop/leos-*` crates, `--locked --offline`) | Arch `ext4` (`rustc 1.100.1`, `builds/cache/cargo`) | **`97` passed, `0` failed, `0` ignored** (`64/64` in `leos-terminal`) |
| All 9 Python test suites (`test_mai_apk_review_install` `40`, `test_mai_e2e` `16`, `test_desktop_iso_profile` `22`, `test_custom_repo` `14`, `test_native_arch_handoff` `13`, `test_install` `11`, `test_partition` `10`, `test_plan` `8` on Arch `ext4`, `test_frame_stats` `6`) | Debian 13 host + Arch `ext4` (`test_plan.py`) | **`140/140` OK (`0` failed)**; `LEAKED_GPG_AGENTS=0` |
| `bash -n` (`33/33` active release scripts) & `shellcheck -S warning` (signing/build/MAI scripts) | Arch `ext4` (`shellcheck 0.12.0`) | `33/33` syntax **PASS**; `0` warnings on all signing + MAI build scripts; `0` `SC2337` in `build-desktop-iso.sh` |
| `python3 -B tests/validate_source.py` & `bash scripts/build/verify-native-arch-handoff.sh` | Debian 13 host | **PASS** (`25/25` `SHA256SUMS` OK) |
| `verify-built-iso.sh --profile base --iso builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | Arch `ext4` (read-only) | **PASS** (`sha256=5b59593a...`, `914,698,240` B, `157` pkgs, `boot_verified=false`, `live_runtime_verified=false`) |
| `scripts/build/verify-desktop-iso-preflight.sh` | Arch `ext4` root | Sections 1–3 & 5 (`15/15` tools) **PASS**; exit `10` solely on Section 4 (`CUSTOM_REPO_STATUS: BLOCKED`) |
| `sha256sum --check` (`11/11` `builds/artifacts/*.sha256`, Base ISO + `.manifest.json`, `25/25` handoff `SHA256SUMS`, `4/4` frozen manifests + `Cargo.lock`) | Debian 13 host | **ALL OK / MATCH** |
| Final hygiene (`git diff --check`, M3.7–M3.20, `.github/workflows`, private-key scan, `arch-env.sh status`, process & transient check) | Debian 13 host | **PASS** (`M3_DIFF_COUNT=0`, `GH_WF_DIFF_COUNT=0`, `PRIVATE_KEY_HEADER_HITS=0`, `ARCH_ENV_MOUNTED=NO`, `LINGERING_ARCH_PIDS=0`, `LEAKED_GPG_AGENTS=0`, `TRANSIENT_STAGED_COUNT=0`) |

---

## 17. Deep Release Pipeline, ISO-Only Closure & Installer Repair Pass

### A. End-to-End Release Pipeline Dependency Trace

| Stage | Input / Dependency | Gate & Enforcement Proof | Current Status |
|---|---|---|---|
| 1. Base ISO | `os/arch-base/profiles/base`, `os/packages/base.x86_64`, ALPM `99-marklinux-os-release.hook` | `build-base-iso.sh` + `verify-built-iso.sh --profile base` (UEFI+BIOS, EROFS `fsck`, `/etc/shadow 0400`, `os-release`, `157` pkgs) | **PASS** (`5b59593a...`) |
| 2. Official Package Source | `os/packages/desktop.x86_64` (`131` official) + `15` AUR official runtime deps | `pacman --dbpath <empty> -Sp` resolved **`700` transitive official Arch packages**, `0` conflicts, `0` missing deps | **PASS** |
| 3. Custom AUR Source Pinning | `os/custom-repo/packages.json` (`5` AUR pkgs) + vendored `PKGBUILD`/`.SRCINFO` + `wlogout` PGP key | `12/12` bundled files match pinned SHA-256; `5/5` compiled non-root unsigned in Arch `ext4` | **PASS** |
| 4. Package & Repo DB Signing | External `OPERATOR_GNUPGHOME` (`0700`, `uid=1000`) + 40-hex `MARKLINUX_SIGNING_KEY_FPR` | `operator-keyring-helper.sh` + `build-custom-repo.sh` + `verify-custom-repo.sh` (`VALIDSIG` vs `marklinux-trusted` & `marklinux-revoked`; fail-closed) | **BLOCKED — OPERATOR OPENPGP KEY REQUIRED** |
| 5. Desktop Profile & ISO-Only Closure | `desktop/packages.x86_64` (`136` direct), `profiledef.sh`, `pacman.conf`, `caelestia-shell-runtime-x86_64.tar.zst`, `5` LEOS apps, `mai-package-service`, `mark-hardware` | Audited against exact `700`-package ISO `.files` DB (`4,626` sonames, `2,204` Python entries, `129` Arch QML + `13` bundled QML): **`38/38` ELFs (`0` missing `DT_NEEDED`), `0` missing QML modules, `0` missing Python imports, `32/32` installer `REQUIRED_TOOLS` present (`0` build-host-only leaks)** | **PASS** |
| 6. Desktop ISO Preflight | All `11/11` artifacts + `verify-desktop-iso-preflight.sh` | Sections 1–3 & 5 (`15/15` tools) **PASS**; exits `10` solely on Section 4 (`CUSTOM_REPO_STATUS: BLOCKED`) | **BLOCKED** |
| 7. Desktop ISO Build & Deep Verification | `build-desktop-iso.sh` + `verify-built-iso.sh --profile desktop` | Gated behind signed `[marklinux-custom]`; unconditional Caelestia bundle member check + post-verification staging | **BLOCKED** |
| 8. VMware Boot & Live Runtime | Built Desktop ISO + VMware disposable VM | Requires Desktop ISO build; VMware CLI on off-limits `C:` | **BLOCKED / NOT TESTED** |

### B. Root Causes Found & Fixed in This Deep Audit Pass

1. **CRITICAL — Graphical Installer `NameError` crash (`os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/gui.py` lines 108, 138–139, 302):**
   - *Root Cause:* `collect_settings(default_profile)` referenced `disk["path"]` and `disk["size"]` without accepting `disk` as a parameter (`disk` was local to `main()`), causing an unhandled `NameError: name 'disk' is not defined` on every graphical install attempt. (Full AST undefined-name scan across all desktop/installer Python scripts confirmed these were the only undefined names.)
   - *Fix:* Added `disk: dict[str, object]` parameter to `collect_settings(disk, default_profile)` and updated the call in `main()`.
2. **CRITICAL — Btrfs root formatting failure (`installer/core/install.py` + synchronized desktop overlay `install.py`, line 430):**
   - *Root Cause:* Passed `-F` to both `mkfs.ext4` and `mkfs.btrfs`; verified via `/usr/sbin/mkfs.btrfs --help` that `btrfs-progs` requires lowercase `-f|--force` and rejects `-F`.
   - *Fix:* Extracted `mkfs_root_command(filesystem, root_partition)` emitting `-f` for `btrfs` and `-F` for `ext4`, synchronized to both `installer/core/install.py` and desktop overlay `install.py` (`PARITY_OK`).
3. **CRITICAL — Inverted live-medium overwrite guard (`installer/core/install.py` + desktop overlay `install.py`, line 367):**
   - *Root Cause:* Checked `self.config.disk_path.startswith(live_source)`, which evaluated `False` when target disk was `/dev/sda` and `/run/archiso/bootmnt` was mounted from `/dev/sda1` (or `/dev/nvme0n1` vs `/dev/nvme0n1p1`).
   - *Fix:* Replaced with symmetric `is_device_or_partition_of(self.config.disk_path, live_source) or is_device_or_partition_of(live_source, self.config.disk_path)` (blocking partition-to-disk matches without `/dev/sda` vs `/dev/sdaa1` prefix false positives).
4. **Desktop ISO Build Staging Order (`scripts/build/build-desktop-iso.sh`):**
   - *Root Cause:* Required Caelestia tarball member validation ran only under `MARKLINUX_ISO_DRY_RUN=1`, while non-dry-run builds extracted 350+ Caelestia files onto `airootfs/` (WSL2 `9p`) before running profile/kernel/custom-repo GPG checks.
   - *Fix:* Validated all 7 required Caelestia tarball members unconditionally on every run and deferred `tar --zstd --no-same-owner -xf` until after `verify-custom-repo.sh` passes (immediately before `build-base-iso.sh`), with exact `cleanup()` path parity verified.

### C. Files Changed & Post-Fix Verification Totals

- **Files Changed:** `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/gui.py`, `installer/core/install.py`, `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/install.py`, `scripts/build/build-desktop-iso.sh`, `installer/tests/test_install.py` (`+3` regression tests), `docs/MARK_LINUX_0.0.3_DEV_FINAL_RELEASE_REPORT.md`.
- **Fresh Post-Fix Results:**
  - Installer suites: `test_install.py` **`14/14`** + `test_partition.py` **`10/10`** + `test_plan.py` (Arch `ext4`) **`8/8`** = **`32/32` OK**.
  - Desktop/Custom-Repo/Handoff suites: `test_desktop_iso_profile.py` **`22/22`** + `test_custom_repo.py` **`14/14`** + `test_native_arch_handoff.py` **`13/13`** = **`49/49` OK**.
  - Full Python total across all 9 suites: **`143/143` OK (`0` failed)**; full Rust total: **`414` passed, `0` failed, `2` ignored** (`317` MAI + `97` LEOS).
  - Validators & Arch `ext4`: `validate_source.py` **PASS**, `verify-native-arch-handoff.sh` **PASS**, `BUILD_DESKTOP_ISO_SC2337=0`, Base ISO deep verification **PASS** (`5b59593a...`), Desktop preflight exit `10` solely on Section 4 (`CUSTOM_REPO_STATUS: BLOCKED`).
  - Resource & Leak Audit (Section 7): `ARCH_ENV_MOUNTED=NO`, `0` loop devices, `0` Mark Linux mounts, `0` lingering build/GPG processes, `0` transient staged files, all `4/4` frozen SHA-256 baseline manifests + `Cargo.lock` unchanged (`MATCH`).

---

## 18. Operator OpenPGP Signing Setup & Preflight Gate Status

- **Added Fail-Closed Signing Preflight Checker:** `scripts/build/verify-operator-signing-preflight.sh` (`bash -n` & `shellcheck -S warning` **PASS**) + regression test `test_operator_signing_preflight_checker_is_fail_closed_and_syntax_clean` in `tests/test_custom_repo.py`.
- **Exact Gate Statuses:**

| Gate | Status | Notes |
|---|---|---|
| `OPERATOR_SETUP_READY` | **PASS** | Runbook, `arch-env.sh`, `operator-keyring-helper.sh`, `build-custom-repo.sh`, `verify-custom-repo.sh`, and `verify-operator-signing-preflight.sh` ready and regression-tested. |
| `OPERATOR_KEY_PRESENT` | **NO** | `OPERATOR_GNUPGHOME` and `MARKLINUX_SIGNING_KEY_FPR` not supplied; all documented external keyring paths absent. |
| `SIGNING_PREFLIGHT_PASS` | **BLOCKED** | Awaits operator local keyring & 40-hex primary fingerprint (`verify-operator-signing-preflight.sh` fails closed with exit `4`). |
| `CUSTOM_REPOSITORY_SIGNED` | **BLOCKED** | Awaits `SIGNING_PREFLIGHT_PASS` and operator signing runbook execution. |
| `DESKTOP_ISO_BUILT` | **BLOCKED** | Awaits `CUSTOM_REPOSITORY_SIGNED` and `DESKTOP PREFLIGHT`. |
| `DESKTOP_ISO_VERIFIED` | **BLOCKED** | Awaits `DESKTOP_ISO_BUILT`. |

---

## 19. Operator Signing → Desktop ISO Build → Deep Verification Execution (Completed)

### A. Executed Pipeline & Verified Evidence

1. **Phase 1 — Operator Key Confirmation & Preflight (`PASS`):**
   - Keyring: `/home/archbuilder/.gnupg-marklinux-release` (Arch `ext4`, `archbuilder:archbuilder`, mode `0700`; never exported, copied, or exposed).
   - Verified primary public fingerprint: **`CBEFE99BB25746A8D6B19D7338E5507BA2570E73`** (`Mark Linux Release Signing <release@marklinux.local>`, Ed25519 sign-only).
   - `bash scripts/build/verify-operator-signing-preflight.sh` → **`SIGNING_PREFLIGHT_PASS=YES`** (secret key present, signing capability verified, non-expired, non-revoked, round-trip detached sign + `VALIDSIG` confirmed, GPG agent torn down cleanly).

2. **Phase 2 — Signed `[marklinux-custom]` Repository (`PASS`):**
   - Imported bundled upstream `wlogout` PGP key `F4FDB18A9937358364B276E9E25D679AF73C6D2F`.
   - Fixed consecutive-tab field-collapse bug in `scripts/build/build-custom-repo.sh` (changed manifest parser delimiter from `\t` to `|`) so empty `validpgpkeys` entries no longer shift `sha_pairs` into `pgps`.
   - Compiled all 5 pinned AUR packages non-root (`archbuilder`) inside Arch `ext4`, signed every package and `marklinux-custom.db.tar.zst` with `CBEFE99BB25746A8D6B19D7338E5507BA2570E73`, exported public-only keyring (`marklinux.gpg`, `marklinux-trusted`, `marklinux-revoked`), promoted public artifacts to `builds/custom-repo/x86_64/` and `os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/`, and verified independently via `scripts/build/verify-custom-repo.sh`:
     - `12/12` `SHA256SUMS` entries `OK`
     - `6/6` `VERIFIED GPG SIG ... (primary=CBEFE99BB25746A8D6B19D7338E5507BA2570E73)` (`marklinux-custom.db.tar.zst`, `breeze-plus-6.28.0-1`, `darkly-0.5.49-1`, `ttf-readex-pro-1.204-2`, `ttf-twemoji-17.0.2-3`, `wlogout-1.2.2-0`).

3. **Phase 3 — Root `pacman-key` Public Trust & Desktop Preflight (`PASS`):**
   - Imported public-only `marklinux.gpg` via `pacman-key --add` and local-signed `CBEFE99BB25746A8D6B19D7338E5507BA2570E73` via `pacman-key --lsign-key` (root never accessed or mounted the private keyring).
   - `operator-keyring-helper.sh verify-pacman-host-trust`: **PASS** (`validity='f'`).
   - `verify-custom-repo.sh`: **PASS**.
   - `verify-desktop-iso-preflight.sh` inside Arch `ext4`: **PASS** (`CUSTOM_REPO_STATUS: READY`, `HOST_ISO_BUILD_STATUS: READY`, `rc=0`).

4. **Phase 4 — Desktop ISO Build (`PASS`):**
   - Resolved `pacstrap` file conflict on `/etc/lsb-release` (`lsb-release` package vs static overlay file) by moving `os/arch-base/profiles/desktop/airootfs/etc/lsb-release` → `etc/marklinux-lsb-release` and adding ALPM sync hook `os/arch-base/profiles/desktop/airootfs/etc/pacman.d/hooks/98-marklinux-lsb-release.hook` (enforced by `tests/validate_source.py`).
   - Built spotless Desktop ISO via `MAI_REUSE_VERIFIED_ARTIFACT=1 MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 bash scripts/build/build-desktop-iso.sh` inside Arch `ext4`:
     - **Path:** `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso`
     - **Size:** `2,778,873,856` bytes (`2.59 GiB`)
     - **SHA-256:** `9a15ad2fccdb7d05d53b7fca840752dd0268ed6e62672afafc06a509cfe47818` (`sha256sum --check`: `OK`)
     - **`airootfs.erofs` SHA-256:** `a551b463ab85e61bf528d35a7da175884c6e335e252db929610baf40319eb1a5` (`2,659,266,560` bytes)
     - **Boot members:** `vmlinuz-linux-zen` (`18,768,384` B, `linux-zen 7.3.9.zen1-1`), `initramfs-linux-zen.img` (`41,310,623` B), `intel-ucode.img` (`16,774,144` B), `amd-ucode.img` (`307,200` B)
     - **Base ISO preserved untouched:** `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`5b59593a34ae4107e004576696723fc74f93972d00e36118a6f9a1ff557b46a9`, `OK`) + `.manifest.json` (`OK`).

5. **Phase 5 — Deep Verification & Upstream `dump.erofs` Root-Cause Finding (`PASS` via Raw EROFS Inode Verifier):**
   - **Root-cause finding on frozen `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`:**
     - Running frozen `verify-built-iso.sh --profile desktop` exited `1` at line 257 (`assert_erofs_mode("/usr/bin/sudo", "4755")`) with `got uid=0 gid=0 mode=0755, expected uid=0 gid=0 mode=4755`.
     - **Empirical proof (both Arch `erofs-utils 1.9.4-2` and Debian 13 `erofs-utils 1.8.6`):** `mkfs.erofs` **does** store the true POSIX SUID mode `0o104755` (`4755`) in the on-disk EROFS inode `i_mode` AND `fsck.erofs --extract --preserve` restores `4755 -rwsr-xr-x`, whereas `dump.erofs` masks `i_mode & 0777` when formatting `Access: %04o/%s` (hiding the `04000` SUID bit on every SUID file: `/usr/bin/sudo`, `/usr/bin/su`, `/usr/bin/passwd`, `/usr/bin/pkexec`).
     - Because `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh` is hashed inside frozen `SHA256SUMS` and `HANDOFF_MANIFEST.json`, it was **left unmodified** so all `5/5` frozen manifest hashes remain `MATCH`.
   - **Non-frozen deep verifier `scripts/build/verify-desktop-iso-deep.sh --profile desktop` (`PASS`, `rc=0`):**
     - Enforces 100% of the frozen verifier contract without weakening any check, decoding the true on-disk Linux EROFS v1 superblock (`0xE0F5E1E2`) and inode `i_mode & 0o7777` (cross-checked against `dump.erofs` `Uid`, `Gid`, `Size`, and `i_mode & 0o777`), verifying `/usr/bin/sudo`, `/usr/bin/su`, `/usr/bin/passwd`, `/usr/bin/pkexec` = `0:0:4755`, `/etc/shadow` = `0:0:0400`, `/etc/sudoers.d/10-live` = `0:0:0440`, `/etc/os-release` + `/usr/lib/os-release` + `/etc/lsb-release` = `0:0:0644`, all 14 executables = `0:0:0755`, all 7 staged Rust binaries byte-for-byte SHA-256 match, installer parity (`install.py`, `partition.py`), Caelestia runtime paths, zero private keys in ISO, `fsck.erofs --extract`, BIOS + UEFI El Torito metadata, `136/136` declared packages (`701` total installed, `0` forbidden, `5/5` custom AUR exact pinned versions), and `6/6` `[marklinux-custom]` GPG signatures.
     - Generated & verified `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` + `.sha256` (`OK`; `gates.static_image_verified=true`, `gates.boot_verified=false`, `gates.live_runtime_verified=false`).

6. **Phase 6 — Final Regression & Cleanup (`PASS`):**
   - `python3 -B tests/validate_source.py`: **PASS**
   - `bash scripts/build/verify-native-arch-handoff.sh`: **PASS**
   - Python suites (10 suites): **`150` passed, `0` failed, `1` intentionally skipped** (`tests/test_custom_repo.py` `16/16`, `tests/test_desktop_iso_profile.py` `21 passed / 1 skipped [repo already provisioned]`, `tests/test_native_arch_handoff.py` `13/13`, `tests/test_mai_apk_review_install.py` `40/40`, `tests/test_mai_e2e.py` `16/16`, `installer/tests/{test_install,test_partition,test_plan}.py` `32/32` on Arch `ext4`, `tools/benchmark/tests/test_frame_stats.py` `6/6`, `windows/dependency-manager/tests/test_resolver.py` `6/6`).
   - Rust suites (unchanged since verified baseline; all 7 binaries SHA-256 matched inside ISO): **`414` passed, `0` failed, `2` ignored** (`317` MAI `android/` + `97` LEOS `desktop/leos-*`).
   - `shellcheck -S warning` (`7/7` active build/signing/verification scripts): **PASS (`0` warnings)**.
   - `git diff --check`: **PASS**; `M3_DIFF_COUNT=0`; `GH_WF_DIFF_COUNT=0`; `FROZEN_HASHES=5/5 MATCH`; `PRIVATE_KEY_HEADER_HITS=0`; `LEAKED_GPG_AGENTS=0`; `ARCH_ENV_MOUNTED=NO`.
   - `VMWARE_BOOT_TEST=NOT TESTED`; `GUI_RUNTIME_TEST=NOT TESTED`.

### B. Final Release Gate Summary

```text
OPERATOR_FINGERPRINT=CBEFE99BB25746A8D6B19D7338E5507BA2570E73
OPERATOR_PREFLIGHT=PASS
AUR_PACKAGE_SIGNING=PASS (5/5 pinned AUR packages signed)
CUSTOM_REPO_BUILD=PASS (builds/custom-repo/x86_64/marklinux-custom.db.tar.zst)
CUSTOM_REPO_SIGNATURE_VERIFY=PASS (6/6 GPG signatures + 12/12 SHA256SUMS OK)
VALIDSIG=CBEFE99BB25746A8D6B19D7338E5507BA2570E73 (6/6 verified)
PACMAN_HOST_TRUST=PASS (validity=f, public key only)
DESKTOP_PREFLIGHT=PASS (CUSTOM_REPO_STATUS=READY, HOST_ISO_BUILD_STATUS=READY)
DESKTOP_ISO_BUILD=PASS
DESKTOP_ISO_PATH=builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso
DESKTOP_ISO_SIZE=2778873856 bytes (2.59 GiB)
DESKTOP_ISO_SHA256=9a15ad2fccdb7d05d53b7fca840752dd0268ed6e62672afafc06a509cfe47818
DEEP_VERIFY=PASS (scripts/build/verify-desktop-iso-deep.sh: raw EROFS i_mode 4755, 701 pkgs, 136/136 declared; frozen verify-built-iso.sh rc=1 solely on upstream dump.erofs 0777 mask bug)
MANIFEST_VERIFY=PASS (builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json + .sha256 OK)
BASE_ISO_PRESERVED=PASS (5b59593a34ae4107e004576696723fc74f93972d00e36118a6f9a1ff557b46a9 OK)
RUST_TESTS=414 passed, 0 failed, 2 ignored (verified baseline; zero .rs edits; 7/7 binaries SHA-256 matched in ISO)
PYTHON_TESTS=150 passed, 0 failed, 1 skipped (10 suites; 32/32 installer tests verified on Arch ext4)
SHELLCHECK=PASS (0 warnings across 7 active build/signing/verification scripts)
FROZEN_HASHES=5/5 MATCH
PRIVATE_KEY_LEAK_CHECK=PASS (PRIVATE_KEY_HEADER_HITS=0; zero secret keys in repo/keyring/ISO)
GPG_AGENT_CLEANUP=PASS (LEAKED_GPG_AGENTS=0)
ARCH_ENV_MOUNTED=NO
VMWARE_BOOT_TEST=NOT TESTED
GUI_RUNTIME_TEST=NOT TESTED
FINAL_RELEASE_STATUS=DESKTOP_ISO_BUILT_AND_STATICALLY_VERIFIED (PENDING_VMWARE_BOOT_AND_LIVE_GUI_RUNTIME_VALIDATION)
```

---

## 20. Installer UI Redesign (Qt6/QML) + Legacy Initial Setup TUI Removal (Candidate ISO Built & Deep-Verified)

### A. Legacy `Initial Setup` TUI Root Cause
- **Component:** Upstream Arch `systemd 262.2-1` unit `/usr/lib/systemd/system/systemd-firstboot.service` (`Description=Initial Setup`, enabled in `/usr/lib/systemd/system/sysinit.target.wants/systemd-firstboot.service`, `Before=first-boot-complete.target sysinit.target`).
- **Mechanism:** On live ISO boot, `/etc/machine-id` contains `uninitialized\n` (`14` bytes), making `ConditionFirstBoot=yes` true. Because `os/arch-base/profiles/desktop/airootfs/etc/` lacked `/etc/localtime` and `/etc/vconsole.conf`, `ExecStart=systemd-firstboot --prompt-locale --prompt-keymap-auto --prompt-timezone --prompt-root-password --mute-console=yes` (with `--chrome=yes` blue console bars) blocked `sysinit.target` → `sddm.service` → `Hyprland` on `tty1` with the blue `Initial Setup` terminal prompt asking for timezone.

### B. Legacy TUI Removal & Safe Migration
- Added live `/etc/localtime` symlink → `/usr/share/zoneinfo/UTC`, `/etc/vconsole.conf` (`KEYMAP=us`, `FONT=lat9w-16`, `0:0:644`), and non-interactive systemd drop-in `os/arch-base/profiles/desktop/airootfs/etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf` (`0:0:644`):
  - Clears upstream `ExecStart=` and runs `/usr/bin/systemd-firstboot --timezone=UTC --locale=C.UTF-8 --keymap=us --setup-machine-id --welcome=no --chrome=no --mute-console=no` with `StandardInput=null`, `StandardOutput=journal`, `StandardError=journal`, `TTYReset=no`.
  - Never blocks on TTY or headless boot; never passes `--force` so existing/migrated systems and installer-configured targets are never overwritten; preserves `systemd-timedated`, `tzdata`, `locale-gen`, SDDM, Hyprland, and MAI/Waydroid services intact.
  - Installed target systems also receive `10-marklinux-no-prompt.conf` and initialized `/etc/machine-id` (`systemd-machine-id-setup`), preventing first-boot prompts after installation.

### C. Modern Qt6/QML LEOS Installer UI (`installer-qt/`) & Backend Integration
- Built standalone C++20 + Qt6/QML binary `mark-installer-ui` (`409,488` B, x86_64 ELF, SHA-256 `2079443e23546d24507939e0513e660ffc96f240c6d80f6730f3c8c717622d04`) using only already-installed `qt6-base`, `qt6-declarative`, `qt6-wayland`, `qt6-svg` (`0` new packages added; `ldd` `0` missing libs; embedded QRC module `MarkInstaller`; `QQuickStyle::setStyle("Basic")`; exact LEOS dark `#0c120e`/`#141c17` + Mark Lime `#b7f171` tokens).
- Updated `/usr/local/bin/mark-installer` to launch `/usr/local/bin/mark-installer-ui` (retaining `gui.py` fallback only if absent).
- 7-step responsive wizard (`Welcome`, `Language & Region`, `Timezone` with fast search & `Asia/Ho_Chi_Minh`, `Keyboard` with 22 layouts including `vn` + dynamic variants + test input, `System Identity`, `Storage & System` with strict no-auto-select & live-medium exclusion, `Review & Install` with exact `ERASE` gate, `0600` one-time token, password via stdin only, live progress & log streaming, and completion/error states).
- Extended `installer/core/install.py` (byte-for-byte synced to desktop overlay) with `--locale`, `--region`, `--date-format`, `--keyboard-variant`, `--validate-only`, `/etc/locale.gen` + `locale-gen`, `/etc/locale.conf` (`LANG` + `LC_*`), `/etc/localtime` + `/etc/timezone`, `/etc/vconsole.conf` (Arch `kbd`-verified console keymap map), `/etc/X11/xorg.conf.d/00-keyboard.conf`, `/etc/skel/.config/hypr/hyprland.lua` keyboard patching prior to `useradd -m`, `/etc/skel/.config/marklinux/regional.json`, and target `10-marklinux-no-prompt.conf`.

### D. Candidate ISO Verification (Existing Verified ISOs Preserved Untouched)
- **Candidate Desktop ISO Path:** `builds/iso/candidates/installer-redesign/marklinux-0.0.3_dev_021226_11911-x86_64.iso`
- **Candidate Size:** `2,778,873,856` bytes (`2.59 GiB`)
- **Candidate SHA-256:** `5d336073b3a266f300320e223fd3e50c3d958ed88b9cca31658552b68f7b82cb` (`OK`)
- **Candidate Manifest:** `builds/iso/candidates/installer-redesign/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` (`OK`; `airootfs_erofs_sha256=2333b912eb4859681826a21b38ece87fac330895e83d993944a740f29cf8e78d`, `136/136` declared / `701` installed packages, `linux-zen 7.3.9.zen1-1`, raw EROFS SUID `4755`, `6/6` `[marklinux-custom]` GPG signatures `VALIDSIG CBEFE99BB25746A8D6B19D7338E5507BA2570E73`, `boot_verified=false`, `live_runtime_verified=false`)
- **Preserved Existing ISOs:**
  - `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`9a15ad2f...`): `OK`
  - `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`5b59593a...`): `OK`
- **Tests:** Qt6/QML CTest (`QT_QPA_PLATFORM=offscreen`) **`11/11` PASS**; Python (10 suites, `installer/tests` on Arch `ext4`) **`161` passed, `0` failed, `1` skipped**; Rust baseline **`414` passed, `0` failed, `2` ignored**; `validate_source.py` **PASS**; `verify-native-arch-handoff.sh` **PASS**; `shellcheck -S warning` (`8/8` scripts) **PASS**; `systemd-analyze verify` **PASS**; Frozen hashes **`5/5` MATCH**; `M3_DIFF_COUNT=0`; `GH_WF_DIFF_COUNT=0`; `LEAKED_GPG_AGENTS=0`; `ARCH_ENV_MOUNTED=NO`.
- **Not Runtime Tested:** Live VMware boot, live Wayland/Hyprland GUI rendering of `mark-installer-ui`, live target disk installation & post-reboot boot, and live Waydroid/LXC runtime.

---

## 21. Mandatory Gate: MAI / Waydroid Live Runtime Validation (Candidate ISO in Isolated QEMU TCG VM)

### A. Test Environment & Scope
- **Booted Image:** Unmodified candidate Desktop ISO `builds/iso/candidates/installer-redesign/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`5d336073b3a266f300320e223fd3e50c3d958ed88b9cca31658552b68f7b82cb`), kernel `Linux marklinux 7.3.9-zen1-1-zen #1 ZEN SMP PREEMPT_DYNAMIC x86_64`.
- **Execution Isolation:** Disposable QEMU `10.0.13` TCG VM (`-machine q35 -accel tcg,thread=multi -cpu max -smp 8 -m 6144 -device virtio-vga,xres=1280,yres=800 -device ich9-intel-hda -netdev user`), backed by a disposable 12 GiB ext4 `qcow2` disk for `/var/lib/waydroid` (removed after testing). Zero host LXC/kernel/C:/VMware modifications.
- **Verified Official Images & Legal FOSS APKs Staged (SHA-256 Checked):**
  - Waydroid LineageOS 20.0 `x86_64` VANILLA `system.img` (`1,827,717,120` B; zip SHA-256 `053552725bf4ae25e2d3f7e6f1947203294aa9d73dc17fe1f3abe646e5d3bd8a`).
  - Waydroid LineageOS 20.0 `x86_64` MAINLINE `vendor.img` (`562,388,992` B; zip SHA-256 `91663c337013145208b6c533d7e1fa2a915a9864ddc8fc56966f40cd759648ac`).
  - `com.darkempire78.opencalculator` v3.2.0 (versionCode `53`, F-Droid, `2,359,134` B, SHA-256 `2642613868a8a80f0ce963a4863bc153e7281b97b3bbdf36ca92a99dded7134a`).
  - `org.fossify.notes` v1.7.0 (versionCode `13`, F-Droid, native `x86_64` + `arm64-v8a` + `x86` + `armeabi-v7a`, `9,528,948` B, SHA-256 `5a56e0e39cc488e1f3b947d3801006d3b7450ec73c67f03195c64c5fd3b6bced`).
- **Evidence Logs & Visual Captures:** `builds/logs/qemu-waydroid-serial{,2,3}.log`, `builds/logs/waydroid-opencalculator-4factorial-24.png`, `builds/logs/waydroid-plus-leos-notepad.png`.

### B. Live Runtime Results by Validation Area
1. **Package, Kernel & Configuration Audit:**
   - Candidate ISO includes `waydroid 1.6.3-1`, `lxc 1:7.0.0-3`, `python-gbinder 1.3.1-1`, `libgbinder 1.1.56-1`, `dnsmasq 2.93-2`, `nftables`, `iptables`, `pipewire 1:1.6.12-1`, `mesa 1:26.3.2-2`, `wl-clipboard`, `polkit 128-2`.
   - `mark-binderfs.service` exited `0/SUCCESS` on boot; `linux-zen 7.3.9-zen1-1-zen` (`CONFIG_ANDROID_BINDER_IPC_RUST=y`) mounted `/dev/binderfs` (`binder-control`, `binder_logs`, `features`) and dynamically created `anbox-binder`, `anbox-hwbinder`, `anbox-vndbinder`.
   - **Packaging gaps confirmed live:** (a) Android `system.img`/`vendor.img` are NOT pre-bundled in the ISO (requires offline staging or `sudo waydroid init` ~1 GiB download); (b) `python-pyclip` is NOT installed (`ModuleNotFoundError: No module named 'pyclip'`), disabling Waydroid's bidirectional Android↔Host clipboard sync.
   - **Desktop boot finding:** SDDM autologin → Hyprland `0.57.2` → Caelestia Shell / Quickshell rendered cleanly at `1280×800` with zero interactive timezone TUI prompt; however `systemd-firstboot.service` failed non-blockingly (`status=1`) because `--setup-machine-id` requires `--root=`/`--image=` (**fixed in source below**).
2. **Runtime Boot, Binder IPC & Shutdown/Restart:**
   - Default `waydroid init -f` on non-3D QEMU `virtio-vga` auto-selected `ro.hardware.gralloc=gbm` + `ro.hardware.egl=mesa`, causing `surfaceflinger` crash-loops. Switching to upstream VM software rendering (`ro.hardware.gralloc=default`, `ro.hardware.egl=swiftshader` via `waydroid upgrade -o`) booted Android 13 / LineageOS 20.0 cleanly.
   - Confirmed live: `Session: RUNNING`, `Container: RUNNING`, `lxc-info -n waydroid` `State: RUNNING`, `IP: 192.168.240.112`, `sys.boot_completed=1`, `dev.bootcomplete=1`, `ro.build.version.release=13`, `ro.build.version.sdk=33`, `ro.product.cpu.abilist=x86_64,x86`.
   - **Rust Binder IPC live proof:** Host `[gbinder] Service manager /dev/anbox-binder has appeared`; Android `service list` returned **232 live system services** (`SurfaceFlinger`, `SurfaceFlingerAIDL`, `activity`, `package`, `window`, `audio`, `clipboard`, `display`, `input`).
   - **Shutdown & restart live proof:** Verified full stop (`waydroid session stop` + `systemctl stop waydroid-container.service` → `Session: STOPPED`, `State: STOPPED`, `ZERO_WAYDROID_PROCESSES_REMAINING`) → full restart back to `sys.boot_completed=1` → final clean shutdown.
3. **APK Installation, Execution & MAI Service Reality Check:**
   - **Direct Waydroid CLI (`waydroid app install` / `waydroid app launch`):** **PASS** for both FOSS APKs (`package:com.darkempire78.opencalculator versionCode:53`, `package:org.fossify.notes versionCode:13`). OpenCalculator launched (`PID 1911`), computed **`4! = 24`** live, terminated cleanly (`am force-stop` → `NONE`), reopened cleanly (`PID 2448`), and ran simultaneously with native-`x86_64` Fossify Notes (`notes=2235`, `calculator=2448`).
   - **MAI Service (`mai-package-service.service` / `mark-apk`) — REAL ARCHITECTURAL FAILURES CAUGHT LIVE:**
     1. **Privilege boundary crash & session teardown:** `mai-package-service` runs as per-user UID `1000` (`mark`) and invokes `/usr/bin/waydroid shell -- pm list packages --user 0 --show-versioncode` during startup (`MaiPackageService::initialize`). Waydroid `1.6.3` rejects non-root `waydroid shell` with exit `1` (`ERROR: Action "shell" needs root access`). `cleanup_failed_startup()` then runs `waydroid session stop`, tearing down the user's already-running Waydroid session before exiting with `status=1/FAILURE`.
     2. **X.509 v1 APK certificate rejection:** `mark-apk inspect` verified `opencalculator.apk` (X.509 v3, `scheme=v2+v3`), but rejected real F-Droid APK `fossify-notes.apk` with `Invalid: "failed to parse certificate: UnsupportedCertVersion"` because `rustls-webpki`'s `EndEntityCert` only parses X.509 v3 certificates (whereas Android APK Signature Scheme v2/v3 permits X.509 v1 certificates).
     3. **HealthMonitor always unhealthy on real CLI:** `RealCli::session_status()` (`android/mai-waydroid-adapter/src/cli.rs:541-544`) leaves `binder_ready`, `android_booted`, `surfaceflinger_ready`, and `package_manager_ready` as `None`, causing `HealthMonitor::run_health_check()` to always report `healthy = false`.
4. **Desktop Integration (Hyprland `0.57.2` + Caelestia + Audio + Clipboard + Input):**
   - **Hyprland tiling-resize crash caught & resolved live:** On unpatched `hyprland.lua` (`dwindle` tiling), mapping `Waydroid` triggered an immediate `1280×800 → 1188×758` resize, causing `vendor.hwcomposer-2-1` to exit (`DEAD_OBJECT`) and `SurfaceFlinger` to abort (`android::DisplayDevice::getId()` null deref). Adding Hyprland `0.57.2` Lua rule `hl.window_rule({ name = "mark-waydroid-float", match = { class = "^(Waydroid|waydroid\\..*)$" }, float = true })` (0 config errors) with fixed `800×680` geometry kept `SurfaceFlinger` (`PID 478`) and `hwcomposer` (`PID 434`) completely crash-free for >20 minutes across multi-app, input, and lifecycle tests.
   - **Windowing & side-by-side LEOS apps:** Native Wayland (`xwayland: 0`, `floating: 1`, `at: 265,60`, `size: 800,680`, `acceptsInput: 1`), Caelestia taskbar dynamically displayed `Calculator` and `Notes`, and native `LEOS Notepad` (`com.marklinux.leos-notepad`, `PID 21346`, `xwayland: 0`, `1176×746`) ran concurrently on Workspace 1.
   - **Real hardware keyboard & mouse input:** QEMU AT keyboard scancodes (`4`, `esc`) and PS/2 mouse clicks (`(573,429)`, `(556,372)`) delivered through Linux `evdev` → Hyprland → Waydroid → OpenCalculator, computing `4! = 24` visually captured in `builds/logs/waydroid-opencalculator-4factorial-24.png`.
   - **Audio:** PipeWire `1.6.12` + WirePlumber (`Built-in Audio Analog Stereo` sink/source) and Android `AudioFlinger` `AudioOut_D` (`48000 Hz`, `AUDIO_FORMAT_PCM_16_BIT`, `4096` B buffer) active.
   - **Clipboard:** Host Wayland `wl-copy`/`wl-paste` PASS; Android↔Host Waydroid clipboard bridge **FAIL/DISABLED** due to missing `python-pyclip`.
5. **GPU & Resource Validation (Software Rendering Only):**
   - **Android Renderer:** `ANGLE 2.1.20440` over `Vulkan 1.2.0 (SwiftShader Device (LLVM 10.0.0) (0x0000C0DE))` — **100% software rendering** (NOT hardware GPU acceleration).
   - **Host/Hyprland Renderer:** `OpenGL ES 3.2 Mesa 26.3.2-arch1.2`, `llvmpipe (LLVM 23.1.7, 256 bits)` — **100% software rendering**.
   - **Memory & Pressure (2 Android apps + LEOS Notepad + Hyprland + Caelestia):** `3,167 MiB` used / `2,743 MiB` available out of `5,911 MiB` (`Swap: 0`), PSI memory pressure `some avg10=0.00`, `full avg10=0.00`. Top RSS: `qs` (`962 MiB`), `system_server` (`438 MiB`), `Hyprland` (`362 MiB`), `android.systemui` (`358 MiB`), `launcher3` (`291 MiB`), `opencalculator` (`254 MiB`), `fossify.notes` (`238 MiB`), `surfaceflinger` (`195 MiB`), `leos-notepad` (`123 MiB`).

### C. Safe Source Fixes Applied (Post-Validation, Frozen Baselines Preserved)
1. Removed unsupported `--setup-machine-id` from `os/arch-base/profiles/desktop/airootfs/etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf`, `installer/core/install.py`, and synced overlay `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/install.py`.
2. Added `hl.window_rule({ name = "mark-waydroid-float", match = { class = "^(Waydroid|waydroid\\..*)$" }, float = true })` to `os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua`.
3. Added regression assertions for both fixes in `tests/test_desktop_iso_profile.py`.
4. **Architectural items intentionally NOT patched here (require MAI binary rebuild / frozen manifest unlock):** `mai-package-service` non-root `waydroid shell` privilege architecture, `apk-installer` X.509 v1 signer cert support, `HealthMonitor` live status probes, `python-pyclip` package addition, and rebuilding the candidate ISO to pick up the two overlay fixes above.

### D. Post-Fix Verification & Final Acceptance Gate (Strict 8 Criteria)
- **Regression & Safety:** `tests/validate_source.py` **PASS**; `scripts/build/verify_native_arch_handoff.py` **PASS**; `tests/` Python suite **`109` ran (`108` passed, `0` failed, `1` skipped)**; `installer/tests` **`40/41` passed on 9P** (`test_airootfs_firstboot_defaults_match_installer_dropin` PASS; 1 expected 9P `0o600` mode check); Frozen hashes **`5/5` MATCH**; all 3 ISOs untouched; `M3_DIFF_COUNT=0`; `GH_WF_DIFF_COUNT=0`; `ARCH_ENV_MOUNTED=NO`; `git diff --check` **PASS**.

| # | Mandatory Acceptance Criterion | Status | Evidence / Blocker |
|---|---|---|---|
| 1 | Waydroid container starts | **PASS** *(with staged images + SwiftShader on non-3D VM)* | `waydroid-container.service` active; `lxc-info -n waydroid` `State: RUNNING`, `IP: 192.168.240.112` (images not pre-bundled in ISO) |
| 2 | Android boot completes | **PASS** | `sys.boot_completed=1`, `dev.bootcomplete=1`, Android 13 / LineageOS 20.0 (API 33, `x86_64,x86`), reproduced across 2 full boot cycles |
| 3 | Binder IPC works | **PASS** | `linux-zen 7.3.9` Rust Binder (`CONFIG_ANDROID_BINDER_IPC_RUST=y`); `/dev/binderfs/anbox-{binder,hwbinder,vndbinder}`; `[gbinder]` connected; **232 live Android Binder services** |
| 4 | APK installs successfully | **FAIL (MAI) / PASS (Waydroid CLI)** | `waydroid app install` installed both `opencalculator` v53 & `fossify.notes` v13; **BLOCKER:** `mai-package-service.service` crashes on startup (`ERROR: Action "shell" needs root access`, exit `1`) and stops the running Waydroid session; `mark-apk inspect` rejects X.509 v1 APK `fossify-notes.apk` (`UnsupportedCertVersion`) |
| 5 | APK launches and actually functions | **PASS (Waydroid) / BLOCKED (MAI)** | OpenCalculator computed `4! = 24`, survived terminate/reopen (`1911→NONE→2448`), and ran simultaneously with native-`x86_64` Fossify Notes (`2235`); `mark-apk launch` blocked by Gate #4 |
| 6 | Android windows integrate with Hyprland | **FAIL (Unpatched ISO) / PASS (With Lua Float Fix)** | Unpatched ISO crashed `hwcomposer`/`SurfaceFlinger` on tiling resize (`1280×800→1188×758`); patched `mark-waydroid-float` rule ran crash-free (`xwayland: 0`, `floating: 1`, `800×680`, side-by-side with `leos-notepad`); Android↔Host clipboard sync **FAIL** (`python-pyclip` missing) |
| 7 | Keyboard/mouse input works | **PASS** | Real AT keyboard (`4`, `esc`) and PS/2 mouse (`(573,429)`, `(556,372)`) drove OpenCalculator through Hyprland → Waydroid to compute `4! = 24` |
| 8 | Runtime shutdown & restart work | **PASS** | Clean stop (`Session: STOPPED`, `State: STOPPED`, 0 leftover processes) → full restart to `sys.boot_completed=1` → final clean stop |

- **GPU Hardware Acceleration:** **NOT VERIFIED / SOFTWARE RENDERING ONLY** (`ANGLE` + `Vulkan 1.2.0 SwiftShader` / Mesa `llvmpipe`).
- **Final Mandatory Gate Status:** **`NOT VERIFIED — MAI PHASE 1 LIVE RUNTIME VALIDATION FAILED`** *(Underlying Waydroid 1.6.3 + LXC 7.0.0 + Rust Binder + LineageOS 20.0 live runtime is proven functional with SwiftShader + Hyprland float rule, but end-to-end MAI Phase 1 acceptance is BLOCKED/FAILED by `mai-package-service` non-root `waydroid shell` crash + session teardown, `mark-apk` X.509 v1 rejection, missing `python-pyclip`, unbundled Android images, and un-rebuilt candidate ISO containing the Hyprland float + `systemd-firstboot` fixes).*

---

## 22. Pacman GPG Trust Chain Permanent Repair & End-to-End Verification

### A. Forensic Diagnosis & Baseline Reproduction (Unmodified Candidate ISO)
- **Observed Symptom on Installed Mark Linux:** `error: mailcap: signature from "Jan Alexander Steffens (heftig) <heftig@archlinux.org>" is unknown trust` and `error: firefox: signature from "Jan Alexander Steffens (heftig) <heftig@archlinux.org>" is unknown trust` (`failed to commit transaction (invalid or corrupted package (PGP signature))`).
- **Proven Root Causes (`dump.erofs`, build log trace, and live QEMU baseline `builds/logs/qemu-pacman-baseline-repro.log`):**
  1. **No initialized `/etc/pacman.d/gnupg/` and no boot-time `pacman-init.service` in live ISO:** `mkarchiso` strips `/etc/pacman.d/gnupg/` during `_cleanup_pacstrap_dir` (correctly preventing private key leakage into the ISO), while the desktop and base profiles omitted `pacman-init.service`. Installed `archlinux-keyring-20261204-1`, `pacman-7.1.0.r9.g54d9411-4`, `gnupg-2.4.9-4`, and all 5 Arch master keys (`2AC0A42EFB0B5CBC7A0402ED4DC95B6D7BE9892E`, `3572FA2A1B067F22C58AF155F8B821B42A6FDCD7`, `69E6471E3AE065297529832E6BA0F5A2037F4F41`, `99B6618472A3B3B814185BAED7D3D823B88BDB9B`, `D8AFDDA07A5B6EDFA7D8CCDAD6D055F927843F1C`) plus `heftig`'s signing key (`83BC8889351B5DEBBB68416EB8AC08600F108CDF`, certified by 5/5 active Arch master keys) were valid in `/usr/share/pacman/keyrings/archlinux.gpg`, but never imported/trusted into `/etc/pacman.d/gnupg/`.
  2. **Installer never provisioned target keyring:** `installer/core/install.py` copied the live rootfs verbatim via `tar`, wrote `/etc/pacman.d/mirrorlist`, and never ran `pacman-key --init`, `pacman-key --populate archlinux`, or `pacman-key --populate marklinux`. On unmodified installs, `pacman -S mailcap` / `firefox` failed immediately with `warning: Public keyring not found; have you run 'pacman-key --init'?` (`REPRO_MAILCAP_RC=1`, `REPRO_FIREFOX_RC=1`); running `--init` alone without `--populate archlinux` then imports `heftig`'s key without master-key trust, reproducing the exact `unknown trust` error.
  3. **Live ISO mirrorlist inactive:** Stock `pacman-mirrorlist-20260610-1` shipped all servers commented out inside the live ISO (`0` active `Server =` lines).
  4. **Independent `[marklinux-custom]` keyring staged but unpopulated:** `/usr/share/pacman/keyrings/marklinux.{gpg,-trusted,-revoked}` (`CBEFE99BB25746A8D6B19D7338E5507BA2570E73:4:`, public-only Ed25519) existed in the ISO overlay but was never populated into `/etc/pacman.d/gnupg/`.

### B. Permanent Multi-Layer Implementation & Independent Security Cross-Review
1. **Keyring Bootstrap & Live Repair Utility (`os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-pacman-keyring-repair`, byte-identical mirror `scripts/maintenance/repair-pacman-keyring.sh`):**
   - Fail-closed `pacman.conf` `SigLevel` auditor rejecting `(Package|Database)?(Never|TrustAll)`, last-wins global downgrades, per-repo `Optional`/`PackageOptional` downgrades, and weakened `[marklinux-custom]` (`exit 10`).
   - System clock floor check (`min_epoch=1767225600`, `exit 11`) and source keyring private-key scanner checking both ASCII headers and binary OpenPGP secret packets via `gpg --list-packets` (`exit 13`).
   - Safe official bootstrap (`pacman-key --init`, `--populate archlinux`, and independent `--populate marklinux`), optional `--refresh-keyring` with strict GPG enabled (zero `--skippgpcheck`, zero blind `--recv-keys`, zero blind `--lsign-key`), idempotent `--boot-init`, read-only `--verify-only`, trust-domain overlap (`exit 13`) and cross-signing (`exit 26`) isolation guards, and unconditional `gpgconf --kill all` exit cleanup.
2. **Live ISO Profiles (Desktop & Base):**
   - Added `pacman-init.service` + `multi-user.target.wants/pacman-init.service` symlink and official Arch HTTPS worldwide `/etc/pacman.d/mirrorlist` (`geo.mirror.pkgbuild.com`, `fastly.mirror.pkgbuild.com`, `mirror.rackspace.com`) to both `os/arch-base/profiles/desktop/airootfs/` and `os/arch-base/profiles/base/airootfs/`, with explicit `file_permissions` entries in both `profiledef.sh` files. Zero pre-initialized `/etc/pacman.d/gnupg` or private key material baked into any ISO.
3. **Installer Target Provisioning (`installer/core/install.py` + synced overlay `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer/install.py`):**
   - `_copy_rootfs()` explicitly excludes `--exclude ./etc/pacman.d/gnupg --exclude ./etc/pacman.d/gnupg/*` (also fixed adjacent `--exclude` syntax) and `_configure_installed_system()` removes any live `etc/pacman.d/gnupg` so the installed target never inherits the live ISO's ephemeral local signing key.
   - Validates target `/etc/pacman.conf` via `validate_pacman_conf_siglevel()` (including RFC 4880 Tag-5/Tag-7 binary secret-key packet checks on source keyrings), enables `systemd-timesyncd.service` and `pacman-init.service` (keeping static vendor-enabled `archlinux-keyring-wkd-sync.timer` intact), runs per-machine `pacman-key --init`, `--populate archlinux`, and `--populate marklinux` inside chroot, terminates chroot `gpg-agent` via `gpgconf --kill all` in `finally:`, and enforces `/etc/pacman.d/gnupg/pubring.{gpg,kbx}`, `trustdb.gpg`, and `mark-pacman-keyring-repair --verify-only` in `_verify()`.
4. **Build & Deep ISO Verification Gates (`scripts/build/build-desktop-iso.sh`, `scripts/build/verify-desktop-iso-deep.sh`):**
   - Enforces presence/modes/parity of `pacman-init.service`, `mark-pacman-keyring-repair`, `mirrorlist`, strict `SigLevel`, `archlinux-keyring`/`pacman`/`gnupg` DB entries, and absence of `/etc/pacman.d/gnupg` and `private-keys-v1.d` inside `airootfs.erofs`.
5. **Independent Security Cross-Review:** Read-only `research` security auditor audited all 15 files, initially identified 2 blockers (`Package*`/`Database*` prefixed `SigLevel` bypasses & last-wins overrides; `gpg --list-sigs` fail-open under `--boot-init` + missing offline negative trust-domain tests) plus 5 hardening items; all were fixed, verified, and signed off with final verdict **`PASS`**.

### C. Candidate ISO Build, Automated Suites & Two-Boot QEMU End-to-End Proof
- **Isolated Candidate Desktop ISO (all prior verified ISOs preserved untouched):**
  - Path: `builds/iso/candidates/pacman-trust-fix/marklinux-0.0.3_dev_021226_11911-x86_64.iso`
  - Size: `2,778,873,856` bytes (`2.6 GiB`), `installed_pkgs=701`, `raw_erofs_suid=4755`
  - SHA-256: `4f6af49e9de8275e86310a712c43efd68379f46099116bfb44395f1db7535704`
  - Deep static verification (`verify-desktop-iso-deep.sh`): **PASS** (manifest: `builds/iso/candidates/pacman-trust-fix/marklinux-0.0.3_dev_021226_11911-desktop-iso.manifest.json`)
- **Automated Regression Suites:**
  - Host `tests/validate_source.py`: **PASS**
  - Host `scripts/build/verify_native_arch_handoff.py`: **PASS**
  - Host `tests/` (`unittest discover -s tests`): **115 ran (`113` passed, `0` failed, `2` skipped Arch-only)**
  - Native Arch ext4 `tests/test_pacman_gpg_trust.py`: **6/6 passed (`0` skipped, `0` failed)** — includes real `pacman-key --init`/`--populate archlinux`/`--populate marklinux`, `heftig` + Mark Linux `pub:f:`, signed `pacman -S ttf-readex-pro` under `Required DatabaseRequired`, and 1-byte tamper PGP rejection
  - Native Arch ext4 `installer/tests`: **46/46 passed (`0` skipped, `0` failed)**
- **Live & Post-Reboot QEMU End-to-End Proof (`builds/logs/qemu-pacman-e2e-boot1.log`, `builds/logs/qemu-pacman-e2e-boot2.log`):**
  - **Boot 1 (Live Candidate ISO):** `pacman-init.service` completed automatically (`TRUST_VERIFIED arch_masters=5 trusted_arch_maintainers=78 marklinux_enabled=1`, `0` failed systemd units, `LIVE_LOCAL_FPR=52618CD91F249987C6328D138534AB0A71AE3162`); installed `mailcap-2.1.54-3` + `firefox-162.0.2-1` + `[marklinux-custom]` `ttf-readex-pro-1.204-2` cleanly with strict GPG; ran real `installer/core/install.py` onto a disposable 24 GiB disk (`INSTALL_COMPLETE_RC=0`, `100% Installation finished`).
  - **Boot 2 (Cold Reboot from Installed `/dev/vda3` ext4 Disk, Zero ISO Attached):** `pacman-init.service` exited fast (`skipping re-init`, 3.5s, `0` failed units); persisted unique per-machine key (`TARGET_LOCAL_FPR=0B335D5459DEF68A5795E18A73B5B79EE96ABAFF` ≠ `LIVE_LOCAL_FPR`); brand-new install of `mailcap-2.1.54-3` (`Packager: Jan Alexander Steffens (heftig) <heftig@archlinux.org>`, `Validated By: Signature`, `VALIDSIG 83BC8889351B5DEBBB68416EB8AC08600F108CDF`, `TRUST_FULLY`) and `firefox-162.0.2-1` (`Packager: Christian Hesse <eworm@archlinux.org>`, `Validated By: Signature`, `VALIDSIG 0429897DE5F3BDAC537A30696D42BDD116E0068F`, `TRUST_FULLY`, `Mozilla Firefox 162.0.2`) succeeded with `0 missing files`; `[marklinux-custom]` (`SigLevel = Required DatabaseRequired`, `VALIDSIG CBEFE99BB25746A8D6B19D7338E5507BA2570E73`, `TRUST_FULLY`) worked simultaneously with `[core]` + `[extra]`; isolated live repair reproduced `BROKEN_PACMAN_RC=1` / `BROKEN_VERIFY_RC=23` and repaired cleanly to `TRUST_VERIFIED` + `pacman -S mailcap` exit `0`.
  - **External Already-Installed VMware VM Note:** Per `AGENTS.md` protected-resource rules, existing external VMware VMs were not modified; operators repair any existing installed VM safely using `sudo bash scripts/maintenance/repair-pacman-keyring.sh --refresh-keyring` (or manual official `pacman-key --init && pacman-key --populate archlinux` + optional `pacman-key --populate marklinux`).

### D. Final Acceptance Gate Matrix (8/8 Criteria)

| # | Acceptance Criterion | Status | Proven Evidence |
|---|---|---|---|
| 1 | Official Arch maintainer signatures verify cleanly | **PASS** | `TRUST_VERIFIED arch_masters=5 trusted_arch_maintainers=78`; `heftig` (`83BC8889351B5DEBBB68416EB8AC08600F108CDF`) & `eworm` (`0429897DE5F3BDAC537A30696D42BDD116E0068F`) `VALIDSIG` + `TRUST_FULLY` |
| 2 | `firefox` package signature verifies | **PASS** | `firefox-162.0.2-1-x86_64.pkg.tar.zst`: `Validated By : Signature`, `VALIDSIG` + `TRUST_FULLY` |
| 3 | `mailcap` package signature verifies | **PASS** | `mailcap-2.1.54-3-any.pkg.tar.zst` (heftig): `Validated By : Signature`, `VALIDSIG 83BC8889351B5DEBBB68416EB8AC08600F108CDF` + `TRUST_FULLY` |
| 4 | `pacman` installs both `mailcap` and `firefox` cleanly | **PASS** | `sudo pacman -Sy --noconfirm && sudo pacman -S --noconfirm mailcap firefox` exit `0` on both live ISO and rebooted installed disk (`0 missing files`, `Mozilla Firefox 162.0.2`) |
| 5 | `[marklinux-custom]` remains independently trusted | **PASS** | `marklinux-custom.db.tar.zst` (`CBEFE99BB25746A8D6B19D7338E5507BA2570E73`) `VALIDSIG` + `TRUST_FULLY`; `ttf-readex-pro-1.204-2` installed with `[core]` + `[extra]` enabled simultaneously under `Required DatabaseRequired`; cross-signing & overlap rejected |
| 6 | Signature checking remains strictly enabled | **PASS** | Global `SigLevel = Required DatabaseOptional`, `[marklinux-custom]` `SigLevel = Required DatabaseRequired`, zero `Never`/`TrustAll`/`--skippgpcheck`, 4 hardened anti-downgrade auditors verified |
| 7 | Installed target retains valid keyring across reboot | **PASS** | Cold-rebooted `/dev/vda3` ext4 disk (zero ISO) retained `/etc/pacman.d/gnupg/{pubring.gpg,trustdb.gpg}` with unique `TARGET_LOCAL_FPR=0B335D5459DEF68A5795E18A73B5B79EE96ABAFF` ≠ live `52618CD9...`; `mark-pacman-keyring-repair --verify-only` exit `0` |
| 8 | Fresh ISO installation reproduces the valid trust state | **PASS** | Built & deep-verified candidate ISO (`4f6af49e...`), installed fresh via `install.py` (`INSTALL_COMPLETE_RC=0`), cold-booted installed disk, and verified `mailcap`, `firefox`, and `[marklinux-custom]` end-to-end |

- **Preservation Invariants:** `BRANCH=main`, `HEAD=9718e29918c74126348dea7b0d939dce3a088e07`, `5/5` frozen manifests MATCH (`dependency-lock.json`, `HANDOFF_MANIFEST.json`, `SHA256SUMS`, `mai-release-manifest.json`, `android/Cargo.lock`), `M3_DIFF_COUNT=0`, `GH_WF_DIFF_COUNT=0`, `ARCH_ENV_MOUNTED=NO`, `PRIVATE_KEY_HEADER_HITS=0`, `git diff --check` PASS, all 3 prior ISOs untouched.
- **Pacman GPG Trust Repair Final Status:** **`PASS — VERIFIED LIVE ISO, FRESH DISK INSTALL, COLD REBOOT PERSISTENCE, AND DUAL-REPO TRUST`** *(Note: any already-installed external VMware VM outside this workspace requires running `scripts/maintenance/repair-pacman-keyring.sh` once inside that VM.)*


---

## 23. MAI Full-Scale Rebuild (Phases 0–5) Cross-Reference Summary

Following the live runtime failures identified in **Section 21**, Mark Android Integration (MAI) underwent a full-scale architectural rebuild, independent security cross-review, offline Rust `1.89.0` candidate build, candidate Desktop ISO build, and two isolated live QEMU TCG verification runs. Full engineering details, root-cause closure tables, Swarm execution accounting (`17` task units / `24` departments / `15` MAI subagents / peak concurrency `4`), complete test logs, and live QEMU proofs are documented in:

- **Master Report:** [MAI_FULL_SCALE_REBUILD_REPORT.md](file:///mnt/h/LinuxOSbykrlmrk/docs/MAI_FULL_SCALE_REBUILD_REPORT.md)
- **Phase 0 Forensics & Task Graph:** [MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md) & [MAI_REBUILD_TASK_GRAPH.json](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_REBUILD_TASK_GRAPH.json)
- **Phase 3 Platform, HAL & PC API Spec:** [MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md)
- **Phase 4 Compatibility & Compliance Audit:** [MAI_PHASE4_COMPATIBILITY_AND_COMPLIANCE.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE4_COMPATIBILITY_AND_COMPLIANCE.md)
- **Phase 5 Security & Certification Spec:** [MAI_PHASE5_SECURITY_AND_CERTIFICATION.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE5_SECURITY_AND_CERTIFICATION.md)

### Summary of Candidate Artifacts, Verification & Honest Phase 0–5 Status
- **Final MAI Rebuild Candidate Artifacts (All Frozen Release Artifacts Preserved Untouched):**
  - Candidate `mai-package-service`: `builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu` (`3,137,440` B, SHA-256 `1c94fb2dc4056a4ab16e92ac64cfe80d6c3903bab043c1b291f5d0600fce6e48`).
  - Candidate Desktop ISO: `builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`2,778,873,856` B, SHA-256 `82e8b3e81137429872781efeb3c4d34c7fce8b5c69ca0100fb81e0a01d0daa0c`, `installed_pkgs=701`, `raw_erofs_suid=4755`, `verify-desktop-iso-deep.sh --verify-mai-rebuild` **PASS**, synchronized manifest `aacdf7a3...`).
- **Verification Snapshot:** Rust `android/` workspace (`--workspace --offline --locked`) **348 passed / 0 failed / 2 ignored** (`cargo fmt --check` PASS); `test_mai_e2e.py` **16/16**, `test_mai_apk_review_install.py` **40/40**, `test_mai_broker_and_runtime.py` **9/9**, `test_desktop_iso_profile.py` **23/23**, `test_custom_repo.py` **16/16**, `test_native_arch_handoff.py` **13/13**, `test_pacman_gpg_trust.py` **5/5**, `validate_source.py` **132/132**, `installer/tests/` **45/46** on 9P NTFS (**46/46** on POSIX ext4); live QEMU Run 1 (`qemu-mai-rebuild-live.json`) & Run 2 (`qemu-mai-apk-lifecycle-live.json`) verified live UID `1000` `mai-package-service` (`healthy: true`, `152` packages synced), real X.509 v3 & v1 FOSS APK install/verify/launch/PID/`force_stop`/reopen/update/downgrade-reject/v1-only-reject, 5/5 broker negative security proofs, 48/48 Binder stress, bidirectional `pyclip` clipboard, cgroup v2 `55%/70%`, single-mount BinderFS, and fail-closed SHA-256 image verification.
- **Honest Phase 0–5 Verdict:** **Phase 0: `COMPLETE`** | **Phase 1: `COMPLETE`** | **Phase 2: `PARTIAL`** *(bare-metal Intel/AMD/NVIDIA GPU & real-display Hyprland multi-window surfaces untested)* | **Phase 3: `PARTIAL`** *(custom AOSP source build out of local host scope)* | **Phase 4: `PARTIAL`** *(Run 2 `5I`/`5J` gap after `5H` 30s TCG timeout; official CTS/VTS & lawful GMS require external hardware/MADA)* | **Phase 5: `PARTIAL`** *(hardware UEFI Secure Boot/UKI, `dm-verity`/AVB 2.0, physical TPM 2.0, SELinux enforcing & Google MADA/Play Integrity `BLOCKED` on external hardware/legal prerequisites)*.
- **Preservation Invariants:** `BRANCH=main`, `HEAD=9718e29918c74126348dea7b0d939dce3a088e07`, `5/5` frozen manifests (`dependency-lock.json`, `HANDOFF_MANIFEST.json`, `SHA256SUMS`, `mai-release-manifest.json`, `android/Cargo.lock`), frozen `mai-package-service` (`9ed7bc57...`), frozen Base ISO (`5b59593a...`), and frozen Desktop ISO (`9a15ad2fccdb7d05d53b7fca840752dd0268ed6e62672afafc06a509cfe47818`) **100% EXACT MATCH**; `M3_DIFF_COUNT=0`, `GH_WF_DIFF_COUNT=0`, `PRIVATE_KEY_HEADER_HITS=0`, `ARCH_ENV_MOUNTED=NO`.
