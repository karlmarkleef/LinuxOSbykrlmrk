# Mark Linux 0.0.3_dev — Desktop ISO Profile Production Readiness

**Overall Profile Status**: `SOURCE VERIFIED` (Desktop ISO Profile Hardened; Custom Repo Built/Signed: `BLOCKED`; ISO Built: `BLOCKED`; ISO Boot Verified: `NOT TESTED`; Live Runtime Verified: `NOT TESTED`)
**Repository**: `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07` + uncommitted working tree)
**Version / Build ID**: `0.0.3_dev` / `021226_11911`

---

## 1. Summary of Resolved Desktop ISO Profile Blockers

All six previously identified desktop ISO profile blockers have been addressed in source and locked down with automated fail-closed validation:

| # | Previous Blocker | Resolution Applied | Verification Status |
|---|---|---|---|
| 1 | `sddm` missing from `packages.x86_64` while `display-manager.service` symlinked to `sddm.service` | Added official `[extra]` `sddm` (`0.21.0-7`) to both `os/packages/desktop.x86_64` and `os/arch-base/profiles/desktop/packages.x86_64`; verified `display-manager.service`, `autologin.conf`, `mark-hyprland.desktop`, and `marklinux-live-user.service` (`Before=getty@tty1.service sddm.service`) | `SOURCE VERIFIED` (boot: `NOT TESTED`) |
| 2 | Non-official / AUR packages lacked classification, provenance, and reproducible repo | Audited all 111→121 packages against live Arch `[core]`/`[extra]` DBs: reclassified 4 packages (`quickshell`, `songrec`, `gpu-screen-recorder`, `ttf-material-symbols-variable`) as official PGP-signed `[extra]`; pinned and audited the 5 genuine AUR packages (`breeze-plus`, `darkly`, `ttf-readex-pro`, `ttf-twemoji`, `wlogout`) in `os/custom-repo/packages.json` with non-root builder `scripts/build/build-custom-repo.sh` | Manifest/Script `SOURCE VERIFIED`; Built `.pkg.tar.zst`/`.sig` `BLOCKED` |
| 3 | `SigLevel = Never` in `os/arch-base/profiles/desktop/pacman.conf` | Replaced with `SigLevel = Required DatabaseOptional` globally and `[marklinux-custom]` with `SigLevel = Required DatabaseRequired`; documented external operator GPG key policy in `os/custom-repo/SIGNING_POLICY.md` (zero private keys in repo/ISO); added fail-closed `build-desktop-iso.sh` checks | `SOURCE VERIFIED` |
| 4 | Stock Arch `linux` kernel assumption / Binder compatibility | Audited actual upstream `config.x86_64` from Arch GitLab (`linux`, `linux-zen`, `linux-lts`) vs `kernel/build/m4.18.9d/config.validated`; selected **Option A: official Arch `linux-zen` (`[extra] 7.3.8.zen1-1`)** with `linux-zen-headers` + `nvidia-open-dkms` (replacing `linux` + `nvidia-open` to keep a single kernel) | `SOURCE VERIFIED` (runtime: `NOT TESTED`) |
| 5 | Boot configs, microcode, installer, and BinderFS setup not synchronized to chosen kernel | Updated GRUB (`grub.cfg`, `loopback.cfg`), Syslinux (`syslinux-linux.cfg`), systemd-boot (`01-archiso-linux.conf`, fixing multi-initrd syntax), and `installer/core/install.py` (+ overlay copy) to `vmlinuz-linux-zen` / `initramfs-linux-zen.img` + dual `intel-ucode.img` / `amd-ucode.img`; added idempotent `mark-binderfs.service` + `/usr/local/bin/mark-binderfs-setup` | `SOURCE VERIFIED` (boot: `NOT TESTED`) |
| 6 | Legacy `os/arch-base/profiles/base/profiledef.sh` identity (`0.0.1_dev_1101126_1`) & missing `mark-power-menu` permission in `desktop/profiledef.sh` | Synchronized `base/profiledef.sh` to `0.0.3_dev_021226_11911` (`MARKLINUX_003`) and added `["/usr/local/bin/mark-power-menu"]="0:0:755"` + `["/usr/local/bin/mark-binderfs-setup"]="0:0:755"` to `desktop/profiledef.sh`; `tests/validate_source.py` now passes 100% | `PASS` |

---

## 2. Real Arch Database Package Classification & AUR Security Audit

Audited against official Arch Linux x86_64 `core.db` and `extra.db` (`https://geo.mirror.pkgbuild.com/{core,extra}/os/x86_64/`) and official AUR RPC v5 / `aur.archlinux.org`:

