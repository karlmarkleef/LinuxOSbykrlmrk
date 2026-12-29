# Mark Linux `0.0.3_dev` — Final Pre-Build Audit, Blocker Closure & Readiness Verification Report

**Executive Verdict**: `SOURCE VERIFIED` (`PASS`) for Desktop ISO Profile, Installer Parity, Custom Repo Blueprint/Verifier, Upstream AUR Source Verification, MAI Source & **External Native Arch `x86_64` Build Handoff (`builds/handoff/native-arch-x86_64/`, `PASS`)**; `PACKAGE VERIFIED` (`PASS`) for MAI Release Binary (`mai-package-service`) and audited Official Arch Packages; `CUSTOM REPOSITORY SIGNED` `BLOCKED`; `BUILD ENVIRONMENT READY` `BLOCKED`; `BUILD READY` `BLOCKED`; `ISO BUILT` `BLOCKED`; `ISO BOOT VERIFIED` `NOT TESTED`; `LIVE RUNTIME VERIFIED` `NOT TESTED`.

---

## 1. Repository Baseline & Preservation

- **Repository**: `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07`)
- **Version / Build ID**: `0.0.3_dev` / `021226_11911`
- **`android/Cargo.lock` SHA-256**: `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` (unchanged)
- **Disk Capacity on `/mnt/h`**: `21 GiB` free (`442G / 462G` used, `96%`); all temporary audit downloads cleaned automatically via `EXIT` traps.
- **Preservation**: All 7 prior audit fixes preserved; all pre-existing unrelated dirty changes preserved (`builds/logs/prebuild-audit-baseline-git-status.txt`); `docs/M3.7`–`docs/M3.20` strictly untouched (`M3_DIFF_COUNT=0`); zero destructive git operations, commits, or pushes.

---

## 2. Build Blocker Closure Summary (In-Repo Blockers Closed)

