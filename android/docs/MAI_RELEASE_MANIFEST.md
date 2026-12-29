# Mark Android Integration (MAI) — Production Release Candidate Manifest

> **Release Gate Status**: `RELEASE CANDIDATE` (`SOURCE VERIFIED`, `PACKAGE VERIFIED` [MAI binary], `DESKTOP ISO PROFILE SOURCE VERIFIED`, `EXTERNAL BUILD HANDOFF READY`)
> **Native Arch Handoff Bundle**: `builds/handoff/native-arch-x86_64/` (`PASS` via `scripts/build/verify-native-arch-handoff.sh`)
> **ISO Built / Verified**: `BLOCKED` / `NOT TESTED` (Desktop ISO not built; requires native Arch Linux build host + signed `[marklinux-custom]` repo)
> **Live Runtime Verified**: `NOT TESTED` (Live Waydroid / LXC / Android Package Manager / Hyprland / Thunar / SDDM not executed on this host)

---

## 1. Build & Source Identity

| Field | Verified Value |
|---|---|
| Project Version (`VERSION`) | `0.0.3_dev` (pre-release development stream; no formal release tag minted) |
| Build Identifier (`BUILD_ID`) | `021226_11911` |
| Git Branch | `main` |
| Git HEAD | `9718e29918c74126348dea7b0d939dce3a088e07` (with uncommitted MAI & Desktop ISO Profile hardening tree) |
| Rust Toolchain | `rustc 1.89.0 (29483883e 2025-08-04)` / `cargo 1.89.0 (c24e10642 2025-06-23)` / `clippy 0.1.89` |
| Target Triple | `x86_64-unknown-linux-gnu` |
| `android/Cargo.lock` SHA-256 | `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77` (unchanged; `--locked --offline`) |
| Production Binary Path | `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu` |
| Production Binary SHA-256 | `9ed7bc57ce7d822aa60e87cac535fe930ce3a582037d784bcd5328b15b39a1bd` |
| Production Binary Size | `2,977,480` bytes |
| ELF Format | `ELF 64-bit LSB pie executable, x86-64, version 1 (SYSV), dynamically linked, interpreter /lib64/ld-linux-x86-64.so.2, stripped` |
| Dynamic Dependencies (`DT_NEEDED`) | `libgcc_s.so.1`, `libm.so.6`, `libc.so.6` |
| Machine-Readable Manifest | `builds/artifacts/mai-release-manifest.json` |

---

## 2. APK Verification & Compatibility Boundaries

### Supported & Independently Verified (Google `apksigner` 36.1.0, v0.9)

- **Signature Schemes**: APK Signature Scheme **v2**, **v3**, and **v2+v3** (single signer only).
- **Algorithms**: RSA-PSS SHA-256 (`0x0101`), RSA-PSS SHA-512 (`0x0102`), RSA-PKCS1 v1.5 SHA-256 (`0x0103`), RSA-PKCS1 v1.5 SHA-512 (`0x0104`), ECDSA P-256 SHA-256 (`0x0201`).
- **Protections**: Android 7.0 v2 4-byte zero trailing field compatibility (non-zero rejected), APK v2→v3 stripping protection (`0xbeeff00d`), zero-filled Verity padding (`0x42726577`, non-zero rejected), update signing-certificate continuity, and downgrade blocking.
- **Archive & Resource Bounds**: APK ≤ `512 MiB`, binary `AndroidManifest.xml` ≤ `16 MiB`, total declared uncompressed size ≤ `2 GiB`, ZIP entries ≤ `65,535`, binary XML string pool ≤ `100,000` items, XML depth ≤ `256`, APK Signing Block ≤ `64 MiB`.

### Explicitly Unsupported (Fail-Closed)

- **Bundles & Multi-APK formats**: `.apks`, `.xapk`, `.apkm`, `.aab`, and split APKs (`split=` manifest attribute).
- **Signature schemes & options**: v1-only (JAR signing), v3.1, v4, multiple signers, proof-of-rotation (`0x3ba06f8c`), DSA, Verity signatures, encrypted ZIP entries, ZIP64 archives.

---

## 3. Desktop ISO Profile, Kernel, Runtime & Systemd Integration

- **Architecture**: `LEOS Desktop (SDDM + Hyprland/Quickshell/Wayland) <-> MAI (mai-package-service / mark-apk / mark-apk-review-install) <-> Waydroid CLI <-> LXC Android userspace <-> Shared Linux kernel (Arch linux-zen with built-in Rust Binder / binderfs)`.
- **Kernel & Binder Setup**: Single official Arch `[extra]` `linux-zen` (`CONFIG_ANDROID_BINDER_IPC_RUST=y`, `CONFIG_USER_NS_UNPRIVILEGED=y`, `CONFIG_PSI=y`) + `linux-zen-headers` + `nvidia-open-dkms`, synchronized across GRUB, loopback, Syslinux, EFI (`01-archiso-linux.conf`), dual Intel/AMD microcode, `installer/core/install.py`, and idempotent `mark-binderfs.service` -> `/usr/local/bin/mark-binderfs-setup`.
- **Desktop & Android Packages** (`121` direct packages in `os/arch-base/profiles/desktop/packages.x86_64`): `11` `[core]` + `105` `[extra]` (incl. `sddm`, `linux-zen`, `lxc`, `waydroid`, `quickshell`, `shared-mime-info`, `desktop-file-utils`, `xdg-utils`, `vulkan-intel`, `vulkan-radeon`, `python`, `zenity`, `libnotify`, `wl-clipboard`, `xdg-desktop-portal`) + `5` pinned AUR packages in `[marklinux-custom]` (`breeze-plus`, `darkly`, `ttf-readex-pro`, `ttf-twemoji`, `wlogout`). Zero Google proprietary blobs, zero QEMU/emulators.
- **Pacman Signature Policy**: Global `SigLevel = Required DatabaseOptional`; `[marklinux-custom]` `SigLevel = Required DatabaseRequired`; zero `SigLevel = Never` or `TrustAll`; private GPG keys forbidden inside repository and ISO (`os/custom-repo/SIGNING_POLICY.md`).
- **Systemd User Unit**: `os/arch-base/profiles/desktop/airootfs/usr/lib/systemd/user/mai-package-service.service` (`ExecStart=/usr/local/bin/mai-package-service serve`, `ConditionFileIsExecutable=/usr/local/bin/mai-package-service`, `UMask=0077`, `Restart=no`, on-demand only).
- **MIME & Double-Click Integration**: `mark-apk.xml` → `application/vnd.android.package-archive`, `mark-apk-installer.desktop` → `/usr/local/bin/mark-apk-review-install -- %f`, `mark-android-apps.desktop` → `/usr/local/bin/mark-android-launch` (Hyprland `SUPER + SHIFT + A`).

