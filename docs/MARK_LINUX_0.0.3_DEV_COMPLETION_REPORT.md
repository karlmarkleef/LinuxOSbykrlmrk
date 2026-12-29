# Mark Linux `0.0.3_dev` — Completion Report (Storage Cleanup → Arch Build Environment → Full Repair)

- **Project:** Mark Linux / LEOS
- **Version:** `0.0.3_dev`
- **BUILD_ID:** `021226_11911`
- **Repository:** `/mnt/h/LinuxOSbykrlmrk` (`H:\LinuxOSbykrlmrk`)
- **Branch:** `main`
- **HEAD:** `9718e29918c74126348dea7b0d939dce3a088e07`
- **Execution Agent:** Antigravity only (no external agents, subagents, workflows, or swarm)
- **Companion Reports:**
  - Phase 1: `docs/STORAGE_CLEANUP_REPORT.md`
  - Phase 2: `docs/ARCH_BUILD_ENVIRONMENT_REPORT.md`
  - External Handoff Bundle: `builds/handoff/native-arch-x86_64/README.md`

---

## 1. Executive Summary

All three sequential phases of the Mark Linux `0.0.3_dev` recovery and repair plan have been executed strictly within `/mnt/h/LinuxOSbykrlmrk` while honoring every safety boundary (zero Windows `C:` access, zero `N:` modifications, zero Debian host package installation, zero modification to existing VHDX images, zero destructive Git commands, zero edits to `docs/M3.7`–`docs/M3.20` or `.github/workflows/`, and zero private GPG keys generated or stored in the repository):

1. **Phase 1 — Deep Storage Cleanup (`PASS`):** Audited `727,091` files (`388.63 GiB`) and safely reclaimed **`123.22 GiB`** (`272,321` files, `45,195` directories) of strictly untracked, reference-verified regeneratable caches and obsolete recovery dumps. Free space on `H:` increased from `39 GiB` to `159 GiB` before Phase 2.
2. **Phase 2 — Dedicated Arch Linux `x86_64` Build Environment (`PASS`):** Provisioned a self-contained, PGP-verified **`80 GiB` loopback `ext4` Arch Linux `x86_64` environment** at `builds/arch-build-env/archlinux-x86_64.ext4.img` managed by `builds/arch-build-env/arch-env.sh`, with all `25/25` official Arch build tools installed (`archiso 92-1`, `pacman 7.1.0`, `pacstrap`, `mkinitcpio 42.2-1`, `erofs-utils 1.9.4-2`, `xorriso`, `syslinux`, `grub`, `base-devel`, `shellcheck`, `desktop-file-utils`, etc.). Verified real `ext4` POSIX modes (`0700`/`0600`/`0400`/`4755`, FIFOs, case sensitivity, `AF_UNIX`), compiled all **5 pinned AUR packages** non-root (`archbuilder`), compiled and verified **`nvidia-open-dkms 620.85.02-1`** against **`linux-zen-headers 7.3.8.zen1-1`** (`5/5` `.ko.zst` modules + `mkinitcpio` exit `0`), built and deeply verified a real **Base ISO** (`873 MiB`, SHA-256 + EROFS `fsck` + `/etc/shadow 0:0:0400`), and verified real `ext4` `AF_UNIX` `0700`/`0600` + `SO_PEERCRED` IPC on the production `mai-package-service` binary.
3. **Phase 3 — Full Repair, Regression Coverage & Verification (`PASS` on all closable blockers):** Fixed **5 real bugs** surfaced during real Arch execution (off-by-one `$project` path in two handoff scripts, Git `safe.directory` under non-root `archbuilder`, `erofs-utils 1.9.4` `dump.erofs` exit-0 false positive on missing paths, relative-path `.manifest.json.sha256` format, and clean chroot daemon teardown in `arch-env.sh umount`), added targeted regression tests, updated `kernel-policy.json`, `mai-release-manifest.json`, and the handoff bundle digests, and verified **317/317 Rust tests + 138/138 Python tests (across all 9 discovered suites) + `validate_source.py` + `verify-native-arch-handoff.sh`**.