- **Total direct packages in `desktop.x86_64`**: `121` (sorted `LC_ALL=C`, duplicate-free, byte-identical to `os/packages/desktop.x86_64`)
  - Official Arch `[core]`: **11** (all `x86_64`/`any`, 100% PGP-signed)
  - Official Arch `[extra]`: **105** (all `x86_64`/`any`, 100% PGP-signed)
  - Audited `[marklinux-custom]` (AUR): **5**
- **Full transitive dependency closure**: **907** resolved packages, **0** unresolved dependencies, **0** package conflicts, and stock `linux` is **absent** (`False`) from the entire transitive closure.

### Reclassified as Official Arch `[extra]` (No Custom Build Needed)

| Package | Official Repo | Audited Version | Arch | DB PGP Sig |
|---|---|---|---|---|
| `quickshell` | `[extra]` | `0.3.2-1` | `x86_64` | Present |
| `songrec` | `[extra]` | `0.8.3-1` | `x86_64` | Present |
| `gpu-screen-recorder` | `[extra]` | `6.2.3-1` | `x86_64` | Present |
| `ttf-material-symbols-variable` | `[extra]` | `2.874-1` | `any` | Present |

### Audited AUR Packages Pinned in `os/custom-repo/packages.json`

| Package | Version | Pinned AUR Commit | License | Maintainer | Out-of-Date | Integrity | Install Script | Audit Verdict & Key Findings |
|---|---|---|---|---|---|---|---|---|
| `breeze-plus` | `6.28.0-1` | `faf39cfda93ef93a4514e36674bcf5dcb80d3164` | `LGPL-2.1-only` | `tominjishi` | No | `sha256sums` | None | `APPROVED_FOR_PINNED_BUILD`: static icons only; official dep `breeze` verified; minor unquoted `$srcdir` safe in whitespace-free build dir |
| `darkly` | `0.5.49-1` | `077a6b42735f062784e5b4254b4dca7465dc0ee4` | `GPL-2.0-or-later` | `DeltaCopy` | No | `sha256sums` | None | `APPROVED_FOR_PINNED_BUILD`: clean CMake Qt6/KF6 source build; all 11 runtime deps + 2 makedeps verified in `[extra]` |
| `ttf-readex-pro` | `1.204-2` | `39ba0d6672e2be28c63112b6e68b36ddfa83d06f` | `OFL-1.1-RFN` | `xiota` | No | `sha256sums` | None | `APPROVED_FOR_PINNED_BUILD`: referenced by `quickshell/ii/modules/common/Config.qml`; pinned commit tarball; font assets only |
| `ttf-twemoji` | `17.0.2-3` | `b250a6d51a95fac41ec21f634522ad36177938f0` | `Apache-2.0`, `CC-BY-4.0` | `JoeBlakeB` | No | `sha256sums` (TTF/conf), `SKIP` (2 license URLs) | `ttf-twemoji.install` (audited: echo-only) | `APPROVED_WITH_CAVEATS`: downloads prebuilt TTF from maintainer release (SHA-256 pinned); `SKIP` on license URLs; optional reduction candidate since `[extra]` `noto-fonts-emoji` is present |
| `wlogout` | `1.2.2-0` | `9904ef2a49026b70e5288965423ee503c95f09cd` | `MIT` | `ArtsyMacaw` | No | `md5sums` + **GPG `.sig`** (`F4FDB18A9937358364B276E9E25D679AF73C6D2F`) | None | `APPROVED_WITH_CAVEATS`: weak `md5sums` mitigated by mandatory upstream PGP verification (`--skippgpcheck` forbidden); all 3 runtime + 3 build deps in `[extra]` |

---

## 3. Kernel Evaluation & Decision (Option A vs Option B)

Actual upstream configs audited directly from `gitlab.archlinux.org/archlinux/packaging/packages/{linux,linux-zen,linux-lts}/-/raw/main/config.x86_64` and `kernel/build/m4.18.9d/config.validated`:

