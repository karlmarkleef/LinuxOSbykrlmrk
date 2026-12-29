# Mark Linux `0.0.3_dev` — Phase 2 Arch Linux `x86_64` Build Environment Report

**Gate Verdict**: **`BUILD_ENVIRONMENT_READY: PASS`**
**Architecture**: Split dual-environment (Debian 13 WSL2 for Rust/Python/source verification; dedicated native Arch Linux `x86_64` on `80 GiB` loopback `ext4` for `pacman`, `makepkg`, AUR compilation, `mkarchiso`, `mkinitcpio`, `dkms`, and ISO verification).

---

## 1. Location, Filesystem & Capacity

| Property | Verified Value |
|---|---|
| Environment Backing Image | `/mnt/h/LinuxOSbykrlmrk/builds/arch-build-env/archlinux-x86_64.ext4.img` (`80 GiB` pre-allocated `ext4`, label `MARKARCHBLD`) |
| Managed Wrapper Script | `/mnt/h/LinuxOSbykrlmrk/builds/arch-build-env/arch-env.sh` (`mount`, `umount`, `status`, `exec-root`, `exec-user`) |
| Mount Point | `/mnt/h/LinuxOSbykrlmrk/builds/arch-build-env/root` (`/dev/loop0`, `fstype=ext4`) |
| Repository Binding | Non-recursive `mount --bind /mnt/h/LinuxOSbykrlmrk` -> `<root>/mnt/h/LinuxOSbykrlmrk` (zero duplicate source checkout) |
| Native `ext4` Workspace Overlay | `<root>/var/tmp/marklinux-builds-tmp` bind-mounted onto `<root>/mnt/h/LinuxOSbykrlmrk/builds/tmp` so `makepkg`, GPG `0700`, and `AF_UNIX` run on `ext4` |
| Unprivileged Build Account | `archbuilder` (`uid=1000`, `gid=1000`, scoped `/etc/sudoers.d/10-archbuilder` mode `0440` for `/usr/bin/pacman` only) |
| Host Drive `H:\` Before / After Deployment | `159 GiB` free (post-Phase 1) → **`78 GiB` free** (`462 GiB` total, `385 GiB` used, `84%`) |
| Inside Arch `ext4` (`/`, `/var/tmp`) | `79 GiB` total, `3.9 GiB` used, **`71 GiB` free** (`6%` used) |
| Drive `N:\` (`/mnt/n`) | Untouched (`50 GiB` free of `239 GiB`) — `H:` chosen per Priority #1 after Phase 1 freed `123.22 GiB` |
| Host / VHDX / `C:` Isolation | Zero `C:` access, zero Debian host package changes, zero changes to `tools/wsl-build/ext4.vhdx` or physical partitions |

---

## 2. Bootstrap Provenance & Installed Official Arch Packages (`25/25`)

- **Bootstrap Archive**: `builds/cache/archlinux-bootstrap-2026.11.01-x86_64.tar.zst`
  - SHA-256: `655bc99849b80859173fa39338a6c910185e952173f6a1a61526cfa34ab8339c` (`OK`)
  - OpenPGP: `VALIDSIG 3E80CA1A8B89F69CBA57D98A76A5EF9054449A5C` (`Pierre Schmitz <pierre@archlinux.org>`)
- **Pacman Mirror & Trust**: Official `https://geo.mirror.pkgbuild.com/$repo/os/$arch` with `pacman-key --init && pacman-key --populate archlinux` (strict official PGP verification; zero `SigLevel = Never`).

| Package | Installed Version | Package | Installed Version |
|---|---|---|---|
| `archiso` | `92-1` | `base-devel` | `1-2` |
| `arch-install-scripts` | `32-1` | `git` | `2.56.1-1` |
| `pacman` | `7.1.0.r9.g54d9411-4` | `gnupg` | `2.4.9-4` |
| `mkinitcpio` | `42.2-1` | `python` | `3.14.10-1` |
| `mkinitcpio-archiso` | `73-1` | `desktop-file-utils` | `0.29-1` |
| `erofs-utils` | `1.9.4-2` | `shared-mime-info` | `2.5.1-2` |
| `squashfs-tools` | `4.7.5-1` | `shellcheck` | `0.12.0-3` |
| `dosfstools` | `4.2-5` | `cmake` | `4.5.1-1` |
| `mtools` | `1:4.0.50-1` | `extra-cmake-modules` | `6.33.0-1` |
| `libisoburn` | `1.5.8.2-1` | `meson` | `1.12.1-2` |
| `syslinux` | `6.04.pre3.r3.g05ac953c-5` | `ninja` | `1.13.2-3` |
| `libarchive` | `3.8.11-2` | `scdoc` | `1.11.5-1` |
| `grub` | `2:2.16-1` | | |