---

## 4. Security Boundaries

- **Per-User IPC Boundary**: `$XDG_RUNTIME_DIR/mai/package-service.sock` (`0700` dir, `0600` socket, process `umask(0077)`, `SO_PEERCRED` UID enforcement, `64 KiB` request cap, `4 MiB` response cap, newline-delimited protocol v1, bounded operation timeouts, single-instance `package-service.lock`).
- **Same-UID Threat Model (Explicit Limitation)**: Unix socket permissions and `SO_PEERCRED` isolate against other UIDs, **not** against an arbitrary process running under the same UID. Review-to-install SHA-256 + package + signer binding defends against TOCTOU file swaps and accidental mismatch, not same-UID UI attestation.
- **Filesystem Hardening**: Symlink refusal (`symlink_metadata` + Unix `O_NOFOLLOW`), owner-UID verification (`meta.uid() == geteuid()`), `..` parent traversal & control-char rejection, `--` option-injection separators, atomic+fsync writes, non-swallowed cleanup/rollback errors, and `sanitize_for_log()`.
- **Permission Authority**: Android Package Manager remains the sole authority for Android permission grants; MAI never auto-grants Android permissions.
- **Desktop Bridges**: All 6 bridge crates remain excluded from the workspace (`desktop_bridges_integrated: false`).

---

## 5. Verification Evidence & Known Limitations

| Verification Check | Verified Evidence |
|---|---|
| `cargo fmt --all -- --check` | `PASS` |
| `cargo check --workspace --all-targets --locked --offline` | `PASS` |
| `cargo test --workspace --all-targets --locked --offline` | `PASS` (`309 passed, 0 failed, 2 pre-existing ignored`) |
| `cargo test --workspace --doc --locked --offline` | `PASS` (`8 passed, 0 failed`; total Rust `317 passed, 0 failed`) |
| Google `apksigner` 36.1.0 vector suite (`apksigner_vectors.rs`) | `PASS` (`10/10`) |
| `cargo clippy --workspace --all-targets --locked --offline` | `PASS` (`0` actionable warnings; `16` pre-existing non-actionable `dead_code`/`large_enum_variant` preserved) |
| `tests/test_mai_apk_review_install.py` | `PASS` (`40/40`) |
| `tests/test_mai_e2e.py` (against release binary) | `PASS` (`16/16`) |
| `tests/test_desktop_iso_profile.py` | `PASS` (`22/22`) |
| `tests/test_custom_repo.py` | `PASS` (`12/12`) |
| `tests/test_native_arch_handoff.py` | `PASS` (`12/12`) |
| `scripts/build/verify-native-arch-handoff.sh` | `PASS` (`builds/handoff/native-arch-x86_64`, `26/26` `SHA256SUMS` OK) |
| `tests/validate_source.py` | `PASS` (all checks, exit `0`) |
| `installer/tests/test_install.py` | `PASS` (`11/11`; total Python `113/113`) |
| `scripts/build/verify-desktop-iso-preflight.sh` | Sections 1–3 `PASS`; Sections 4–5 `BLOCKED` (exit `10`: signed `[marklinux-custom]` repo & native ArchISO host tools absent) |
| `git diff --check` & boundary hygiene | `PASS` (`0` `docs/M3*` edits, `0` `/tmp` writes, `0` `__pycache__`) |

**Unverified Limits (Not Claimed)**:
1. **Filesystem `AF_UNIX` socket bind & POSIX `0700`/`0600` enforcement on ext4/tmpfs**: `BLOCKED` on this WSL2 9P NTFS host (`EOPNOTSUPP` / `0777`). Covered via deterministic `SocketBindOps` unit tests and Linux abstract-socket E2E (`SO_PEERCRED` + `package-service.lock` active).
2. **Signed `[marklinux-custom]` Repository & Desktop ISO Build (`ISO BUILT: BLOCKED`, `ISO BOOT VERIFIED: NOT TESTED`)**: Requires a native Arch Linux `x86_64` host and external operator GPG signing key; execute the reproducible 9-stage handoff bundle in `builds/handoff/native-arch-x86_64/README.md` (see also `android/docs/MAI_DESKTOP_ISO_PROFILE_READINESS.md`).
3. **Live Runtime & ARM Assessment (`LIVE RUNTIME VERIFIED: NOT TESTED`)**: Live SDDM, Hyprland, Quickshell, BinderFS, Waydroid, LXC, and Android PM remain unverified until booted on target hardware/VM. Native `x86_64` and pure DEX APKs are supported; ARMv7/ARM64 native APKs fail closed and proprietary translators are excluded.