| Kernel Symbol / Attribute | Arch `linux` (`7.3.8.arch1-1`) | **Option A: Arch `linux-zen` (`7.3.8.zen1-1`)** | Option B: LEOS M4.18.9D (`6.6.164-leos-m4.18.9e`) |
|---|---|---|---|
| `CONFIG_ANDROID_BINDER_IPC` (legacy C) | `not set` | `not set` (built-in `=y` on 6.x snapshots) | `y` |
| `CONFIG_ANDROID_BINDER_IPC_RUST` (mainline 7.x Rust Binder + `rust_binderfs`) | `y` | **`y`** | absent (Linux 6.6) |
| `CONFIG_ANDROID_BINDERFS` | provided by `rust_binder` (`binder` fs) | provided by `rust_binder` (`binder` fs) | `y` |
| `CONFIG_ANDROID_BINDER_DEVICES` | `""` (dynamic via `binderfs`) | `""` (dynamic via `binderfs`) | `"binder,hwbinder,vndbinder"` |
| `CONFIG_USER_NS` / `CONFIG_USER_NS_UNPRIVILEGED` | `y` / absent | **`y` / `y`** | `y` / absent |
| `CONFIG_PSI` (Android `lmkd`) | `y` | **`y`** | **`not set`** |
| `CONFIG_EROFS_FS` / `CONFIG_EROFS_FS_ZIP_LZMA` | `m` / `y` | `m` / `y` | `y` / `y` |
| `CONFIG_SQUASHFS` / `CONFIG_OVERLAY_FS` | `m` / `m` | `m` / `m` | `y` / `y` |
| `CONFIG_MEMCG` / `CONFIG_BRIDGE` / `CONFIG_VETH` / `CONFIG_SECCOMP_FILTER` | `y` / `m` / `m` / `y` | `y` / `m` / `m` / `y` | `y` / `y` / `y` / `y` |
| `CONFIG_DRM_VMWGFX` / `CONFIG_DRM_SIMPLEDRM` / `CONFIG_SYSFB_SIMPLEFB` | `m` / `y` / `y` | `m` / `y` / `y` | `y` / `y` / `y` |
| Arch package signing, `mkinitcpio` preset, headers, `pacman -Syu` | Official `[core]` | **Official `[extra]`** | **Unpackaged** (raw `bzImage` only; no PKGBUILD, no headers, no signing, no updates) |

**Selected Option**: **Option A — Official Arch `linux-zen` (`[extra]`)** + `linux-zen-headers` + `nvidia-open-dkms` (pinned and enforced by `os/arch-base/profiles/desktop/kernel-policy.json`).
- Single kernel only (stock `linux` and `nvidia-open`, which hard-depends on `linux`, are explicitly excluded and enforced by `build-desktop-iso.sh` and `tests/test_desktop_iso_profile.py`).
- BinderFS is mounted idempotently at boot via `mark-binderfs.service` -> `/usr/local/bin/mark-binderfs-setup` (`mount -t binder -o mode=0755,stats=global binder /dev/binderfs`), leaving dynamic node creation (`anbox-binder`, `anbox-vndbinder`, `anbox-hwbinder` via `BINDER_CTL_ADD` ioctl on `/dev/binderfs/binder-control`) to Waydroid `1.6.3`.
- Build pipeline fail-closed hardening in `scripts/build/build-desktop-iso.sh` validates `kernel-policy.json`, custom-repo DAG acyclicity, cryptographic `gpg --verify` + `sha256sum --check` on `[marklinux-custom]` before `mkarchiso`, and post-ISO `xorriso` artifact verification (`vmlinuz-linux-zen`, `initramfs-linux-zen.img`, `intel-ucode.img`, `amd-ucode.img`, `airootfs.erofs`) after ISO creation.

---

## 4. Desktop Dependency Closure Matrix

All 15 required desktop functional areas are closed against official Arch `[core]`/`[extra]` plus the 5 audited `[marklinux-custom]` packages:

