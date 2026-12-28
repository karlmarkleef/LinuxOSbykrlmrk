# Mark Linux `0.0.3_dev` — Beta Stable Release Report

**Date:** 2026-12-28  
**Role:** Lead Release Engineer & Chief Integration Coordinator (Antigravity)

---

## A. Release Identity

| Field | Value |
| :--- | :--- |
| **Product / Version** | Mark Linux `0.0.3_dev` |
| **Build ID** | `021226_11911` |
| **Release Designation** | Beta Candidate (`0.0.3_dev-beta-rc1` — Runtime Validation Blocked) |
| **Git Branch** | `main` |
| **Git HEAD (Before & After)** | `9718e29918c74126348dea7b0d939dce3a088e07` (unchanged; no commits/resets executed) |
| **Build Environment** | Arch Linux x86_64 `ext4` loopback image (`builds/arch-build-env/arch-env.sh`) hosted on Debian 13 WSL2 (`6.18.54.1-microsoft-standard-WSL2`, AMD Ryzen 5 5600X) |
| **Candidate ISO Path** | `builds/iso/candidates/0.0.3_dev-beta-rc1/marklinux-0.0.3_dev_021226_11911-x86_64.iso` |
| **ISO Size** | `2,728,787,968` bytes (`2.6 GiB`) |
| **ISO SHA-256** | `3b63d1b01468ab4d52bf9d637689fead5afc9e8910ee1372a4c9211544f51ca3` |
| **`airootfs.erofs` SHA-256** | `3151cd16c3288803cf608f6723ff27a55275ac66faf0811b962cbc9a4719d243` (`2,609,573,888` bytes) |
| **Kernel** | `linux-zen` `7.3.11.zen1-2` (`vmlinuz-linux-zen` + `initramfs-linux-zen.img` + `intel-ucode.img` + `amd-ucode.img`) |
| **Embedded Candidate Binaries** | `mai-package-service` (`c5cbf08cb7945b65ad3c52f5cdf73a8886831f7d7ff4a2ab471cd47a463d98da`), `mai-bluetooth-bridge` (`abd8cdfa...`, hardened `mai-finalization`), `mark-installer-ui` (`d47abbe0c8138a99e47a0f140f496abee20f4bc668a2b4f50079f24cb04b71a8`) |
| **Manifest & Checksum Sidecars** | `.iso.sha256`, `.iso.manifest.json`, `.iso.manifest.json.sha256` |

---

## B. Implementation Summary

- **MAI Core & Package Manager:** Rebuilt fresh release `mai-package-service` (`c5cbf08c...`) with 0 workspace Clippy warnings, full `cargo fmt` compliance, v1/v2/v3 APK signature verification (`12/12` `apksigner` vectors), `arm64-v8a + x86` Native Bridge preflight gating, and graceful `UnsupportedArchitecture` rejection of ARM32-only APKs.
- **Android 13 Runtime & Broker Parity:** Achieved **21/21 ops** and **47/47 props** exact parity between `mark-waydroid-brokerd` and Rust `BrokerClient` (`broker.rs`). Fixed AOSP 13 `task_list` (multi-line `dumpsys activity activities` parser), replaced nonexistent `am task focus` with `dumpsys`-resolved `--activity-reorder-to-front` (`ERR_TASK_NOT_FOUND` on stale tasks), routed `am_start` `monkey` through native `_run_native_container_cmd` auto-unfreeze, and wired production `BrokerDisplayBackend` + `BrokerMultitaskingBackend`.
- **Teto-Only ARM64 Policy:** Enforced `teto` as sole active ARM64 Native Bridge default across `mark-arm-bridge` (`install_from_zip`, `eval_backend`, `teto_only_arm64_policy`) and Rust `native_bridge.rs` (`Teto` `arm64_ready()` requiring `ro.berberis.flags=android-mmap-noreserve` and absence of `armeabi-v7a`). Zero proprietary ARM translators in ISO (`proprietary_arm_translators_absent=true`).
- **ChromeOS-Inspired Android Multitasking & Window Resize Fix:** Strict separation of Android Display geometry (`wm size`/`wm density`) vs per-Task bounds (`task_resize`). Upgraded `mark-waydroid-resize-daemon` with 4-tuple `(left, top, width, height)` coalescing, monitor-relative clamping, Hyprland address keying, `closewindow>>` eviction, commit-after-success retry, and 250ms drag-resize polling; added floating drag/resize mouse binds to `hyprland.lua`; added `mark-waydroid-resize-daemon` to `build-desktop-iso.sh` and `verify-desktop-iso-deep.sh`.
- **Desktop, Installer & Linux Hardening:** Removed live-only `etc/ssh/sshd_config.d/10-archiso.conf` root-password SSH drop-in on installed systems, restored `/etc/resolv.conf -> stub-resolv.conf` on `systemd-resolved` targets, hardened `confirm_file` (`O_NOFOLLOW` + regular-file + 4096-byte bound), fixed 9-field `/etc/shadow`, added `0750` permissions for `/etc/sudoers.d` and `/etc/polkit-1/rules.d`, fixed `mark-profile` user-preference preservation, fixed `mark-benchmark` `MANGOHUD=1`, and fixed `mark-win-launch` Python injection & `--prefix` traversal.