The **sole remaining blocker** to building the final **Desktop ISO** is an external operator OpenPGP signing key (`MARKLINUX_SIGNING_KEY_FPR`) to sign `[marklinux-custom]`. `ISO BOOT VERIFIED` and `LIVE RUNTIME VERIFIED` remain `NOT TESTED` because VM/hardware boot is outside the authorized host environment.

---

## 2. Explicit Acceptance Gate Matrix

| Gate | Status | Evidence Basis |
|---|---|---|
| `STORAGE CLEANUP` | **PASS** | `123.22 GiB` reclaimed strictly inside `H:\LinuxOSbykrlmrk`; `GIT_STATUS_DELTA=ZERO`; `N:` untouched (`docs/STORAGE_CLEANUP_REPORT.md`). |
| `ARCH BUILD ENVIRONMENT` (`BUILD ENVIRONMENT READY`) | **PASS** | `80 GiB` `ext4` Arch `x86_64` image (`71 GiB` internal free), `15/15` preflight tools `PRESENT`, real POSIX `0700`/`0600`/`0400`/`4755` + `AF_UNIX` verified (`docs/ARCH_BUILD_ENVIRONMENT_REPORT.md`). |
| `SOURCE VERIFIED` | **PASS** | Rust `fmt`/`check`/`test` (`317` passed, `0` failed, `2` ignored child helpers)/`clippy` (`0` actionable); `138/138` Python tests across all `9` suites; `validate_source.py` `PASS`; `verify-native-arch-handoff.sh` `PASS`; `git diff --check` `PASS`. |
| `EXT4 AF_UNIX & POSIX 0700/0600 VERIFIED` | **PASS** | Production `mai-package-service` ran inside Arch `ext4` (`1000:1000:700` dir, `1000:1000:600` socket & lock, `status` JSON `"ok": true`); `installer/tests/test_plan.py` passed `8/8` (`0o600` enforced) on Arch `ext4`. |
| `AUR BUILD (UNSIGNED COMPILATION)` | **PASS** | All `5/5` pinned AUR packages (`breeze-plus`, `darkly`, `ttf-readex-pro`, `ttf-twemoji`, `wlogout`) compiled non-root by `archbuilder` with `.PKGINFO` + SHA-256 + `wlogout` PGP `VALIDSIG` verified (zero private keys created). |
| `NVIDIA DKMS BUILD` | **PASS** | `nvidia-open-dkms 620.85.02-1` compiled against `linux-zen-headers 7.3.8.zen1-1` (`nvidia/620.85.02, 7.3.8-zen1-1-zen, x86_64: installed`, `5/5` `.ko.zst` modules + `mkinitcpio` exit `0`). Runtime GPU execution remains `NOT RUNTIME VERIFIED`. |
| `BASE ISO BUILT & VERIFIED` | **PASS** | Built `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`914,698,240` B), verified via `verify-built-iso.sh --profile base` (UEFI+BIOS, EROFS `fsck`, `/etc/shadow 0:0:0400`, `157` pkgs, `.sha256` + `.manifest.json.sha256`). |
| `CUSTOM REPOSITORY SIGNED` | **BLOCKED** | Awaiting external operator OpenPGP signing key (`MARKLINUX_SIGNING_KEY_FPR`). No private key generated or stored in repo. |
| `BUILD READY` (Desktop ISO) | **BLOCKED** | Blocked solely by `CUSTOM REPOSITORY SIGNED` (`verify-desktop-iso-preflight.sh` inside Arch exits `10` with Sections 1–3 & 5 `PASS`, Section 4 `BLOCKED`). |
| `DESKTOP ISO BUILT` (`ISO BUILT`) | **BLOCKED** | Not built until `[marklinux-custom]` is signed by external operator key. |
| `ISO VERIFIED` (Desktop ISO) | **BLOCKED** | Depends on `DESKTOP ISO BUILT`. |
| `ISO BOOT VERIFIED` | **NOT TESTED** | No VMware/QEMU/hardware boot permitted in this environment. |
| `LIVE RUNTIME VERIFIED` | **NOT TESTED** | SDDM, Hyprland, Quickshell, Linux 7.3 `rust_binder`, BinderFS, Waydroid/LXC, Android PM, and NVIDIA GPU runtime require live boot verification. |

---

## 3. Repository Baseline & Safety Boundary Verification

| Check | Verified Value |
|---|---|
| Repository path | `/mnt/h/LinuxOSbykrlmrk` |
| Git branch | `main` |
| Git HEAD | `9718e29918c74126348dea7b0d939dce3a088e07` |
| `VERSION` / `BUILD_ID` | `0.0.3_dev` / `021226_11911` |
| `android/Cargo.lock` SHA-256 | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` (unchanged) |
| `docs/M3.7`–`docs/M3.20` & `android/docs/M3.*` diff count | `0` |
| `.github/workflows/` diff count | `0` |
| `git diff --check` | `PASS` (0 whitespace/conflict issues) |
| Windows `C:` accessed | None |
| `N:` modified | None (`50 GiB` free / `80%` unchanged) |
| Existing VHDXs / Debian WSL modified | None (`tools/wsl-build/ext4.vhdx` `204.98 GiB` intact) |
| Arch `ext4` mount status at exit | Cleanly unmounted (`ARCH_ENV_MOUNTED=NO`, `0` active mounts, `0` lingering chroot daemons) |