- **Display Manager (SDDM)**: `sddm` (`[extra]`, pulls `xorg-server`, `xorg-xauth`, `pam`)
- **Compositor (Hyprland)**: `hyprland`, `hyprpaper`, `hyprlock`, `hypridle`, `hyprpicker`, `hyprshot`, `hyprsunset`, `xdg-desktop-portal-hyprland`
- **Desktop Shell (Quickshell)**: `quickshell` (`[extra]`), `cpptrace`, `jemalloc`, `fuzzel`, `mako`
- **Qt6 / QML**: `qt6-base`, `qt6-declarative`, `qt6-wayland`, `qt6-svg`, `qt6-5compat`, `qt6-imageformats`, `qt6-multimedia`, `qt6-multimedia-ffmpeg`, `qt6-shadertools`, `qt6-translations`
- **Audio (PipeWire)**: `pipewire`, `pipewire-pulse`, `pipewire-alsa`, `wireplumber`, `pavucontrol`
- **Wayland / XWayland**: `wayland` + `xorg-xwayland` (pulled transitively by `hyprland`), `wl-clipboard`, `wdisplays`, `wf-recorder`, `grim`, `slurp`, `wtype`
- **GTK**: `adw-gtk-theme`, `gtksourceview5`, `xdg-desktop-portal-gtk`, `zenity`, `thunar`, `thunar-archive-plugin`, `file-roller` (`gtk3` + `gtk4` resolved)
- **Fonts**: `noto-fonts`, `noto-fonts-emoji`, `inter-font`, `otf-font-awesome`, `ttf-cascadia-code-nerd`, `ttf-jetbrains-mono-nerd`, `ttf-material-symbols-variable` (`[extra]`), `ttf-readex-pro` (`[marklinux-custom]`), `ttf-twemoji` (`[marklinux-custom]`)
- **Network**: `networkmanager`, `bluez`, `bluez-utils`
- **GPU Userspace**: `mesa`, `nvidia-open-dkms` (+ `nvidia-utils`), `vulkan-intel`, `vulkan-radeon`, `vulkan-icd-loader` (transitive)
- **Microcode & Boot**: `amd-ucode`, `intel-ucode`, `linux-zen`, `linux-zen-headers`, `linux-firmware`, `mkinitcpio`, `mkinitcpio-archiso`, `grub`, `syslinux`, `efibootmgr`
- **LXC & Waydroid**: `lxc` (`1:7.0.0-3`), `waydroid` (`1.6.3-1`, pulls `python-gbinder`, `libgbinder`, `libglibutil`, `nftables`, `dnsmasq`, `python-gobject`, `python-dbus`) — zero proprietary GAPPS or emulator blobs
- **MAI & Desktop MIME**: `python`, `zenity`, `libnotify`, `wl-clipboard`, `xdg-desktop-portal`, `shared-mime-info`, `desktop-file-utils`, `xdg-utils`, plus staged `mai-package-service`

---

## 5. Exact Native Arch Build Host Runbook

The current host is Debian GNU/Linux 13 (trixie) on WSL2 (`9P` NTFS `/mnt/h`) and lacks `mkarchiso`, `pacman`, `pacstrap`, `arch-chroot`, `mkinitcpio`, `syslinux`, and `bsdtar`. To produce and validate the real ISO on a **native Arch Linux `x86_64` host** (with `ext4`/`btrfs` `/var/tmp` having ≥ 12 GiB free):

1. **Install native Arch build tools** (on the Arch build host only):
   `sudo pacman -S --needed archiso arch-install-scripts pacman mkinitcpio mkinitcpio-archiso erofs-utils squashfs-tools dosfstools mtools libisoburn syslinux libarchive grub base-devel git gnupg python`
2. **Provision external GPG signing key & public keyring** (outside the repository; see `os/custom-repo/SIGNING_POLICY.md`):
   - Import upstream `wlogout` verification key `F4FDB18A9937358364B276E9E25D679AF73C6D2F`.
   - Export ONLY the public release key to `os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/marklinux.gpg` + `marklinux-trusted` + `marklinux-revoked`.
   - Trust on the Arch build host: `sudo pacman-key --add .../marklinux.gpg && sudo pacman-key --lsign-key <KEY_FPR>`.
3. **Build and sign `[marklinux-custom]` as an UNPRIVILEGED user**:
   ```bash
   export MARKLINUX_SIGNING_KEY_FPR="<40-HEX-CHAR-FPR>"
   bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build-custom-repo.sh
   ```
4. **Run preflight gate** (must report `CUSTOM_REPO_STATUS: READY` and `HOST_ISO_BUILD_STATUS: READY`, exit `0`):
   ```bash
   bash /mnt/h/LinuxOSbykrlmrk/scripts/build/verify-desktop-iso-preflight.sh
   ```
5. **Build the real Desktop ISO**:
   ```bash
   sudo MAI_REUSE_VERIFIED_ARTIFACT=1 MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 \
     bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build-desktop-iso.sh
   ```
6. **Verify ISO artifacts & live runtime** before advancing status to `ISO BUILT` / `ISO BOOT VERIFIED` / `LIVE RUNTIME VERIFIED`:
   - Check `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.sha256` and inspect `/marklinux/boot/x86_64/vmlinuz-linux-zen`, `initramfs-linux-zen.img`, `intel-ucode.img`, `amd-ucode.img`.
   - Boot in UEFI & BIOS VMs; verify SDDM autologin -> Hyprland -> Quickshell, `/dev/binderfs/binder-control`, and execute the 16-step protocol in `android/docs/MAI_LIVE_RUNTIME_VALIDATION.md`.