---

## C. Exact Test Summary

| Test Suite / Check | Command / Scope | Passed | Failed | Ignored / Skipped | Blocked / Not Tested | Status |
| :--- | :--- | ---: | ---: | ---: | ---: | :---: |
| **Rust Formatting** | `cargo fmt --all -- --check` (`android/`) | 5/5 crates | 0 | 0 | 0 | **PASS** |
| **Rust Clippy (`-D warnings`)** | `cargo clippy --offline --no-deps --workspace --all-targets -- -D warnings` | 5/5 crates (0 warnings) | 0 | 0 | 0 | **PASS** |
| **Rust Workspace Tests** | `cargo test --offline --workspace` (`mai-core`: 77+1 child, `mai-package-manager`: 85+19+8 doc, `mai-security-manager`: 48+2 child, `mai-waydroid-adapter`: 66, `apk-installer`: 76+1+12 `apksigner`) | **392** *(+3 child runs)* | **0** | **2 ignored** (child helpers) | 0 | **PASS** |
| **Python Source Validator** | `PYTHONDONTWRITEBYTECODE=1 python3 -B tests/validate_source.py` | All checks | 0 | 0 | 0 | **PASS** |
| **Python Unit & Integration Suites** | 11 `tests/test_*.py` suites + 3 `installer/tests/*.py` suites | **337** | **0** | **2 skipped** | 0 | **PASS** |
| **Python Release E2E Suite** | `tests/test_mai_e2e.py` (against freshly built release `mai-package-service` `c5cbf08c...`) | **16** | **0** | **0** | 0 | **PASS** |
| **Shell & Python AST Syntax** | `bash -n` (13 scripts) + `ast.parse` (4 Python daemons/installer) | **17** | **0** | **0** | 0 | **PASS** |
| **Handoff & Custom Repo Crypto** | `verify-native-arch-handoff.sh` + `verify-custom-repo.sh` | 12/12 SHA256 + 6/6 GPG `VALIDSIG` | 0 | 0 | 0 | **PASS** |
| **Deep Static ISO / EROFS Verify** | `verify-desktop-iso-deep.sh --profile desktop --verify-mai-rebuild` | `136` declared / `696` total pkgs, SUID `4755`, 0 proprietary ARM blobs | 0 | 0 | 0 | **PASS** |
| **Live Android 13 Runtime (Waydroid/ART/GUI)** | `dumpsys`, live multi-window/resize, real `pm install`, Teto ART `nbpoke`, 30-min soak | 0 | 0 | 0 | **All live runtime gates** | **BLOCKED (WSL2)** |
| **Bare-Metal Hardware Validation** | UEFI boot, RTX 2060 SUPER GPU, audio, input, live network, BlueZ Bluetooth, Intel CPU | 0 | 0 | 0 | **All hardware gates** | **NOT TESTED** |

---

## D. Preservation Verification

- **Protected paths (`docs/M3.7`–`docs/M3.20`, `.github/workflows/`):** Untouched (`git status` clean on protected paths).
- **`android/Cargo.lock`:** Unchanged (`338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77`).
- **Frozen handoff manifests (`dependency-lock.json`, `HANDOFF_MANIFEST.json`, `SHA256SUMS`, `mai-release-manifest.json`):** All 4 SHA-256 hashes match baseline verbatim (`verify-native-arch-handoff.sh` PASS).
- **Dirty working tree & user files:** Preserved (zero `git reset`, `git clean`, `stash`, `rebase`, or `commit`).
- **Retired obsolete `0.0.3_dev` ISOs:** 5 explicit obsolete files recorded with exact SHA-256 hashes in [MAI_OLD_ISO_RETIREMENT_REPORT.md](MAI_OLD_ISO_RETIREMENT_REPORT.md).
- **Preserved ISOs:** `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`5b59593a...`) and `builds/iso/candidates/mai-full-arm-translation-partition-fix/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`f182a84b...`) both verified `OK`.
- **ISO Python cache hygiene:** `AIROOTFS_PYCACHE=0`.
- **Arch ext4 build environment:** Unmounted cleanly (`ARCH_ENV_MOUNTED=NO`).

