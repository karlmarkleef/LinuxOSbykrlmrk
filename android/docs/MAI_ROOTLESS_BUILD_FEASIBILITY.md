# Mark Linux `0.0.3_dev` — Rootless Arch ISO Build Feasibility & Final Blocker Investigation

**Rootless Build Feasibility Verdict**: **`BLOCKED`**
**Repository**: `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07`, `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`)
**Host Audited**: Debian GNU/Linux 13 (`trixie`), `Linux 6.18.54.1-microsoft-standard-WSL2 x86_64`, `/mnt/h` mounted `9p` (`drvfs` NTFS, `uid=0,gid=0`, `21 GiB` free)

---

## 1. Host Capability Evidence

| Capability / Tool | Observed Result | Exit Code / Value |
|---|---|---|
| Session identity | `uid=0(root) gid=0(root)` | `CapEff=000001ffffffffff`, `Seccomp=0`, `NoNewPrivs=0` |
| Kernel user namespaces | `/proc/sys/user/max_user_namespaces=64397` | Available |
| Subordinate IDs | `/etc/subuid` & `/etc/subgid`: `karlmark1337:100000:65536`, `root:100000:65536` | Present for `root` & `karlmark1337`; absent for `nobody` |
| `unshare` (`util-linux 2.41.5`) + `newuidmap`/`newgidmap` | `unshare --user --map-root-user id` / `--mount` | `rc=0` |
| `unshare --fork --pid --mount --map-auto --map-root-user --setuid 0 --setgid 0 true` | As `root`: `rc=0`; as `nobody` (`setpriv --reuid=65534`): `no line matching user "nobody" in /etc/subuid` | `root`: `rc=0`; `nobody`: `rc=1` |
| Rootless container/emulation wrappers (`proot`, `bwrap`, `fakechroot`) | All absent (`MISSING`) | Cannot be installed globally |
| Native ArchISO tools (`mkarchiso`, `pacman`, `pacstrap`, `arch-chroot`, `mkinitcpio`, `syslinux`, `bsdtar`) | All absent (`MISSING`) | Cannot be installed globally |
| Auxiliary tools (`xorriso 1.5.6`, `mkfs.erofs 1.8.6`, `dump.erofs`, `grub-mkstandalone`, `mkfs.fat`, `mcopy`, `gpg 2.4.7`, `tar 1.35`, `zstd`, `systemd-analyze 257`, `update-mime-database`, `fakeroot`) | Present | Usable for offline verification only |
| Cached Arch bootstrap (`builds/cache/archlinux-bootstrap-2026.11.01-x86_64.tar.zst`, `122 MiB`) | PGP verified against `builds/cache/gnupg`: `Good signature from "Pierre Schmitz <pierre@archlinux.org>"` (`3E80CA1A8B89F69CBA57D98A76A5EF9054449A5C`) | `bootstrap_sig_rc=0` |
| Cached bootstrap contents (`33,304` entries) | Includes `pacman`, `pacstrap`, `arch-chroot`, `makepkg`, `repo-add`, `bsdtar`, `gpg`, `pacman-key`; **missing** `mkarchiso`, `mkinitcpio`, `syslinux` | Incomplete for ISO build |
| Repo-local Arch `ld-linux` + `pacman --version` probe | Executed inside `builds/tmp/`: `Pacman v7.1.0 - libalpm v16.0.1` | `mini_pacman_rc=0` |

---

## 2. Empirical `/mnt/h` (`9p` / NTFS) Filesystem Semantics Proof

All probes executed inside `builds/tmp/` and cleaned on exit:

| Primitive Tested on `/mnt/h` | Expected (POSIX / ArchISO) | Actual Observed | Impact on ISO Build in `/mnt/h` |
|---|---|---|---|
| `chmod 0600` | `0600` | `0777` | World-writable mode on every writable file |
| `chmod 0400` (`/etc/shadow`) | `0400` | `0555` | `/etc/shadow` becomes world-readable (`r-xr-xr-x`) |
| `chmod 0440` (`/etc/sudoers.d/10-live`) | `0440` | `0555` | `sudo` refuses world-readable sudoers file |
| `chmod 0700` (GPG / private dirs) | `0700` | `0777` | Unsafe permissions on GPG & systemd dirs |
| `chmod 4755` (`/usr/bin/sudo`, `pkexec`, `su`, `nvidia-modprobe`) | `4755` | `0777` | **Setuid bit completely lost** |
| `chown 1000:1000` (`alpm`, `sddm`, `polkitd`, `dbus`) | `1000:1000` | `rc=0`, stays `0:0` | Non-root daemon ownership silently dropped |
| Case sensitivity (`xt_DSCP.h` + `xt_dscp.h`) | `2` files | `1` file (`lower` overwrites `UPPER`) | **`63` case collisions** inside `archlinux-bootstrap` alone (`linux-zen-headers` & `terminfo` silently corrupted) |
| `mkfifo` | `rc=0` | `rc=1` (`Operation not supported`) | FIFOs fail with `EOPNOTSUPP` |
| `AF_UNIX` socket bind | `rc=0` | `errno=95` (`Operation not supported`) | `gpg-agent` / `pacman-key` sockets fail inside `/mnt/h` |
| `mkfs.erofs -zlzma,109 -E ztailpacking` + `dump.erofs` on `/mnt/h`-staged files | `/etc/shadow` `0400`, `sudoers` `0440`, `sudo` `4755` | `/etc/shadow` `0555`, `sudoers` `0555`, `sudo` `0777` (`rc=0`!) | **Silent corruption propagated directly into generated EROFS rootfs image** |

---

## 3. Pipeline Requirement Classification Matrix

| Pipeline Step / Script | Classification | Technical Reason |
|---|---|---|
| Rust `mai-package-service` offline build, `fmt`, `check`, `test`, `clippy`, `apksigner` vectors | **Runs directly on Debian WSL2** | Repo-local Rust `1.89.0` + `builds/mai-cargo-home` + repo-local `libseccomp` (`PASS`) |
| `tests/test_mai_apk_review_install.py`, `test_mai_e2e.py` (abstract socket), `test_desktop_iso_profile.py`, `test_custom_repo.py`, `installer/tests/test_install.py`, `validate_source.py` | **Runs directly on Debian WSL2** | Pure Python + repo-local binary + `builds/tmp` (`101/101 PASS`) |
| `verify-desktop-iso-preflight.sh` (Sections 1–3: artifact checksums, dry-run staging, MIME XML) & `verify-custom-repo.sh` | **Runs directly on Debian WSL2** | Uses `sha256sum`, `python3`, `tar --zstd`, `gpg`, `update-mime-database` inside `builds/tmp` (`PASS`) |
| Arch bootstrap `pacman --version` (read-only binary invocation) | **Runs in repo-local Arch userspace** | Proven (`rc=0`), **does not** imply `pacstrap`/`mkarchiso` can build a valid ISO |
| `build-custom-repo.sh` (`makepkg --sign`, `repo-add --sign --verify`) | **Needs non-root Arch userspace + POSIX filesystem + external GPG signing key** | Refuses `EUID == 0`; `makepkg` + `pacman` + `gpg-agent` require POSIX `0700`/sockets/case-sensitivity and an external operator GPG secret key outside repo |
| `pacstrap` (`arch-install-scripts-32-1`) & `mkinitcpio` + `dkms` (`nvidia-open-dkms`) | **Needs native POSIX filesystem + mount/chroot capabilities (or rootless `--map-auto` on ext4/btrfs)** | Requires case-sensitivity (`63+` collisions in bootstrap/kernel headers), POSIX modes/setuid/`chown` (`17+` setuid/sgid, `8+` owners), `AF_UNIX`, and `/proc`+`/sys`+`/dev`+`/run` mounts |
| `build-base-iso.sh` & `build-desktop-iso.sh` (`mkarchiso`) | **Cannot be satisfied in current environment** | `build-base-iso.sh` hard-requires `/usr/bin/mkarchiso` and `ext4` `/var/tmp` (≥ 12 GiB outside `H:`), plus signed `[marklinux-custom]` (`exit 8` fail-closed) |
| Live UEFI/BIOS boot, SDDM/Hyprland/Quickshell, NVIDIA DKMS load, Linux 7.3 `rust_binder`, Waydroid/LXC, real Android PM, ext4 `AF_UNIX` `0700`/`0600` | **Cannot be satisfied in current environment** | Requires real booted Linux VM or target hardware (VMware/WSL/host LXC prohibited here) |

