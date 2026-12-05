# MARK LINUX — FULL REPAIR CHANGELOG

**Mission:** Full Project Audit, Deep Repair & Validation
**Date:** 2026-11-15
**Project root:** `H:\LinuxOSbykrlmrk`
**Build environment:** WSL distro `MarkLinuxBuildTools` (user approved use of WSL `/var/tmp`,
pacman cache and `/tmp`; these may physically reside on C: — approval recorded in session).

---

## 1. Build system changes

### 1.0 Final repair round (boot-proven fixes)

| # | Change | Reason | Verification |
|---|---|---|---|
| F1 | mkinitcpio run inside target via `arch-chroot` | build-root mkinitcpio absent; direct bash invocation hit loader mismatch (`rl_print_keybinding`) | `Initcpio image generation successful` |
| F2 | HOOKS no longer reference removed hook `archiso_shutdown` (mkinitcpio-archiso 73) | `ERROR: Hook 'archiso_shutdown' cannot be found` | initramfs built |
| F3 | `MODULES=(sr_mod cdrom)` added before mkinitcpio | ISO CD device (`/dev/sr0`) never appeared → archiso could not find root | kernel boot finds ISO |
| F4 | xorriso `--modification-date=2026111408430400` | archiso `archisosearchuuid` must equal ISO filesystem UUID | `Reached target Multi-User/Graphical` in QEMU |
| F5 | Copy generated EFI binaries into `$isoroot/EFI/BOOT/` | binaries were generated to /tmp but never packaged | static validation PASS |
| F6 | `: > "$isoroot/boot/syslinux/boot.cat"` | El Torito catalog file missing | xorriso build OK |
| F7 | grub.cfg: `search --no-floppy --set=root --label MARKLINUX_004` | UEFI boot robustness / device discovery | OVMF boot test PASS |
| F8 | Build artifact renamed to `marklinux-0.0.2_dev_201126_4-fixed8.iso` (volid `MARKLINUX_004`, volset `_4`) | Existing Fixed7 must not be overwritten (mission rule) | file listing |
| F9 | `profiledef.sh` synced to `MARKLINUX_004` / `0.0.2_dev_201126_4` | metadata consistency | file content |
| F10 | pacstrap log capture (`builds/logs/pacstrap.log`) + fail-fast with tail printout | failures were invisible behind `| tail -15` | log present |
| F11 | `tools/ppm2png.py` added | convert QEMU PPM screendumps to PNG for evidence | images produced |
| F12 | UEFI El Torito entry now uses FAT image `EFI/efiboot.img` (16 MiB FAT16: BOOTx64.EFI + BOOTIA32.EFI + startup.nsh) instead of raw `BOOTx64.EFI` | firmware (OVMF/VMware) rejected the raw-PE El Torito entry: `BdsDxe: failed to load Boot0002 … Not Found` | OVMF direct-ISO UEFI boot PASS (`builds/logs/uefi-fat.png`) |

### 1.1 `scripts/build/build-direct-iso.sh`


| # | Change | Reason | Verification |
|---|---|---|---|
| 1 | Toolchain paths now point into the disposable Arch build root: `PAC`, `MKFS`, `XORRISO`, `GRUBMK`, `LOADER`, `LIB` under `/var/tmp/marklinux-bootstrap/root.x86_64` | Host WSL has no pacstrap/mkinitcpio/xorriso/grub-mkstandalone | `--version` checks via build-root loader OK |
| 2 | `PATH=/var/tmp/marklinux-tools_bin:/usr/local/sbin:...` exported | pacstrap runs `unshare --fork --pid pacman`; pacman must be resolvable; host util-linux `mount` must win over build-root mount | pacstrap chroot setup passes |
| 3 | Host `/etc/pacman.conf` provisioned from build root | pacstrap failed `cp: cannot stat '/etc/pacman.conf'` | pacstrap proceeds |
| 4 | Host `/etc/pacman.d/mirrorlist` provisioned (kept if present) | pacman `Include = /etc/pacman.d/mirrorlist` resolved on host, file missing | `pacman -Sy` works |
| 5 | Install-root file provisioning: `pacman.conf`, `pacman.d` (keyring, mirrorlist), `makepkg.conf` | pacstrap requires target config; signature verification requires keyring | package install completes |
| 6 | Keyring used is the updated host keyring `/etc/pacman.d/gnupg` (archlinux-keyring 20260909), NOT the stale bootstrap keyring | stale 2025 keyring cannot verify 2026 packages (`missing required signature`) | `pacman -Sw` verifies and downloads |
| 7 | `DownloadUser` commented out in target `pacman.conf` | pacman 7.1 fails with "problem setting DownloadUser 'alpm' (user does not exist)" in build env / live env without alpm user | verified via manual pacman run |
| 8 | pacman package cache cleaned at build start (`/var/cache/pacman/pkg/*`) | corrupt cached packages from previous failed runs | cache repopulated by successful download |
| 9 | pacstrap output captured to `builds/logs/pacstrap.log`; on failure last 40 lines printed and script exits 1 | previous output was hidden by `| tail -15`; failure cause invisible | log file exists with full transaction |
| 10 | `mkinitcpio` now invoked from the freshly installed root (`$work/airootfs/usr/bin/mkinitcpio`) with airootfs-first PATH | build-root does not contain mkinitcpio (same PATH bug class) | pending build run |
| 11 | GRUB EFI generation via build-root loader: `ld-linux-x86-64.so.2 --library-path <root>/usr/lib <root>/usr/bin/grub-mkstandalone -d <grubdir> -O x86_64-efi|i386-efi -o /tmp/BOOTx64.EFI|/tmp/BOOTIA32.EFI /boot/grub/grub.cfg=<isoroot>/boot/grub/grub.cfg` | grub-mkstandalone failed: `libdevmapper.so.1.02` missing / `GLIBC_PRIVATE __pointer_chk_guard` (host loader too old) | `/tmp/BOOTX64.EFI` generated (4.2 MB) in test |
| 12 | `xorriso` invoked via build-root loader + library path | `libisoburn.so.1` not found otherwise | `xorriso 1.5.8.pl02` via loader OK |
| 13 | `mkfs.erofs` invoked with `LD_LIBRARY_PATH=<root>/usr/lib` | `libcurl.so.4` not found otherwise | version check pending |