---

## E. Defect Summary

- **Fixed P0:** `xapk.rs` formatting blocker, workspace Clippy `-D warnings` cleanliness (13+ warnings cleared across `mai-package-manager`/`mai-core`), rebuilt current `mai-package-service` release binary, upgraded ISO staging to hardened `mai-bluetooth-bridge` (`mai-finalization`), implemented 21/21 `BrokerClient` ops + production `BrokerDisplayBackend`/`BrokerMultitaskingBackend`, fixed AOSP 13 `task_focus` (replaced nonexistent `am task focus`), fixed multi-line Android 13 `dumpsys` task parsing, closed active `libndk`/`libhoudini` defaults in `mark-arm-bridge`, removed installed-system root-password SSH `10-archiso.conf`.
- **Fixed P1:** Upgraded `mark-waydroid-resize-daemon` (4-tuple snap/move tracking, monitor-relative coords, Hyprland address keying, `closewindow` eviction, commit-after-success retry, 250ms drag-resize poll), added `mark-waydroid-resize-daemon` to ISO build & deep-verify gates, normalized relative paths in `build-desktop-iso.sh`, hardened `confirm_file` (`O_NOFOLLOW` + bounded read) & `/etc/resolv.conf` restore in `install.py`, fixed 9-field `/etc/shadow` & `0750` `/etc/sudoers.d` + `/etc/polkit-1/rules.d`, strengthened `Teto` `arm64_ready()` & `arm64-v8a + x86` preflight, fixed `mark-profile` preference clobbering, `mark-win-launch` injection/traversal, `mark-benchmark` `MANGOHUD=1`, and resolved all intra-doc Teto-only policy contradictions.
- **Remaining P2 (documented for `0.0.4_dev`):** SDDM `Current=maya` Qt6 theme migration (requires coordinated `dependency-lock.json` + `packages.x86_64` update), `systemd-networkd` vs `NetworkManager` cleanup, static `mark-power`/`mark-store` ELF rebuild pipeline, excluded experimental crates outside `android/Cargo.toml`, legacy `tests/` VMware files.
- **Blocked Validation:** Live Android 13 Waydroid container, multi-window GUI, Teto ART `nbpoke`, RTX 2060 SUPER GPU, audio/input/Bluetooth/network, UEFI bare-metal boot, and 30-minute soak (`BINDERFS=NO`, `KVM=NO`, `WAYDROID=NO`, `HYPRCTL=NO` in WSL2).

---

## F. Final Verdict

**`BETA_CANDIDATE_RUNTIME_VALIDATION_BLOCKED`**

**Evidence Basis:** Every source audit, security fix, Rust workspace check (`cargo fmt`, `cargo clippy -D warnings`, `392` tests), Python test suite (`353 passed, 0 failed, 2 skipped`), shell syntax check, cryptographic custom-repo verification, safe retirement of obsolete `0.0.3_dev` ISOs, and full Arch `ext4` build + deep static EROFS verification of the new candidate ISO (`3b63d1b01468ab4d52bf9d637689fead5afc9e8910ee1372a4c9211544f51ca3`) **PASSED** with exit code `0`. However, because this WSL2 host lacks `/dev/binderfs`, `/dev/kvm`, Waydroid, Hyprland, and bare-metal GPU/Bluetooth hardware, live Android 13 runtime and bare-metal hardware acceptance gates remain **BLOCKED / NOT TESTED** (`boot_verified=false`, `live_runtime_verified=false`). In strict compliance with Section 11's Runtime Gate, the release is classified as **`BETA_CANDIDATE_RUNTIME_VALIDATION_BLOCKED`** rather than `BETA_STABLE_ACCEPTED`, and the verified ISO is preserved at `builds/iso/candidates/0.0.3_dev-beta-rc1/marklinux-0.0.3_dev_021226_11911-x86_64.iso` for bare-metal validation before transitioning to `0.0.4_dev`.