---

## 3. Empirical Environment & Pipeline Verification Results

### A. POSIX & Filesystem Semantics (`ARCH_USER_POSIX=PASS`)
Verified as unprivileged `archbuilder` (`uid=1000`, `gid=1000`) on `/var/tmp` (`ext4`) and `builds/tmp` (`ext4`):
- `0700` dir: `1000:1000:700` (`PASS`)
- `0400` file: `400`, `0600` file: `600`, `4755` setuid: `0:0:4755` (`PASS`)
- Case sensitivity (`xt_DSCP.h` vs `xt_dscp.h`): distinct `UP`/`LO` (`PASS`)
- Symlink & FIFO (`mkfifo`): `PASS`
- Filesystem `AF_UNIX` socket bind + `chmod 0600`: `af_unix=OK mode=0o600` (`PASS`)

### B. Handoff Integration & Desktop Preflight inside Arch
- `(cd builds/handoff/native-arch-x86_64 && sha256sum --check SHA256SUMS)`: **`26/26 OK`**
- `bash scripts/build/verify-native-arch-handoff.sh`: **`PASS`**
- `desktop-file-validate` on `mark-apk-installer.desktop` & `mark-android-apps.desktop`: **`PASS`** (zero errors)
- `bash scripts/build/verify-desktop-iso-preflight.sh`:
  - Sections 1–3 (artifact checksums, dry-run staging, MIME DB): **`PASS`**
  - Section 5 (Arch build host tool audit): **`15/15 PRESENT`** (zero `HOST_ISO_BUILD_STATUS: BLOCKED`!)
  - Section 4 (`CUSTOM_REPO_STATUS`): **`BLOCKED`** (exits `10` solely because operator GPG signing key has not signed `[marklinux-custom]` yet)

### C. Real Non-Root Compilation of All 5 Audited AUR Packages (`ALL_5_AUR_PACKAGES_COMPILED_AND_VERIFIED=PASS`)
Executed as `archbuilder` (`uid=1000`) at pinned 40-hex commits + `PKGBUILD` SHA-256 + upstream source SHA-256 + `wlogout` upstream PGP (`VALIDSIG F4FDB18A9937358364B276E9E25D679AF73C6D2F`), unsigned (zero private key created/forged):

| Package | Built Archive | Size (Bytes) | Payload Entries | SHA-256 (Unsigned Verification Build) |
|---|---|---:|---:|---|
| `breeze-plus` | `breeze-plus-6.28.0-1-any.pkg.tar.zst` | `583,362` | `904` | `b5aa2c1b340ca09efa0ee458d94a05582f36d6035f73857cbfc9aaa294b1a876` |
| `darkly` | `darkly-0.5.49-1-x86_64.pkg.tar.zst` | `486,844` | `80` | `9d89415a15517786b78193e51c12d030ae50ed518b4966cb27c7bf7e2b134a46` |
| `ttf-readex-pro` | `ttf-readex-pro-1.204-2-any.pkg.tar.zst` | `260,482` | `18` | `664b38ad065349c53382a92286bd381e97b3cec2d0e4e29f1a9f2ffb906de16b` |
| `ttf-twemoji` | `ttf-twemoji-17.0.2-3-any.pkg.tar.zst` | `3,379,239` | `12` | `a8dc418ba35bcffcfbbaee3d339fd6e561ffa384b58c772924fab6733feac6a4` |
| `wlogout` | `wlogout-1.2.2-0-x86_64.pkg.tar.zst` | `104,489` | `41` | `9196cd3ce7f13269040a179b44996eeb77ed29b48cc2a7f390c4429433cd3fa2` |