---

## 4. Storage Cleanup Summary (Phase 1)

Full inventory and per-item justification are recorded in `docs/STORAGE_CLEANUP_REPORT.md`.

| Metric | Before Cleanup | After Cleanup (Pre-Phase 2) | Final (Post-Phase 2 `80 GiB` Arch Image) |
|---|---:|---:|---:|
| `H:` Free Space | `39 GiB` (`92%` used) | `159 GiB` (`66%` used) | **`78 GiB`** (`84%` used) |
| `N:` Free Space | `50 GiB` (`80%` used) | `50 GiB` (`80%` used) | `50 GiB` (`80%` used, untouched) |
| Reclaimed Inside Repo | — | **`123.22 GiB`** (`272,321` files, `45,195` dirs) | Preserved |
| Arch `ext4` Internal Free | — | — | `71 GiB` free of `80 GiB` (`6%` used) |

- **Deleted only:** Untracked Group C regeneratable non-active Cargo `target/` directories and `__pycache__`, plus untracked Group D obsolete/duplicate recovery `.img`/`.iso`/`.sfs` dumps and temp extractions.
- **Preserved 100%:** All tracked/dirty source files (`GIT_STATUS_DELTA=ZERO`), `builds/artifacts/mai-package-service-target/`, `builds/toolchains/rust-1.89.0/`, `builds/mai-cargo-home/`, all 5 `builds/artifacts/*.sha256`, `builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso`, `tools/wsl-build/ext4.vhdx`, `aosp-minimal/`, `kernel/`, `.git/`.

---

## 5. Dedicated Arch Linux `x86_64` Build Environment (Phase 2)

Full provisioning details and verification logs are recorded in `docs/ARCH_BUILD_ENVIRONMENT_REPORT.md`.