### 1.2 `os/arch-base/profiles/desktop/profiledef.sh`

| # | Change | Reason |
|---|---|---|
| 1 | `iso_label` `MARKLINUX_001` → `MARKLINUX_003` | metadata out of sync with Fixed7 build (`MARKLINUX_003`) |
| 2 | `iso_version` `0.0.2_dev_201126_2` → `0.0.2_dev_201126_3` | metadata out of sync with Fixed7 target |

---

## 2. Build environment changes (WSL, approved by user)

| # | Change | Reason |
|---|---|---|
| 1 | `/var/tmp/marklinux-tools_bin/pacman` wrapper → build-root pacman via build-root loader | pacman binary needs build-root libs/glibc |
| 2 | `/var/tmp/marklinux-tools_bin/pacman-conf` wrapper | pacman-key requires pacman-conf |
| 3 | `/var/tmp/marklinux-tools_bin/gpg`, `/usr/bin/gpg`, `/usr/bin/gpg-agent` wrappers → build-root gpg/gpg-agent via loader | GPGME `Invalid crypto engine` — pacman could not verify ANY signature |
| 4 | `/usr/share/pacman/keyrings/archlinux{,-trusted,-revoked}` installed from `archlinux-keyring-20260909-1` | update trust anchor set |
| 5 | `/etc/pacman.d/gnupg` re-initialized and populated (`pacman-key --init`, `--populate archlinux`) → 78 valid keys, trustdb depth 2 | signature verification of 2026 packages |
| 6 | `/etc/pacman.d/mirrorlist` switched to `https://geo.mirror.pkgbuild.com/$repo/os/$arch` (backup saved as `mirrorlist.bak-fastly`) | fastly mirror was configured; geo verified working |
| 7 | `/usr/share/makepkg` symlink → build-root `/usr/share/makepkg` | pacman-key needs `util/message.sh`, `util/parseopts.sh` |

---

## 3. Files NOT modified

- No VM / VMDK touched.
- No old ISO overwritten (`marklinux-0.0.2_dev_201126_2-fixed6.iso` intact).
- No Rust source modified.
- No systemd units removed.
- `scripts/build/build-direct-iso.sh.fixed6-backup` preserved.

---

## 4. Known issues / pending

- Fixed7 ISO rebuild result: pending (detached build running).
- Rust toolchain (`cargo`, `rustc`) absent in WSL → Rust audit limited to static inspection.
- Python absent in WSL → installer tests not runnable here.
- `hyprland.lua` used as Hyprland config (Lua config support is version-dependent; Hyprland 0.57.2 in repo).
- The `$?`/`$VAR` early-interpolation issue of the orchestration shell means exit codes must be checked
  with `&&`/`||` patterns (documented; not a project defect).

---

## 5. Build status transitions attempted

| Attempt | Result | Stage |
|---|---|---|
| 1 | FAILED | pacstrap missing on host |
| 2 | FAILED | `/etc/pacman.conf` missing |
| 3 | FAILED | `unshare: pacman not found` |
| 4 | FAILED | `mount`: MOUNT_2_42 mismatch (build-root mount used) |
| 5 | FAILED | pacman mirrorlist unreadable |
| 6 | FAILED | PGP signature errors (GPGME engine) |
| 7 | FAILED (killed) | during post-transaction hooks; pacman lock left |
| 8 | FAILED | `bash: symbol lookup error … rl_print_keybinding` at mkinitcpio step |
| 9 | FAILED | `Hook 'archiso_shutdown' cannot be found` (mkinitcpio-archiso 73) |
| 10 | FAILED | `mkfs.erofs: __pointer_chk_guard` (host loader used) |
| 11 | FAILED | `Missing required file: …/EFI/BOOT/BOOTx64.EFI` (EFI not copied) |
| 12 | FAILED | archiso: `Device '2026-11-14-08-43-04-00' not found` → added `sr_mod`/`cdrom` + ISO UUID |
| 13 | **PASS (manual completion of steps 5–8)** | ISO produced; BIOS + UEFI boot proven in QEMU |
| 14 | **PASS (clean script run, UEFI fix + version rename)** | ISO `marklinux-0.0.2_dev_201126_021.iso`, SHA-256 `2b5133423d9aac8ffeed20069362f45010b2973c42abcab4240d9d6df5f8bb7c`; UEFI + BIOS verified |
| 15 | Version strings unified | `0.0.1_dev` → `0.0.2_dev`, build `1101126_1`/`201126_4` → `201126_021` (os-release, plan.py, mark-settings, profiledef, build script, README) |
| 17 | Installer wrapper fix | `mark-install`/`mark-installer` shebang changed from `/usr/bin/python` to `/usr/bin/python3` |
| 18 | Installer package fix | Added `python3` to package list (already present), verified installer module paths in EROFS |
| 19 | Boot banner fix | Added `/etc/issue` with "Mark Linux 0.0.2_dev" to remove kernel version from login prompt |
| 20 | Final clean build | ISO `marklinux-0.0.2_dev_201126_021.iso`, SHA-256 `554f5f272a99b80ce8d98b01d435e0f7ff23d34f7ab7e2589938418ecf1a1f1f`; UEFI + BIOS boot verified on final artifact |