### D. Real `mkarchiso` Build & Verification (`BASE ISO BUILT & VERIFIED: PASS`)
Executed via `scripts/build/build-base-iso.sh` on native `ext4` `/var/tmp` (`70 GiB` free) and verified via `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh --profile base`:
- **ISO Path**: `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (`914,698,240` bytes / `873 MiB`)
- **ISO SHA-256**: `ff437364656e182156b19cb39e201be84d482f760cd2cb4cc990eb3cc35b97f0` (`OK`)
- **`airootfs.erofs` SHA-256**: `6675cbb9682dd1053e459f9a2be0048e73be8230d0e68beb8638cbc5151d3d5d` (`fsck.erofs --extract`: `PASS`; `/etc/shadow`: `0:0:0400` `PASS`; `157` packages installed including `6/6` declared base packages; UEFI GRUB + BIOS Syslinux El Torito + `MARKLINUX_003` verified)
- **Manifest**: `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` (`sha256sum --check`: `OK`, `boot_verified=false`, `live_runtime_verified=false`)

### E. Real NVIDIA Open DKMS + `linux-zen-headers` Build Verification (`PASS`)
Tested inside a disposable `ext4` `pacstrap` root (`/var/tmp/nvidia-dkms-verify-*`, cleaned on exit):
- Installed: `linux-zen 7.3.8.zen1-1`, `linux-zen-headers 7.3.8.zen1-1`, `nvidia-open-dkms 620.85.02-1`, `dkms 3.5.1-1`, `gcc 16.2.1`.
- `dkms status`: `nvidia/620.85.02, 7.3.8-zen1-1-zen, x86_64: installed` (`5/5` modules built: `nvidia.ko.zst`, `nvidia-drm.ko.zst`, `nvidia-modeset.ko.zst`, `nvidia-uvm.ko.zst`, `nvidia-peermem.ko.zst`; `mkinitcpio` succeeded).

---

## 4. Real Bugs Discovered & Fixed During Live Arch Execution

1. **`builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh` & `iso/verify-built-iso.sh`**: Off-by-one `$project` resolution (`$handoff_dir/../..` resolved to `builds/` instead of repo root; fixed to `$handoff_dir/../../..`).
2. **`scripts/build/build-custom-repo.sh`**: `git -C "$project" log -1 --format=%ct` failed with `detected dubious ownership` when non-root `archbuilder` (`uid=1000`) read the `uid=0` bind-mounted repo; fixed with `git -c safe.directory="$project" -C "$project"`.
3. **`builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`**: `erofs-utils 1.9.4` `dump.erofs --path=/missing` writes `<E> erofs: read inode failed` to stderr while returning exit code `0`, causing a false positive on `/root/.gnupg/private-keys-v1.d`; fixed to require `"Path :" in probe.stdout and "read inode failed" not in probe.stderr`.
4. **`builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh`**: `.manifest.json.sha256` wrote basename only instead of repo-relative path (`out_p.relative_to(project)`), breaking `sha256sum --check` from `$REPO_ROOT`; fixed and verified `OK`.

---

## 5. Remaining Operator Actions (Desktop ISO Signing & Boot/Runtime)

Only an **external operator OpenPGP signing key** (outside the repository) is required to sign `[marklinux-custom]` and build the Desktop ISO inside this ready Arch `ext4` environment:

```bash
# 1. Supply operator GPG home outside repo & 40-hex fingerprint, then export public keyring + build signed [marklinux-custom]
bash builds/arch-build-env/arch-env.sh exec-user \
  'export GNUPGHOME=/home/archbuilder/.gnupg-operator MARKLINUX_SIGNING_KEY_FPR=<40-HEX-FPR> &&
   bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh export-public-keyring "$MARKLINUX_SIGNING_KEY_FPR" &&
   bash scripts/build/build-custom-repo.sh'

# 2. Trust public key on Arch build host & verify preflight exits 0 (CUSTOM_REPO_STATUS: READY & HOST_ISO_BUILD_STATUS: READY)
bash builds/arch-build-env/arch-env.sh exec-root \
  'pacman-key --add os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/marklinux.gpg &&
   pacman-key --lsign-key <40-HEX-FPR> &&
   bash scripts/build/verify-desktop-iso-preflight.sh'

# 3. Build & verify Desktop ISO
bash builds/arch-build-env/arch-env.sh exec-root \
  'MAI_REUSE_VERIFIED_ARTIFACT=1 MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 bash scripts/build/build-desktop-iso.sh'
bash builds/arch-build-env/arch-env.sh exec-user \
  'bash builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh --profile desktop \
    --iso /mnt/h/LinuxOSbykrlmrk/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso \
    --write-manifest /mnt/h/LinuxOSbykrlmrk/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json'
```