- **Location:** `builds/arch-build-env/archlinux-x86_64.ext4.img` (`80 GiB` `ext4`, label `MARKARCHBLD`) on `H:` (selected over `N:` due to `159 GiB` vs `50 GiB` free space).
- **Lifecycle Wrapper:** `builds/arch-build-env/arch-env.sh` (`mount`, `umount`, `status`, `exec-root`, `exec-user`). Automatically overlays native `ext4` onto `builds/tmp` inside Arch so `makepkg`, GPG sockets, and POSIX `0700`/`0600` tests work natively without touching `/tmp` or altering `/mnt/h`.
- **Bootstrap Provenance:** `builds/cache/archlinux-bootstrap-2026.11.01-x86_64.tar.zst` verified via official SHA-256 (`655bc998...`) and official PGP `VALIDSIG 3E80CA1A8B89F69CBA57D98A76A5EF9054449A5C` (`Pierre Schmitz`).
- **Installed Official Tooling (`25/25`):** `archiso 92-1`, `pacman 7.1.0`, `arch-install-scripts 32-1` (`pacstrap`/`arch-chroot`), `mkinitcpio 42.2-1`, `mkinitcpio-archiso 73-1`, `erofs-utils 1.9.4-2`, `squashfs-tools`, `dosfstools`, `mtools`, `libisoburn` (`xorriso`), `syslinux`, `libarchive` (`bsdtar`), `grub`, `base-devel`, `git`, `gnupg`, `python`, `desktop-file-utils 0.29-1`, `shared-mime-info`, `shellcheck 0.12.0-3`, `cmake`, `extra-cmake-modules`, `meson`, `ninja`, `scdoc`.
- **Non-Root Builder:** `archbuilder` (`uid=1000`, scoped `/etc/sudoers.d/10-archbuilder` `0440` limited to `/usr/bin/pacman`).
- **Preflight Inside Arch (`verify-desktop-iso-preflight.sh`):** Sections 1–3 `PASS`; Section 5 **`15/15 PRESENT`** (zero `HOST_ISO_BUILD_STATUS: BLOCKED`); exits `10` solely on Section 4 (`CUSTOM_REPO_STATUS: BLOCKED`).

---

## 6. Real Bugs Found & Fixed (Phase 2–3)

Every fix below addressed a genuine defect exposed during live Arch `ext4` execution, fixed at its root source rather than bypassed:

1. **Off-by-one `$project` path depth in two handoff scripts:**
   - *Files:* `builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh`, `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`
   - *Root Cause:* Both scripts live 4 levels deep (`builds/handoff/native-arch-x86_64/<subdir>/<script>`), so `$handoff_dir` is 3 levels below repo root, not 2 (`$handoff_dir/../..` resolved to `builds/`, creating stray `builds/builds/tmp`).
   - *Fix:* Changed both to `cd -- "$handoff_dir/../../.."`, removed the empty `builds/builds/` directory, refreshed handoff digests, and added regression coverage in `tests/test_native_arch_handoff.py`.
2. **Git dubious ownership error under non-root `archbuilder`:**
   - *File:* `scripts/build/build-custom-repo.sh`
   - *Root Cause:* `git -C "$project" log -1 --format=%ct` failed when `archbuilder` (`uid=1000`) read the `uid=0`-owned bind-mounted repo.
   - *Fix:* Changed to `git -c safe.directory="$project" -C "$project" log -1 --format=%ct` and added regression assertion in `tests/test_custom_repo.py`.
3. **`erofs-utils 1.9.4` `dump.erofs --path=/missing` returns exit code `0`:**
   - *File:* `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`
   - *Root Cause:* On `erofs-utils 1.9.4-2`, `dump.erofs --path=/root/.gnupg/private-keys-v1.d` prints `read inode failed` to stderr but exits `0`, triggering a false-positive private-key alarm.
   - *Fix:* Required `"Path :" in probe.stdout and "read inode failed" not in probe.stderr` and added regression assertion in `tests/test_native_arch_handoff.py`.
4. **Basename-only path in generated `.manifest.json.sha256`:**
   - *File:* `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`
   - *Root Cause:* Writing `out_p.name` caused `sha256sum --check builds/iso/...manifest.json.sha256` to fail from repository root.
   - *Fix:* Changed to `out_p.relative_to(project).as_posix()`, re-verified `OK`, and added regression assertion in `tests/test_native_arch_handoff.py`.
5. **Lingering chroot `gpg-agent`/`scdaemon` processes blocking `umount .../root/dev`:**
   - *File:* `builds/arch-build-env/arch-env.sh`
   - *Root Cause:* Background `gpg-agent`/`scdaemon` daemons spawned inside `$root` held `$root/dev` open during `arch-env.sh umount`.
   - *Fix:* Updated `do_umount()` to inspect `/proc/[0-9]*/root`, send `SIGTERM` only to daemons rooted in `$root`, wait briefly for exit, then cleanly unmount all mountpoints. Verified `ARCH_ENV_MOUNTED=NO` and `0` active mounts.

---

## 7. Non-Root AUR Compilation Verification (5/5 Packages)