---

## 4. Blockers in Exact Dependency Order

1. **Blocker 1 (Primary — Filesystem Semantics on `/mnt/h`)**: `/mnt/h` (`9p` `drvfs` NTFS) breaks case-sensitivity (`63` collisions in Arch bootstrap alone), destroys POSIX modes (`0400`→`0555`, `4755`→`0777`) and non-root `chown` (propagated directly into `mkfs.erofs`), and rejects `mkfifo` (`rc=1`) and `AF_UNIX` (`errno=95`). Building a rootfs inside `/mnt/h` produces a corrupted, non-functional ISO even if every tool were present.
2. **Blocker 2 (Missing Native Arch Build Tools)**: Host Debian 13 lacks `mkarchiso`, `pacman`, `pacstrap`, `arch-chroot`, `mkinitcpio`, `syslinux`, `bsdtar` (and `proot`/`bwrap`/`fakechroot`), and cached `archlinux-bootstrap-2026.11.01-x86_64.tar.zst` lacks `mkarchiso`, `mkinitcpio`, and `syslinux`.
3. **Blocker 3 (Mount / Chroot & Outside-`H:` Work Directory Policy)**: `pacstrap` and `build-base-iso.sh` require privileged mounts/chroot and native `ext4`/`btrfs` `/var/tmp` outside `/mnt/h`, which violate current host/repository boundaries.
4. **Blocker 4 (External Operator GPG Key & Non-Root Arch Build for `[marklinux-custom]`)**: `build-custom-repo.sh` refuses `EUID == 0` and requires an external operator GPG signing key outside the repository to sign the 5 pinned AUR packages and `marklinux-custom.db.tar.zst`.
5. **Blocker 5 (Boot & Live Runtime Verification)**: No real ISO exists yet and no VM/target hardware boot is permitted in this environment.

---

## 5. External Native Arch `x86_64` Build Handoff Bundle (Zero Changes to Current Host)

The minimal handoff plan is now packaged as a complete, read-only validated handoff bundle at `builds/handoff/native-arch-x86_64/` (`EXTERNAL BUILD HANDOFF READY: PASS`), verified by `scripts/build/verify-native-arch-handoff.sh` (`PASS`) and `tests/test_native_arch_handoff.py` (`12/12 PASS`):

- **Bundle Entrypoint & Runbook**: `builds/handoff/native-arch-x86_64/README.md` and `iso/ISO_BUILD_PROCEDURE.md`
- **Provenance & Dependency Lock**: `builds/handoff/native-arch-x86_64/dependency-lock.json` (`33424b3627950196dee35cd26b960ba77028263531a939e8f8b9392534fa789c`) & `HANDOFF_MANIFEST.json` (`4a3348d7531f2097576c34f06a1267e968cc9659670dc223c4c0ab1211130dd3`)
- **Audited AUR Snapshots & Signing Helper**: `builds/handoff/native-arch-x86_64/aur/` (5 pinned `PKGBUILD`/`.SRCINFO` snapshots + verified `wlogout` public PGP key `F4FDB18A9937358364B276E9E25D679AF73C6D2F.asc`) and `signing/operator-keyring-helper.sh`
- **Post-Build Rootless ISO/EROFS Verifier & CI Template**: `builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh` and `ci/arch-native-iso-handoff.workflow.yml` (manual `workflow_dispatch` + operator approval environment; inactive outside `.github/workflows/`)

