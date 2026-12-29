# MAI Offline Build & ISO Resource Manifest

This manifest tracks the repository-local resources used to build and verify
`mai-package-service` offline under `/mnt/h/LinuxOSbykrlmrk`, plus the external
Arch Linux host prerequisites still required to assemble the final desktop ISO.

---

## 1. Rust 1.89.0 Toolchain (Repository-Local — RECOVERED & VERIFIED)

- **Location**: `/mnt/h/LinuxOSbykrlmrk/builds/toolchains/rust-1.89.0/`
- **Cached official tarball**: `/mnt/h/LinuxOSbykrlmrk/builds/cache/toolchains/rust-1.89.0-x86_64-unknown-linux-gnu.tar.xz`
- **Source**: `https://static.rust-lang.org/dist/rust-1.89.0-x86_64-unknown-linux-gnu.tar.xz`
- **Verified SHA-256**: `c4f2796b10ee886001f0799bc40caea38746403a33c379d77878c4f4683f9b51` (`sha256sum -c`: `OK`)
- **Host target**: `x86_64-unknown-linux-gnu`
- **Verified executables**:
  - `bin/rustc` -> `rustc 1.89.0 (29483883e 2025-08-04)`
  - `bin/cargo` -> `cargo 1.89.0 (c24e10642 2025-06-23)`
  - `bin/rustfmt` -> `rustfmt 1.8.0-stable (29483883ee 2025-08-04)`
  - `bin/rustdoc` -> `rustdoc 1.89.0 (29483883e 2025-08-04)`
  - `bin/clippy-driver` & `bin/cargo-clippy` -> `clippy 0.1.89 (29483883ee 2025-08-04)`
  - `lib/rustlib/x86_64-unknown-linux-gnu/` (installed via official `install.sh --without=rust-docs,rust-docs-json-preview --disable-ldconfig`)

---

## 2. Offline Cargo Registry Cache (Repository-Local — RECOVERED & VERIFIED)

- **Location**: `/mnt/h/LinuxOSbykrlmrk/builds/mai-cargo-home/`
- **Authoritative lockfile**: `android/Cargo.lock` (format `version = 4`, SHA-256
  `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77`, unchanged)
- **Workspace crates (5)**: `mai-core`, `mai-package-manager`,
  `mai-security-manager`, `mai-waydroid-adapter`, `mark-apk-inspector`
- **Populated via**: `cargo fetch --manifest-path android/Cargo.toml --locked --target x86_64-unknown-linux-gnu`
- **Contents**: **266** `.crate` archives in `registry/cache/`, **266** unpacked
  crate source trees in `registry/src/`, and crates.io sparse index metadata in
  `registry/index/`. Sufficient for 100% offline `cargo check`, `cargo test`,
  `cargo test --doc`, `cargo clippy`, and `cargo build --release` on
  `x86_64-unknown-linux-gnu`.

---

## 3. Native `libseccomp` Development SDK (Repository-Local — RECOVERED & VERIFIED)

Required for `mai-security-manager` (`libseccomp = "0.3"` / `libseccomp-sys`):

- **Extracted SDK**: `/mnt/h/LinuxOSbykrlmrk/builds/dependencies/libseccomp/`
- **Cached Debian `trixie` packages & metadata**: `/mnt/h/LinuxOSbykrlmrk/builds/cache/packages/`
  - `InRelease` + `Packages.xz` (SHA-256 `be3d7d96a040eda0505c1808cccc67f183bbc05dff0842c50f88e6c396557412` verified against `InRelease`)
  - `libseccomp-dev_2.6.0-2_amd64.deb` — SHA-256 `12326d36a510cafeda0f33d0a97439f7812e1e56128c4b79091142ce5cf07766` (`OK`)
  - `libseccomp2_2.6.0-2_amd64.deb` — SHA-256 `89d5138e05fb6a86b9afd8b54dc0fb4b14f4c27c05e6c5f767c2132bdf808531` (`OK`)
- **pkg-config**: `builds/dependencies/libseccomp/usr/lib/x86_64-linux-gnu/pkgconfig/libseccomp.pc`
  rewritten with repository-local `prefix=/mnt/h/LinuxOSbykrlmrk/builds/dependencies/libseccomp/usr`
  (`pkg-config --modversion libseccomp` -> `2.6.0`). Automatically wired by
  `scripts/build/build-mai-package-service.sh`.

---

## 4. Built Production Artifact (Repository-Local — BUILT & VERIFIED)

- **Executable**: `/mnt/h/LinuxOSbykrlmrk/builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu`
- **Checksum file**: `/mnt/h/LinuxOSbykrlmrk/builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu.sha256`
- **Size**: `2,907,800` bytes (stripped x86-64 PIE ELF, LTO + `opt-level = 3`)
- **SHA-256**: `9a191f09643769556f3c74e36e8a6791b0aa1fd6220fb5da8fc14f75bf3a0d4a`
- **Dynamic libraries**: `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`

---

## 5. ArchISO Build Tools & Prerequisites

### Recovered inside repository (`H:`)
- **Pinned Arch bootstrap archive**: `/mnt/h/LinuxOSbykrlmrk/builds/cache/archlinux-bootstrap-2026.11.01-x86_64.tar.zst` (`122 MiB`, downloaded from `https://fastly.mirror.pkgbuild.com/iso/2026.11.01/`)
  - **SHA-256**: `655bc99849b80859173fa39338a6c910185e952173f6a1a61526cfa34ab8339c` (matches `tools/build/arch-bootstrap.lock.json`)
  - **GPG signature**: Good signature from `Pierre Schmitz <pierre@archlinux.org>`, key `3E80 CA1A 8B89 F69C BA57  D98A 76A5 EF90 5444 9A5C`, verified via `builds/cache/gnupg` and `builds/cache/archlinux-bootstrap-2026.11.01-x86_64.tar.zst.sig`.
  - Contains `root.x86_64/usr/bin/{pacman,pacstrap,arch-chroot,bsdtar}`.

### Remaining external/host prerequisites for ISO generation (BLOCKED on this Debian host)
The ArchISO pipeline (`scripts/build/extract-arch-bootstrap.sh`,
`scripts/build/prepare-arch-tools.sh`, `scripts/build/build-base-iso.sh`,
`scripts/build/build-desktop-iso.sh`) cannot run within the current Debian 13
non-privileged/H:-only execution boundary because:
1. `/usr/bin/mkarchiso` (`archiso 92-1`) is not installed on the host (`build-base-iso.sh` exits 2).
2. `build-hardware-detect.sh` requires `/usr/bin/cargo` and `/usr/bin/rustfmt` in the Arch root (exits 2 on host).
3. Extracting the Arch bootstrap rootfs with Linux ownership/capabilities (`LIBARCHIVE.xattr.security.capability`), running `prepare-arch-tools.sh` (`mount --bind`, `arch-chroot`, installing `archiso`, `grub`, `qemu-system-x86`, `rust`), and running `mkarchiso` (`pacstrap`, `arch-chroot`, `mkinitcpio`, 111 desktop packages) require an ext4 work filesystem (`/var/tmp` outside `H:`) and privileged mounts, which are explicitly out of bounds in this environment.

---

## 6. Verification Commands

```bash
# Run full offline MAI formatting, checks, unit/integration tests, doctests, clippy, and release build
# (remove prior artifact first if rebuilding intentionally, since the script refuses to overwrite)
bash scripts/build/build-mai-package-service.sh

# Verify built binary and checksum
file builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu
ldd builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu
sha256sum --check builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu.sha256

# Run Python MAI review/routing/packaging regression suite
PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s tests -p 'test_mai*.py' -v
```