Compiled inside Arch `ext4` as non-root `archbuilder` (`uid=1000`) directly from the vendored, pinned `PKGBUILD`s in `builds/handoff/native-arch-x86_64/aur/pkgbuilds/` (unsigned verification build; zero private keys generated; `wlogout` verified against vendored upstream public key `F4FDB18A9937358364B276E9E25D679AF73C6D2F`):

| Package | Version | Archive | Size (B) | Payload Files | SHA-256 |
|---|---|---|---:|---:|---|
| `breeze-plus` | `6.28.0-1` | `breeze-plus-6.28.0-1-any.pkg.tar.zst` | `583,362` | `904` | `b5aa2c1b340ca09efa0ee458d94a05582f36d6035f73857cbfc9aaa294b1a876` |
| `darkly` | `0.5.49-1` | `darkly-0.5.49-1-x86_64.pkg.tar.zst` | `486,844` | `80` | `9d89415a15517786b78193e51c12d030ae50ed518b4966cb27c7bf7e2b134a46` |
| `ttf-readex-pro` | `1.204-2` | `ttf-readex-pro-1.204-2-any.pkg.tar.zst` | `260,482` | `18` | `664b38ad065349c53382a92286bd381e97b3cec2d0e4e29f1a9f2ffb906de16b` |
| `ttf-twemoji` | `17.0.2-3` | `ttf-twemoji-17.0.2-3-any.pkg.tar.zst` | `3,379,239` | `12` | `a8dc418ba35bcffcfbbaee3d339fd6e561ffa384b58c772924fab6733feac6a4` |
| `wlogout` | `1.2.2-0` | `wlogout-1.2.2-0-x86_64.pkg.tar.zst` | `104,489` | `41` | `9196cd3ce7f13269040a179b44996eeb77ed29b48cc2a7f390c4429433cd3fa2` |

---

## 8. Kernel, Rust Binder & NVIDIA Open DKMS Verification

- **Selected Kernel (`os/arch-base/profiles/desktop/kernel-policy.json`):** Arch Linux `linux-zen 7.3.8.zen1-1` (`linux-zen-headers 7.3.8.zen1-1`), binary `.pkg.tar.zst` PGP-verified against `archlinux-keyring`, extracted `IKCONFIG` matches upstream GitLab `58b26855` byte-for-byte (`95d261b341ada8413c66df92325949e5f694966f0faa707e7f78427bf712cc9c`), `CONFIG_ANDROID_BINDER_IPC_RUST=y`, `CONFIG_USER_NS=y`, `CONFIG_PSI=y`, `CONFIG_EROFS_FS_ZIP_LZMA=y`, `CONFIG_DRM_SIMPLEDRM=y`.
- **NVIDIA Open DKMS (`BUILD VERIFIED`):** Compiled inside a disposable `ext4` `pacstrap` root (removed after test) with `linux-zen 7.3.8.zen1-1`, `linux-zen-headers 7.3.8.zen1-1`, `nvidia-open-dkms 620.85.02-1`, `dkms 3.5.1-1`, `gcc 16.2.1`:
  - `dkms status`: `nvidia/620.85.02, 7.3.8-zen1-1-zen, x86_64: installed`
  - Compiled modules (`5/5`): `nvidia.ko.zst`, `nvidia-drm.ko.zst`, `nvidia-modeset.ko.zst`, `nvidia-uvm.ko.zst`, `nvidia-peermem.ko.zst`
  - `mkinitcpio`: exit `0`
- **Honest Runtime Limits:** Both `rust_binder_runtime_status` (`NOT RUNTIME VERIFIED`) and `runtime_gpu_verified` (`false`) remain unverified until real hardware/VM boot.

---

## 9. Base ISO Build & Static Verification