Nothing further needs to be changed on this Debian 13 WSL2 host or Windows machine. To complete the remaining gates (`CUSTOM REPOSITORY SIGNED` → `BUILD ENVIRONMENT READY` → `BUILD READY` → `ISO BUILT` → `ISO BOOT VERIFIED` → `LIVE RUNTIME VERIFIED`):

1. **Place the repository on a native POSIX filesystem (`ext4`/`btrfs`/`xfs`)** on an **external native Arch Linux `x86_64` host or Arch CI runner** with ≥ 16 GiB free on native `ext4`/`btrfs` `/var/tmp` (all `scripts/build/*.sh` now dynamically resolve `$project` from `${BASH_SOURCE[0]}` and enforce POSIX `0700` / `df -PT` checks, while preserving verified `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` + `.sha256` and `mark-hardware-x86_64-unknown-linux-gnu` + `.sha256`).
2. **Run Stage 1 handoff preflight & Stage 2 native Arch dependency install**:
   ```bash
   bash scripts/build/verify-native-arch-handoff.sh
   sudo pacman -Syu --needed archiso arch-install-scripts pacman mkinitcpio \
     mkinitcpio-archiso erofs-utils squashfs-tools dosfstools mtools \
     libisoburn syslinux libarchive grub base-devel git gnupg python \
     desktop-file-utils shared-mime-info shellcheck \
     cmake extra-cmake-modules meson ninja scdoc
   ```
3. **Provision an external operator GPG signing key** (outside the repository, e.g. `export GNUPGHOME="$HOME/.gnupg-marklinux-release"`), inspect the 40-hex fingerprint, import the bundled verified `wlogout` public key, export **only** the public keyring (`marklinux.gpg`, `marklinux-trusted`, `marklinux-revoked`), and trust it on the Arch build host:
   ```bash
   export MARKLINUX_SIGNING_KEY_FPR="<40-HEX-CHAR-FPR>"
   bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh inspect-signing-key "$MARKLINUX_SIGNING_KEY_FPR"
   bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh import-upstream-aur-keys
   bash builds/handoff/native-arch-x86_64/signing/operator-keyring-helper.sh export-public-keyring "$MARKLINUX_SIGNING_KEY_FPR"
   ```
4. **Build, inspect, & sign `[marklinux-custom]` as an unprivileged Arch user**:
   ```bash
   MARKLINUX_SIGNING_KEY_FPR="$MARKLINUX_SIGNING_KEY_FPR" bash scripts/build/build-custom-repo.sh
   ```
5. **Trust on build host & run preflight (must exit `0` — `CUSTOM_REPO_STATUS: READY` & `HOST_ISO_BUILD_STATUS: READY`)**:
   ```bash
   sudo pacman-key --add os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings/marklinux.gpg
   sudo pacman-key --lsign-key "$MARKLINUX_SIGNING_KEY_FPR"
   bash scripts/build/verify-custom-repo.sh
   bash scripts/build/verify-desktop-iso-preflight.sh
   ```
6. **Build Base ISO (`builds/iso/base/`) & MAI-Integrated Desktop ISO (`builds/iso/`)**:
   ```bash
   sudo MARKLINUX_PROFILE="$PWD/os/arch-base/profiles/base" \
     MARKLINUX_ISO_OUTPUT_DIR="$PWD/builds/iso/base" \
     bash scripts/build/build-base-iso.sh
   sudo MAI_REUSE_VERIFIED_ARTIFACT=1 MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 \
     bash scripts/build/build-desktop-iso.sh
   ```
7. **Run deep rootless ISO/EROFS verification & manifest generation**, then execute UEFI & BIOS VM boot + live runtime checks per `builds/handoff/native-arch-x86_64/iso/LIVE_RUNTIME_VALIDATION_CHECKLIST.md` and `android/docs/MAI_LIVE_RUNTIME_VALIDATION.md`:
   ```bash
   bash builds/handoff/native-arch-x86_64/iso/verify-built-iso.sh \
     --profile desktop \
     --iso "$PWD/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso" \
     --write-manifest "$PWD/builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json"
   ```