| # | Area | Blocker Closed in This Pass | Evidence / Verification |
|---|---|---|---|
| 1 | Custom Repo Upstream Integrity | Cryptographically verified all 5 AUR pinned git commits (`MATCHES_HEAD`) and downloaded + verified all 5 upstream source archives (SHA-256 for `breeze-plus`, `darkly`, `ttf-readex-pro`, `ttf-twemoji` + `75-twemoji.conf`; MD5 + newly pinned SHA-256 + **actual upstream GPG signature** for `wlogout`: `Good signature from "Haden Collins <collinshaden@gmail.com>"`, `VALIDSIG F4FDB18A9937358364B276E9E25D679AF73C6D2F`) | Pinned in `os/custom-repo/packages.json`; verified in `tests/test_custom_repo.py` (`PASS`) |
| 2 | Custom Repo Build Reproducibility & Atomic Promotion | Hardened `scripts/build/build-custom-repo.sh` with `SOURCE_DATE_EPOCH`, explicit `verified_source_sha256` verification on downloaded sources, isolated staging (`staged-repo/`) with atomic promotion + rollback on failure, and automatic `verify-custom-repo.sh` gate | `bash -n` + `tests/test_custom_repo.py` (`PASS`) |
| 3 | Custom Repo Offline Cryptographic Verifier | Hardened `scripts/build/verify-custom-repo.sh` with `TMPDIR` containment, pacman DB alias validation (`marklinux-custom.db` & `.db.sig`), `./` tar-path normalization, complete `SHA256SUMS` coverage, unmanifested package rejection, and `VALIDSIG` trust/revocation enforcement | `12/12` tests in `tests/test_custom_repo.py` (`PASS`; zero private keys generated) |
| 4 | ISO Build Pipeline Repeatability & Post-ISO Size Gate | Exported `TMPDIR="$project/builds/tmp"` in all 4 pipeline scripts; verified `installer/core/{install,partition}.py` parity before build; fixed `scripts/build/build-base-iso.sh` `stage_installer()` so it never deletes pre-existing tracked overlay installer files; upgraded post-ISO `xorriso` check in `build-desktop-iso.sh` to enforce non-zero byte sizes; audited all 11 host tools in `verify-desktop-iso-preflight.sh` | `tests/test_custom_repo.py::test_preflight_is_repeatable_and_leaves_no_transient_artifacts` (`PASS`) |
| 5 | Prior 7 Audit Defects Preserved | `mark-binderfs-setup` (`stats=global` / plain `binder`, zero `mode=`), `kernel-policy.json` (binary `linux-zen-7.3.8.zen1-1` `vmlinuz.ikconfig` SHA-256 `95d261b3...` 0-diff match), `waydroid.app.install.desktop` removal in `mimeapps.list`, SDDM `Relogin=false` + `mark-session` TTY guard, `marklinux-live-user.service` without `KillMode=none`, `installer/core/install.py` `linux-zen` + SDDM + `mark-binderfs.service` parity | `22/22` `test_desktop_iso_profile.py` + `11/11` `test_install.py` + `validate_source.py` (`PASS`) |
| 6 | External Native Arch `x86_64` Build Handoff & Portable Pipeline Hardening | Removed hardcoded `/mnt/h/LinuxOSbykrlmrk` paths across all 6 `scripts/build/*.sh` scripts; added fail-closed POSIX `0700` / `df -PT` work-filesystem guards, `MARKLINUX_ISO_OUTPUT_DIR` Base-vs-Desktop output separation, `PKGBUILD` SHA-256 + built `.pkg.tar.zst` `.PKGINFO` archive verification in `build-custom-repo.sh`; created `builds/handoff/native-arch-x86_64/` (`dependency-lock.json`, `HANDOFF_MANIFEST.json`, `SHA256SUMS`, `aur/`, `signing/`, `iso/`, `ci/`) and read-only validator `scripts/build/verify-native-arch-handoff.sh` | `scripts/build/verify-native-arch-handoff.sh` (`PASS`) + `12/12` `tests/test_native_arch_handoff.py` (`PASS`) |

---

## 3. Verified 5 AUR Package Upstream Checksums & Signatures

| Package | Version | Pinned AUR Commit | Verified Upstream Source SHA-256 | Upstream PGP / Status |
|---|---|---|---|---|
| `breeze-plus` | `6.28.0-1` | `faf39cfda93ef93a4514e36674bcf5dcb80d3164` | `breeze-plus-6.28.0.tar.gz`: `2462371450507e224aa04404666919e16dcebc4ef120b1349f21cef316d21a73` | Upstream SHA-256 `PASS`; Arch `.pkg.tar.zst` build `BLOCKED` |
| `darkly` | `0.5.49-1` | `077a6b42735f062784e5b4254b4dca7465dc0ee4` | `v0.5.49.tar.gz`: `14e4072d72fe946f4ad095a1a02411a6b0518b03ff065db17cf044553aa3fb03` | Upstream SHA-256 `PASS`; Arch `.pkg.tar.zst` build `BLOCKED` |
| `ttf-readex-pro` | `1.204-2` | `39ba0d6672e2be28c63112b6e68b36ddfa83d06f` | `readex-pro-1.204-1a5aaa4.tar.gz`: `128848eba1ae8fe0454f279a367f5ef0e932949e131382f7b3e26b9373c9a7e4` | Upstream SHA-256 `PASS`; Arch `.pkg.tar.zst` build `BLOCKED` |
| `ttf-twemoji` | `17.0.2-3` | `b250a6d51a95fac41ec21f634522ad36177938f0` | `Twemoji-17.0.2.ttf`: `795b1c0fb2b89e9341826aa36fdee6510edcdee2ad6226e0d386130ab0ea2910`; `75-twemoji.conf`: `a77a7775557efc1c17781c0fc35a0f7ec5ccd58f233573f8875032fb8575680e` | Upstream SHA-256 `PASS`; Arch `.pkg.tar.zst` build `BLOCKED` |
| `wlogout` | `1.2.2-0` | `9904ef2a49026b70e5288965423ee503c95f09cd` | `wlogout-1.2.2.tar.gz`: `70742b32479ae34ed544ce1fe5b6d92845857d4c4dfe55fccd4eb993f0dd0d9e`; `.sig`: `618dae73ec41372f5620d29c26a6d0c572eaaacafb9a1086251ce66c6ba157e2` | Upstream MD5 + SHA-256 + **GPG `VALIDSIG F4FDB18A9937358364B276E9E25D679AF73C6D2F`** (`Haden Collins`) `PASS`; Arch `.pkg.tar.zst` build `BLOCKED` |

