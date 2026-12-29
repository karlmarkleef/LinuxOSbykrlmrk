# MAI Desktop ISO Readiness Report

**Status**: `DESKTOP ISO PROFILE SOURCE VERIFIED` — **CUSTOM REPO NOT BUILT (`BLOCKED`), ISO NOT BUILT (`ISO VERIFIED: NO`), LIVE RUNTIME NOT VERIFIED (`LIVE RUNTIME VERIFIED: NO`)**
**Repository**: `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07` + uncommitted working tree)

See `android/docs/MAI_DESKTOP_ISO_PROFILE_READINESS.md` for the full Phase A–I desktop profile audit, real Arch DB classification, AUR security audit, kernel evaluation, dependency closure, and native Arch build runbook.

---

## 1. Verified Desktop ISO Profile & Staging Checklist

| Readiness Item | Evidence / Path | Status |
|---|---|---|
| Verified `mai-package-service` release binary | `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` (`ELF 64-bit LSB pie executable, x86-64, stripped`, `2,977,480` bytes, `NEEDED`: `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`) | `PASS` |
| Binary SHA-256 checksum | `9ed7bc57ce7d822aa60e87cac535fe930ce3a582037d784bcd5328b15b39a1bd` (`sha256sum --check` OK) | `PASS` |
| Verified `mark-hardware` binary & checksum | `builds/artifacts/mark-hardware-x86_64-unknown-linux-gnu` (`5bace9952a71d87be1804293d7c89a3168f7a993f42892537411f87e9e59f75e`, `sha256sum --check` OK) | `PASS` |
| SDDM integration | `sddm` added to `packages.x86_64` (`[extra] 0.21.0-7`); `display-manager.service` -> `/usr/lib/systemd/system/sddm.service`, `autologin.conf` (`User=mark`, `Session=mark-hyprland.desktop`), `mark-hyprland.desktop`, `marklinux-live-user.service` (`Before=getty@tty1.service sddm.service`) | `SOURCE VERIFIED` |
| Binder-enabled kernel & boot configs | Single official Arch `[extra]` `linux-zen` + `linux-zen-headers` + `nvidia-open-dkms` (stock `linux` & `nvidia-open` removed); GRUB, loopback, Syslinux, EFI (`01-archiso-linux.conf`), and `installer/core/install.py` updated to `vmlinuz-linux-zen` / `initramfs-linux-zen.img` + dual `intel-ucode.img` / `amd-ucode.img` | `SOURCE VERIFIED` |
| Idempotent BinderFS boot setup | `airootfs/etc/systemd/system/mark-binderfs.service` -> `/usr/local/bin/mark-binderfs-setup` (`0:0:755` in `profiledef.sh`, enabled in `multi-user.target.wants/`); mounts `/dev/binderfs` once if kernel advertises `binder`, never uses `mknod`, never blocks desktop boot | `SOURCE VERIFIED` |
| Pacman signature policy | `os/arch-base/profiles/desktop/pacman.conf` enforces `SigLevel = Required DatabaseOptional` globally and `[marklinux-custom]` with `SigLevel = Required DatabaseRequired` (zero `SigLevel = Never`, zero `TrustAll`, zero private keys in repo/ISO) | `SOURCE VERIFIED` |
| Audited custom repo provenance & builder | `os/custom-repo/packages.json` pins all 5 audited AUR packages (`breeze-plus`, `darkly`, `ttf-readex-pro`, `ttf-twemoji`, `wlogout`); `os/custom-repo/SIGNING_POLICY.md`; non-root `scripts/build/build-custom-repo.sh` | Source `SOURCE VERIFIED`; Signed DB/packages `BLOCKED` |
| Fail-closed staging & preflight gates | `scripts/build/build-desktop-iso.sh` & `scripts/build/verify-desktop-iso-preflight.sh` enforce artifact checksums, profile parity, SDDM, `linux-zen` (`kernel-policy.json`), boot paths, signature policy, zero private keys, custom-repo DAG/GPG verification before `mkarchiso`, and post-ISO `xorriso` kernel/initramfs/rootfs verification (zero `|| true`) | `PASS` (dry-run & non-dry-run fail-closed exit `8`); Host ISO build `BLOCKED` |
| `profiledef.sh` executable permissions & identity | Both `base/profiledef.sh` and `desktop/profiledef.sh` match `0.0.3_dev_021226_11911`; all overlay + staged binaries (incl. `mai-package-service`, `mark-binderfs-setup`, `mark-power-menu`) declare `0:0:755` | `PASS` |
| On-demand MAI systemd user unit & MIME | `mai-package-service.service` (`UMask=0077`, `Restart=no`, on-demand), `mark-apk.xml` (`update-mime-database` PASS), `mark-apk-installer.desktop`, `mark-android-apps.desktop`, `mimeapps.list`, `lxc` + `waydroid` in `packages.x86_64` (zero GAPPS/emulators) | `SOURCE VERIFIED` |

---

## 2. Remaining External / Host Blockers (Before `ISO BUILT` / `LIVE RUNTIME VERIFIED`)

1. **Signed `[marklinux-custom]` repository (`BLOCKED`)**: The 5 pinned AUR packages (`breeze-plus`, `darkly`, `ttf-readex-pro`, `ttf-twemoji`, `wlogout`) must be compiled non-root and GPG-signed into `builds/custom-repo/x86_64` on a native Arch Linux `x86_64` host using an external operator signing key (`scripts/build/build-custom-repo.sh`), and ONLY the public keyring exported to `airootfs/usr/share/pacman/keyrings/`.
2. **Native Arch ISO build environment (`BLOCKED`)**: This host is Debian 13 WSL2 (`/mnt/h` on 9P NTFS) lacking `mkarchiso`, `pacman`, `pacstrap`, `arch-chroot`, `mkinitcpio`, `syslinux`, and `bsdtar`.
3. **Live boot & Waydroid runtime validation (`NOT TESTED`)**: Real UEFI/BIOS ISO boot, SDDM autologin, Hyprland/Quickshell rendering, `rust_binder`/`binderfs`, `waydroid init`, and the 16-step live APK lifecycle in `android/docs/MAI_LIVE_RUNTIME_VALIDATION.md` remain unexecuted until an ISO is built and booted on target hardware/VM.