- **Artifact:** `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`914,698,240` bytes / `873 MiB`)
- **ISO SHA-256:** `ff437364656e182156b19cb39e201be84d482f760cd2cb4cc990eb3cc35b97f0` (`sha256sum --check` `OK`)
- **`airootfs.erofs` SHA-256:** `6675cbb9682dd1053e459f9a2be0048e73be8230d0e68beb8638cbc5151d3d5d`
- **Verifier:** `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh --profile base` → `PASS`:
  - UEFI GRUB + BIOS Syslinux + volume ID `MARKLINUX_003` verified.
  - `fsck.erofs --extract` `PASS`.
  - `/etc/shadow` permissions verified `0:0:0400` inside `airootfs.erofs`.
  - `157` installed packages (`6/6` base manifest packages present).
  - Zero private keys detected.
  - Manifest + sidecar written and verified: `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` (`boot_verified=false`, `live_runtime_verified=false`).

---

## 10. MAI Real `ext4` Socket & POSIX `0700`/`0600` Verification

- Executed the production `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` binary inside Arch `ext4` as non-root `archbuilder` (`uid=1000`):
  - State/socket directory mode: `1000:1000:700`
  - `AF_UNIX` socket mode: `1000:1000:600`
  - Instance lock file mode: `1000:1000:600`
  - IPC `status` JSON roundtrip over `AF_UNIX` (`SO_PEERCRED` same-UID validated): `"ok": true, "protocol": 1` (`EXT4_MAI_AF_UNIX_0700_0600=PASS`).
- Executed `installer/tests/test_plan.py` on Arch `ext4`: `8/8 OK` (verifying `0o600` private install-plan file creation on native `ext4`, which 9P/NTFS degrades to `0o777`).

---

## 11. Complete Phase 3.6 Regression Test Results

### Rust Offline Locked Workspace (`android/`, Rust `1.89.0`, `builds/mai-cargo-home`)

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | **PASS** |
| `cargo check --workspace --all-targets --locked --offline` | **PASS** |
| `cargo test --workspace --all-targets --locked --offline` | **PASS** (`309` passed, `0` failed, `2` intentionally ignored child-process helpers; includes `10/10` Google `apksigner` v2/v3 vectors) |
| `cargo test --workspace --doc --locked --offline` | **PASS** (`8` passed, `0` failed) |
| `cargo clippy --workspace --all-targets --locked --offline` | **PASS** (`0` actionable warnings; `16` pre-existing non-actionable dead-code/variant-size warnings) |
| **Rust Total** | **`317` passed, `0` failed, `2` ignored** |

### All 9 Discovered Python Test Suites

| Suite | Environment | Result |
|---|---|---|
| `tests/test_mai_apk_review_install.py` | Debian 13 host | **`40/40` OK** |
| `tests/test_mai_e2e.py` | Debian 13 host | **`16/16` OK** |
| `tests/test_desktop_iso_profile.py` | Debian 13 host | **`22/22` OK** |
| `tests/test_custom_repo.py` | Debian 13 host | **`12/12` OK** |
| `tests/test_native_arch_handoff.py` | Debian 13 host | **`13/13` OK** (+1 new Phase 2 bug regression test) |
| `installer/tests/test_install.py` | Debian 13 host | **`11/11` OK** |
| `installer/tests/test_partition.py` | Debian 13 host | **`10/10` OK** |
| `installer/tests/test_plan.py` | Arch `ext4` (`0o600` enforced) | **`8/8` OK** |
| `tools/benchmark/tests/test_frame_stats.py` | Debian 13 host | **`6/6` OK** |
| **Python Total** | **All 9 suites** | **`138/138` OK (`0` failed)** |

### Static Validators & Integrity Checks

| Check | Result |
|---|---|
| `python3 -B tests/validate_source.py` | **PASS** (all base/desktop/installer/JSON/TOML/shell checks) |
| `bash scripts/build/verify-native-arch-handoff.sh` | **PASS** |
| `desktop-file-validate` (`mark-apk-installer.desktop`, `mark-android-apps.desktop`) | **PASS** (`0` errors) |
| `verify-desktop-iso-preflight.sh` (Arch `ext4` root) | Exits `10`: Sections 1–3 & 5 (`15/15` tools) `PASS`; Section 4 `CUSTOM_REPO_STATUS: BLOCKED` |
| `sha256sum --check builds/artifacts/*.sha256` | **5/5 OK** |
| `sha256sum --check builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso.sha256` | **OK** |
| `sha256sum --check builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json.sha256` | **OK** |
| `(cd builds/handoff/native-arch-x86_64 && sha256sum --check SHA256SUMS)` | **25/25 OK** |
| `git diff --check` | **PASS** |

---

## 12. Key Verified Artifact SHA-256 Checksums

| Artifact | SHA-256 |
|---|---|
| `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` | `9ed7bc57ce7d822aa60e87cac535fe930ce3a582037d784bcd5328b15b39a1bd` |
| `android/Cargo.lock` | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` |
| `os/arch-base/profiles/desktop/kernel-policy.json` | `26f2158f5a397c90fc7930a11ef476165ac03ac0b54a7a33924662256706c941` |
| `builds/handoff/native-arch-x86_64/HANDOFF_MANIFEST.json` | `27e0ef7c6724d4e98358e58fcf83de66293d730c74fa0c4aced49e6c71c115f3` |
| `builds/handoff/native-arch-x86_64/dependency-lock.json` | `6a77bee96c55ab0e3e1cded9cb8c4d21850dcd0e6188a416558f4a8940384bec` |
| `builds/handoff/native-arch-x86_64/SHA256SUMS` | `92129672d8bac70ebc5f238fbf4e350867e44cbeafee66dc2ea15000802a3222` |
| `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | `ff437364656e182156b19cb39e201be84d482f760cd2cb4cc990eb3cc35b97f0` |

---

## 13. Files Added or Updated Across Phases 1–3

- **New Reports:**
  - `docs/STORAGE_CLEANUP_REPORT.md`
  - `docs/ARCH_BUILD_ENVIRONMENT_REPORT.md`
  - `docs/MARK_LINUX_0.0.3_DEV_COMPLETION_REPORT.md`
- **Dedicated Arch Build Environment (untracked in `builds/`):**
  - `builds/arch-build-env/archlinux-x86_64.ext4.img` (`80 GiB` `ext4`)
  - `builds/arch-build-env/arch-env.sh`
- **Built & Verified Base ISO (untracked in `builds/iso/base/`):**
  - `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (+ `.sha256`, `.manifest.json`, `.manifest.json.sha256`)
- **Bug Fixes & Regression Tests:**
  - `builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh`
  - `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`
  - `scripts/build/build-custom-repo.sh`
  - `tests/test_native_arch_handoff.py`
  - `tests/test_custom_repo.py`
  - `tests/test_desktop_iso_profile.py`
- **Metadata & Manifests Updated:**
  - `os/arch-base/profiles/desktop/kernel-policy.json`
  - `builds/handoff/native-arch-x86_64/dependency-lock.json`
  - `builds/handoff/native-arch-x86_64/DEPENDENCY_LOCK.md`
  - `builds/handoff/native-arch-x86_64/HANDOFF_MANIFEST.json`
  - `builds/handoff/native-arch-x86_64/SHA256SUMS`
  - `builds/artifacts/mai-release-manifest.json`

---

## 14. Remaining Blockers (Ordered by Dependency)

1. **`CUSTOM REPOSITORY SIGNED` (Operator Prerequisite):** Requires an external release operator OpenPGP signing key (`MARKLINUX_SIGNING_KEY_FPR` in an external `GNUPGHOME` outside the repo) to sign the 5 compiled AUR packages and `marklinux-custom.db.tar.zst`, export the public-only `marklinux.gpg` + `marklinux-trusted` keyring, and `pacman-key --lsign-key` inside the Arch build environment.
2. **`DESKTOP ISO BUILT` & `ISO VERIFIED` (Depends on #1):** Once `[marklinux-custom]` is signed, `verify-desktop-iso-preflight.sh` inside `arch-env.sh` will exit `0` (`BUILD READY`) and `build-desktop-iso.sh` + `verify-built-iso.sh --profile desktop` can immediately run inside the already-ready `80 GiB` Arch `ext4` environment.
3. **`ISO BOOT VERIFIED` & `LIVE RUNTIME VERIFIED` (Depends on #2 + VM/Hardware):** Requires booting the built Desktop ISO in VMware Workstation (`marklinux-install-test`) or target hardware to verify SDDM autologin, Hyprland, Quickshell, Linux 7.3 `rust_binder` (`CONFIG_ANDROID_BINDER_IPC_RUST=y`) + `mark-binderfs.service`, Waydroid/LXC container boot, Android Package Manager IPC, real APK install/update/uninstall/launch via `mai-package-service`, and NVIDIA Open DKMS GPU runtime.

---

## 15. Security & Integrity Guarantees Preserved

- Zero private OpenPGP keys generated, imported, or stored anywhere in `/mnt/h/LinuxOSbykrlmrk` or inside the Arch `ext4` image.
- `SigLevel = Never` remains completely eliminated (`Required DatabaseOptional` for official repos, `Required DatabaseRequired` for `[marklinux-custom]`).
- Desktop ISO build gate remains strictly fail-closed when `[marklinux-custom]` is unsigned or missing.
- Same-UID local socket security boundary remains honestly documented (review SHA-256 binding defends against TOCTOU/tampering, not same-UID UI attestation).
- Six excluded desktop bridge crates remain honestly flagged `desktop_bridges_integrated: false`.

---

## 16. Exact Operator Commands to Close the Desktop ISO Build Inside `builds/arch-build-env/`

Once the operator provides an external `GNUPGHOME` (outside the repository) and 40-hex fingerprint `MARKLINUX_SIGNING_KEY_FPR`:

```bash
# 1. Inspect external key, import upstream wlogout key, export public-only keyring, and sign [marklinux-custom] (non-root)
bash builds/arch-build-env/arch-env.sh exec-user \
  "GNUPGHOME=/var/tmp/operator-gnupg MARKLINUX_SIGNING_KEY_FPR=<40-HEX-FPR> \
   bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh export-public-keyring <40-HEX-FPR> && \
   GNUPGHOME=/var/tmp/operator-gnupg MARKLINUX_SIGNING_KEY_FPR=<40-HEX-FPR> \
   bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh build-and-verify <40-HEX-FPR>"

# 2. Trust public key in Arch build environment pacman keyring & verify preflight exits 0
bash builds/arch-build-env/arch-env.sh exec-root \
  "pacman-key --add os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/marklinux.gpg && \
   pacman-key --lsign-key <40-HEX-FPR> && \
   bash scripts/build/verify-custom-repo.sh && \
   bash scripts/build/verify-desktop-iso-preflight.sh"

# 3. Build and deeply verify the Desktop ISO
bash builds/arch-build-env/arch-env.sh exec-root \
  "MAI_REUSE_VERIFIED_ARTIFACT=1 MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 \
   bash scripts/build/build-desktop-iso.sh && \
   bash builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh --profile desktop \
     --iso /mnt/h/LinuxOSbykrlmrk/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso \
     --write-manifest /mnt/h/LinuxOSbykrlmrk/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json"

# 4. Cleanly unmount Arch ext4 environment
bash builds/arch-build-env/arch-env.sh umount
```

---

## 17. Final Verdict

- **Storage Cleanup:** **PASS** (`123.22 GiB` reclaimed; `78 GiB` free on `H:` after provisioning `80 GiB` Arch `ext4` image; `N:` untouched).
- **Dedicated Arch `x86_64` Build Environment:** **PASS** (`15/15` tools ready, `5/5` AUR packages compiled non-root, `nvidia-open-dkms` compiled against `linux-zen-headers`, Base ISO built & verified, `ext4` `AF_UNIX` `0700`/`0600` verified).
- **Source & Regression Verification:** **PASS** (`317/317` Rust offline locked, `138/138` Python across all 9 suites, `validate_source.py` `PASS`, `verify-native-arch-handoff.sh` `PASS`).
- **Desktop ISO Build:** **BLOCKED** solely by external operator OpenPGP signing key (`CUSTOM REPOSITORY SIGNED: BLOCKED`).
- **Boot & Live Runtime Verification:** **NOT TESTED** (requires VM/hardware boot following Desktop ISO build).