---

## 4. Build Environment Capability Audit (11 Tools)

**Host**: Debian GNU/Linux 13 (trixie), `Linux 6.18.54.1-microsoft-standard-WSL2 x86_64`, `/mnt/h` mounted `9p` (`drvfs` NTFS, `uid=0,gid=0`, `21 GiB` free). See `android/docs/MAI_ROOTLESS_BUILD_FEASIBILITY.md` for full empirical rootless build probes (`9p`/NTFS mode/setuid/case-collision/`AF_UNIX`/`mkfifo` & `dump.erofs` evidence) and the minimal external handoff plan.

| Tool | Host Status | Version / Path | Capability on Current Host |
|---|---|---|---|
| `mkarchiso` | `MISSING` | — | `BLOCKED` (requires native Arch `archiso` + root + ext4/btrfs work dir) |
| `pacman` | `MISSING` | — | `BLOCKED` (requires native Arch host) |
| `pacstrap` | `MISSING` | — | `BLOCKED` (requires native Arch `arch-install-scripts` + privileged mounts) |
| `arch-chroot` | `MISSING` | — | `BLOCKED` (requires native Arch + privileged mounts, forbidden on host) |
| `mkinitcpio` | `MISSING` | — | `BLOCKED` (requires native Arch chroot/pacstrap) |
| `syslinux` | `MISSING` | — | `BLOCKED` (requires native Arch `syslinux`) |
| `bsdtar` | `MISSING` | — | `BLOCKED` for ArchISO (`tar --zstd` used for offline DB verification) |
| `xorriso` | `PRESENT` | `1.5.6` (`/usr/bin/xorriso`) | Usable for ISO inspection/verification; cannot replace `mkarchiso` alone |
| `systemd-analyze` | `PRESENT` | `systemd 257` (`/usr/bin/systemd-analyze`) | Used for static unit syntax verification (`PASS`) |
| `shellcheck` | `MISSING` | — | Optional static linter absent (`bash -n` executed on all scripts instead) |
| `desktop-file-validate` | `MISSING` | — | Optional validator absent (Python `configparser` validation executed instead) |

**Auxiliary host tools verified present**: `gpg` (2.4.7), `tar` (1.35), `zstd`, `sha256sum`, `md5sum`, `git`, `python3`, `bash`, `update-mime-database`, `mkfs.erofs` (1.8.6), `dump.erofs`, `fsck.erofs`, `grub-mkstandalone`, `mkfs.fat`, `mcopy`.

---

## 5. Kernel, Rust Binder & NVIDIA Verification Status

- **Kernel (`linux-zen-7.3.8.zen1-1-x86_64.pkg.tar.zst`)**: Binary `vmlinuz` (`d4f59b66...`) `extract-ikconfig` SHA-256 `95d261b341ada8413c66df92325949e5f694966f0faa707e7f78427bf712cc9c` matches Arch GitLab commit `58b26855` `config.x86_64` byte-for-byte (`0` diffs), Arch PGP signed by `Jan Alexander Steffens (heftig)`. Confirmed `CONFIG_ANDROID_BINDER_IPC_RUST=y`, `CONFIG_USER_NS=y`, `CONFIG_USER_NS_UNPRIVILEGED=y`, `CONFIG_PSI=y`, `CONFIG_DRM_SIMPLEDRM=y`, `CONFIG_SYSFB_SIMPLEFB=y`, `CONFIG_EROFS_FS_ZIP_LZMA=y`.
- **Rust Binder vs Waydroid `1.6.3-1`**: Static ioctl ABI matches (`BINDER_CTL_ADD _IOWR(98, 1, 264)`); runtime compatibility remains **`NOT RUNTIME VERIFIED`** (`NOT TESTED`).
- **NVIDIA DKMS (`nvidia-open-dkms 620.85.02-1` + `linux-zen-headers 7.3.8.zen1-1`)**: Exact kernel/header version parity (`7.3.8.zen1-1` == `7.3.8.zen1-1`), DKMS build prerequisites (`dkms`, `gcc`, `make`, `patch`, `gawk`, `kmod`, `binutils`, `libelf`, `openssl`, `pahole`, `zstd`) resolved in official Arch closure; `nv_drm_modeset_module_param = true` & `nv_drm_fbdev_module_param = true` compiled-in; `nvidia` is NOT forced into `mkinitcpio` `MODULES=()` and `dkms` ALPM hook returns `0` on failure so Intel/AMD/VMware/`simpledrm` fallback boot is never broken. Actual DKMS compilation remains **`NOT BUILD VERIFIED`** (`BLOCKED`).

---

## 6. Acceptance Criteria (8 Gates)

| Gate | Status | Verified Evidence / Blocker |
|---|---|---|
| `SOURCE VERIFIED` | `PASS` | Rust `317/317` (`0` failed, `2` ignored; `10/10` `apksigner`), `cargo fmt`/`check`/`clippy` (`0` actionable), Python `113/113` (`40` MAI + `16` E2E + `22` Desktop ISO profile + `12` custom repo + `11` installer + `12` native Arch handoff), `validate_source.py` `PASS`, `verify-native-arch-handoff.sh` `PASS`, `git diff --check` `PASS`, 5 AUR `PKGBUILD` + upstream SHA-256 + `wlogout` GPG `PASS` |
| `PACKAGE VERIFIED` | `PASS` (MAI binary + 8 official Arch pkgs) / `BLOCKED` (5 AUR `.pkg.tar.zst`) | `mai-package-service` SHA-256 `9ed7bc57...` verified; 8 official Arch packages SHA-256 + Arch PGP verified; 5 AUR packages await non-root Arch `makepkg --sign` |
| `CUSTOM REPOSITORY SIGNED` | `BLOCKED` | Requires external operator GPG signing key + non-root Arch execution of `scripts/build/build-custom-repo.sh` and public-key-only export to `airootfs/usr/share/pacman/keyrings/` |
| `BUILD ENVIRONMENT READY` | `BLOCKED` | Host is Debian 13 WSL2 over `9p` NTFS missing `mkarchiso`, `pacman`, `pacstrap`, `arch-chroot`, `mkinitcpio`, `syslinux`, `bsdtar` (`verify-desktop-iso-preflight.sh` exits `10`) |
| `BUILD READY` | `BLOCKED` | Blocked by `CUSTOM REPOSITORY SIGNED` and `BUILD ENVIRONMENT READY` |
| `ISO BUILT` | `BLOCKED` | No real ISO built on this host; `build-desktop-iso.sh` non-dry-run fails closed at exit `8` |
| `ISO BOOT VERIFIED` | `NOT TESTED` | Requires booting real ISO in UEFI & BIOS VM/hardware |
| `LIVE RUNTIME VERIFIED` | `NOT TESTED` | Requires live SDDM, Hyprland, Quickshell, NVIDIA DKMS, `/dev/binderfs`, Rust Binder, Waydroid, LXC, real Android PM, and ext4/tmpfs `AF_UNIX` `0700`/`0600` testing |
