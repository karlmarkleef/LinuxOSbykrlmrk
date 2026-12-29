# MAI Rebuild Status

**Verdict: B. MAI BUILD PARTIALLY VERIFIED**

The repository-local Rust `1.89.0` toolchain, offline Cargo registry cache,
repository-local `libseccomp` development SDK, and pinned Arch Linux bootstrap
archive have all been recovered inside `/mnt/h/LinuxOSbykrlmrk` with verified
official checksums/signatures. All five active MAI Rust crates now pass offline
`cargo fmt --check`, `cargo check`, `cargo test` (**283 passed, 0 failed**, plus
**8/8 doctests**), and `cargo clippy` (**0 errors**). The production stripped
release executable `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu`
(**2,907,800 bytes**, SHA-256 `9a191f09643769556f3c74e36e8a6791b0aa1fd6220fb5da8fc14f75bf3a0d4a`)
has been built strictly offline and verified.

Desktop ISO image generation (`mkarchiso` / Arch chroot on ext4), independent
`apksigner` fixtures, live Waydroid/LXC/Android PM runtime behavior, and
hardware/GPU verification remain **BLOCKED** by host/boundary constraints.

This document supersedes `docs/waydroid-migration/11_FINAL_IMPLEMENTATION_REPORT.md`
and reflects the exact verified state on disk.

---

## 1. Repository state

- **Branch**: `main`
- **HEAD**: `9718e29918c74126348dea7b0d939dce3a088e07` (unchanged; no commit,
  push, reset, clean, checkout, restore, stash, or rebase performed)
- **Preserved work**: All unrelated LEOS worktree changes, `android/Cargo.lock`
  (SHA-256 `338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77`),
  and all historical `docs/M3.7`–`docs/M3.20` documents remain untouched.
- **Boundaries observed**: All downloads, toolchains, Cargo cache, `libseccomp`
  SDK, Arch bootstrap tarball, compiler target directory, and built artifacts
  remain strictly inside `/mnt/h/LinuxOSbykrlmrk` — zero Windows `C:` access,
  zero WSL start or VHDX access, zero VMware/LXC/disk/EFI/bootloader/firmware/
  kernel modification, zero global host package installations, zero privileged
  mounts.

---

## 2. Bugs found and fixed (cumulative across finalization, clean-fix, and build-recovery passes)

### Pass A — Service, APK review/signature, Waydroid lifecycle, MIME, launcher routing
- `apk-installer/src/signature.rs`: Fixed `signer_certificate_sha256` to SHA-256
  hash the signer DER certificate (64 hex chars) instead of raw DER hex; accepted
  strictly zero-filled `VERITY_PADDING_BLOCK_ID` (`0x42726577`) while rejecting
  non-zero padding (`Invalid`) and keeping v3.1/rotation/multi-signer/unknown IDs
  fail-closed (`Unsupported`).
- `apk-installer/src/{apk.rs,lib.rs,main.rs}`: Fixed invalid trailing comma in
  rendered JSON; added case-insensitive rejection of `.apks`, `.xapk`, `.apkm`,
  `.aab` and nested split archives; fixed broken intra-doc links.
- `mai-waydroid-adapter/src/{cli.rs,lib.rs,model.rs,health.rs,mock.rs}`: Fixed
  foreground `waydroid session start` timeout/self-kill with
  `spawn_waydroid_session_start()`; fixed cross-package launcher component
  parsing; fixed `is_available()`, empty `get_prop()`, fabricated `"unknown"`
  `version_name`, idempotent `start_session()`, `Container:` status parsing, and
  added unconfirmed `show_full_ui()`.
- `mai-core` & `mai-package-manager`: Persisted `AppMetadata::signer_sha256`;
  enforced reviewed signer binding and fail-closed update signing continuity;
  added bounded APK reads and Android SDK/ABI compatibility checks; checked
  uninstall authorization package ID; preserved inspected metadata during sparse
  list reconciliation; reconciled registry before launch and mapped
  `OperationUnconfirmed` cleanly; fixed `VerifiedSignature::from_apk` `;;` typo;
  fixed `mai-package-service` CLI arg consumption bug; added `package-service.lock`,
  init-before-bind readiness, `SO_PEERCRED` peer UID verification, `SIGTERM` +
  15 s graceful client drain, consistent `MAI_SOCKET_PATH`, structured error
  codes, and `verify`/`show_full_ui`/`diagnostics` ops.
- `mai-security-manager/src/sandbox.rs`: Replaced fake `SandboxState::Active` /
  `libc::getpid()` stub with fail-closed `SandboxState::Unsupported`.
- Desktop integration & packaging: Added APK MIME registration (`mark-apk.xml`
  without over-broad ZIP magic), `mark-apk-installer.desktop`,
  `mark-android-apps.desktop`, `mimeapps.list`; upgraded `mark-apk-review-install`
  (`--update`, `--expected-signer`, early bundle rejection, explicit requested vs
  Android-PM-granted disclaimer); unified `mark-android-launch`, `mark-apk`, and
  `mark-compat-center` onto MAI (removed direct Waydroid/sudo/GAPPS paths,
  preserved `rc=130` cancellation); fixed invalid systemd directive
  `ConditionPathIsExecutable=` -> `ConditionFileIsExecutable=`; prevented
  `__pycache__` creation in `build-mai-package-service.sh`.

### Pass B — Full-workspace deep audit, ISO package manifest, and overlay conflict
- `mai-waydroid-adapter/src/{cli.rs,version.rs,health.rs,props.rs,runtime_orchestrator.rs}`:
  Fixed single-token `waydroid --version` parsing, health monitor property keys
  (`props::keys::{AUDIO_MODE,NETWORK_MODE,STORAGE_MODE}`), blocking writes to
  `ro.*` read-only Android properties, and `Failed -> Initializing -> Ready`
  orchestrator recovery.
- `mai-core/src/{ipc.rs,metadata.rs}`: Enforced `MAX_IPC_MESSAGE_BYTES = 4 MiB`,
  fixed timeout/channel errors and pending request cleanup; bounded
  `read_manifest` (16 MiB) and `extract_icon` (8 MiB).
- `mai-security-manager/src/{capabilities.rs,selinux.rs,lib.rs}`: Fail-closed
  capability mutations for external PIDs, `CapEff:` parsing, SELinux MLS/MCS
  preservation without fabricated labels, and `CAP_IPC_LOCK` typo fix.
- `mai-package-manager/src/{aur_backend.rs,flatpak_backend.rs}`: Arch package
  name validation, `.pkg.tar.zst` filename check, Flatpak stdout piping and
  `flatpak info` status checking.
- ISO manifests & overlay: Synced `gtksourceview5` into `os/packages/desktop.x86_64`,
  enforced manifest parity and duplicate checks in `build-desktop-iso.sh`,
  removed the redundant gitignored leftover overlay ELF at
  `os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-hardware`, and
  verified canonical `builds/artifacts/mark-hardware-x86_64-unknown-linux-gnu`.

### Pass C — Autonomous dependency recovery, real Rust 1.89.0 compilation, test & clippy fixes
- `apk-installer/src/apk.rs`: Fixed failing `test_split_apk_archive_is_rejected`
  assertion to match the expanded `"split APK/APKS/XAPK bundle input is unsupported"`
  message, added nested `.xapk` rejection coverage, and replaced `stack.get(0)`
  with `stack.first()`.
- `apk-installer/src/{lib.rs,signature.rs}`: Fixed broken rustdoc intra-doc link
  `[`apk::ApkInfo::signature`]` and removed needless `&` borrows on `to_le_bytes()`.
- `mai-security-manager/src/seccomp.rs`:
  - Fixed `profiles::strict()` inheriting `name: "minimal"` (which caused
    `SeccompManager::initialize()` to fail with `Filter 'minimal' already exists`);
    now sets `name: "strict"`.
  - Fixed `SeccompManager::remove_filter()` deleting a filter from `self.filters`
    *before* checking whether it was in use in `self.active_filters`.
  - Normalized CRLF line endings back to LF and added 3 regression unit tests
    (`initialize_registers_distinct_minimal_default_and_strict_profiles`,
    `remove_filter_preserves_filter_when_in_use`,
    `apply_filter_rejects_external_pid_fail_closed`).
- `mai-core/src/app_registry.rs`, `mai-security-manager/src/permissions.rs`,
  `mai-package-manager/src/bin/mai-package-service.rs`: Added explicit
  `.truncate(false)` on lock-file `OpenOptions` (`clippy::suspicious_open_options`);
  eliminated all 3 warnings in `mai-package-service` bin.
- `mai-package-manager/src/{waydroid_backend.rs,aur_backend.rs}` &
  `mai-waydroid-adapter/src/*.rs`: Resolved unused imports/variables and
  idiomatic clippy warnings (`if_same_then_else`, `collapsible_if`, `io::Error::other`).
- `scripts/build/build-mai-package-service.sh`: Wired repository-local
  `builds/dependencies/libseccomp` (`PKG_CONFIG_PATH`/`LD_LIBRARY_PATH`),
  repository-local `TMPDIR`/`RUSTUP_HOME`/`XDG_*`, repository-containment checks
  for env overrides, and POSIX `0700`/`AF_UNIX` probe so unit tests run
  unmodified on WSL2 9P NTFS hosts without weakening security assertions.
- `tests/test_mai_apk_review_install.py`: Removed `skipTest` branches when Rust
  1.89.0 is present and added fail-closed containment and overwrite-refusal tests
  (**36/36 tests passing, 0 skipped**).

---

## 3. Repository-local build environment & recovered resources

All recovered strictly inside `/mnt/h/LinuxOSbykrlmrk` with verified checksums/signatures
(details in [`MAI_OFFLINE_BUILD_RESOURCES.md`](MAI_OFFLINE_BUILD_RESOURCES.md)):

- `builds/toolchains/rust-1.89.0/`: **PRESENT & VERIFIED** (`rustc 1.89.0`,
  `cargo 1.89.0`, `rustfmt 1.8.0-stable`, `rustdoc 1.89.0`, `clippy 0.1.89`;
  tarball SHA-256 `c4f2796b10ee886001f0799bc40caea38746403a33c379d77878c4f4683f9b51`).
- `builds/mai-cargo-home/`: **PRESENT & VERIFIED** (266 Linux `x86_64` locked
  crates in `registry/{cache,index,src}`; `android/Cargo.lock` unchanged).
- `builds/dependencies/libseccomp/`: **PRESENT & VERIFIED** (Debian `trixie`
  `libseccomp-dev 2.6.0-2` + `libseccomp2 2.6.0-2`, SHA-256 verified against
  `InRelease`/`Packages.xz`; `pkg-config --modversion libseccomp` -> `2.6.0`).
- `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu`: **BUILT & VERIFIED**
  (`2,907,800` bytes, stripped x86-64 PIE ELF, SHA-256
  `9a191f09643769556f3c74e36e8a6791b0aa1fd6220fb5da8fc14f75bf3a0d4a`, linked only
  against `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`).
- `builds/cache/archlinux-bootstrap-2026.11.01-x86_64.tar.zst`: **RECOVERED & VERIFIED**
  (`122 MiB`, SHA-256 `655bc99849b80859173fa39338a6c910185e952173f6a1a61526cfa34ab8339c`,
  GPG good signature from `pierre@archlinux.org` key `...54449A5C`).
- `builds/artifacts/mark-hardware-x86_64-unknown-linux-gnu`: **VERIFIED** (`OK`,
  SHA-256 `5bace9952a71d87be1804293d7c89a3168f7a993f42892537411f87e9e59f75e`; no
  leftover binary in `os/arch-base/profiles/desktop/airootfs/usr/local/bin/`).

---

## 4. Verification matrix (current source revision)

| Area | Classification | Result & evidence |
|---|---|---|
| `cargo fmt --manifest-path android/Cargo.toml --all -- --check` | `BUILD` / `STATIC REVIEW` | **PASS** (exit 0). |
| `cargo check --manifest-path android/Cargo.toml --workspace --all-targets --locked --offline` | `BUILD` | **PASS** (exit 0; all 5 active crates + binaries + test targets). |
| `cargo test --manifest-path android/Cargo.toml --workspace --all-targets --locked --offline` | `UNIT TEST` / `INTEGRATION TEST` / `MOCK` | **PASS** (exit 0): **283 passed, 0 failed, 2 ignored** (285 discovered; both `#[ignore]` functions are child-process helper entrypoints executed by their parent cross-process tests — `mai-core`: 65+1, `mai-package-manager` lib: 69, `mai-package-service` bin: 13, `mai-security-manager`: 32+1, `mai-waydroid-adapter`: 41, `mark-apk-inspector` lib: 62, `mark-apk-inspect` bin: 1). |
| `cargo test --manifest-path android/Cargo.toml --workspace --doc --locked --offline` | `UNIT TEST` | **PASS** (exit 0): **8 passed, 0 failed** (1 runnable + 7 `compile_fail` security-boundary doctests in `mai_package_manager`). |
| `cargo clippy --manifest-path android/Cargo.toml --workspace --all-targets --locked --offline` | `STATIC REVIEW` / `BUILD` | **PASS** (exit 0; **0 errors**; `mai-package-service` bin has **0 warnings**; remaining 22 warnings across libs are pre-existing dead-code/API design items). |
| `bash scripts/build/build-mai-package-service.sh` | `BUILD` / `PACKAGING` | **PASS** (exit 0; built release ELF `builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu`, `sha256sum --check`: `OK`; overwrite guard exits 4 on re-run; local `--help` & `.apks` fail-closed smoke tests pass). |
| `PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s tests -p 'test_mai*.py' -v` | `UNIT TEST` / `MOCK` / `PACKAGING` | **PASS** (exit 0): **36 passed, 0 failed, 0 skipped**. |
| `bash -n` on all MAI & ISO build scripts | `STATIC REVIEW` / `PACKAGING` | **PASS** (exit 0). |
| `systemd-analyze verify --man=no .../mai-package-service.service` | `PACKAGING` | **0 unknown directives** (`ConditionFileIsExecutable=` valid; only expected NTFS `0777` tree warnings and absent `/usr/local/bin/mai-package-service` on build host). |
| `git diff --check` & `__pycache__`/`docs/M3*` check | `STATIC REVIEW` | **PASS** (exit 0; 0 bytecode files; 0 changes to `docs/M3.7`–`M3.20`; `seccomp.rs` CRLF warning eliminated). |
| Desktop ISO build (`build-base-iso.sh` / `build-desktop-iso.sh`) | `BLOCKED` | `build-base-iso.sh` exits 2 (`mkarchiso is not installed. Install archiso first.`); `build-hardware-detect.sh` exits 2 (`/usr/bin/cargo` missing on host). Full ArchISO creation requires Arch chroot + privileged `mount --bind`/`pacstrap` + ext4 `/var/tmp` outside `H:`, forbidden on this Debian host. |
| Independent `apksigner` vectors | `BLOCKED` | `apksigner` and independently signed `.apk` fixtures remain absent from the repository. |
| Live Waydroid / LXC / Android PM / Thunar / Hyprland / GPU hardware | `RUNTIME` / `HARDWARE` / `BLOCKED` | Not executed in this environment. |

---

## 5. Legacy source ownership and reference audit (8 excluded directories)

All 8 legacy directories remain **untouched on disk** outside `android/Cargo.toml`:
- **Active crates (`mai-core`, `mai-package-manager`, `mai-security-manager`, `mai-waydroid-adapter`, `apk-installer`)**: **0 references**.
- **`scripts/` and `os/arch-base/profiles/desktop/`**: **0 references**.
- **Root helper script**: untracked `run_test_per_crate.sh` (historical WSL helper) still lists the 6 excluded bridge crate names on line 4; left untouched as an unrelated root script.

| Legacy directory | Ownership | Declared MAI crate deps | Disposition |
|---|---|---|---|
| `android/mai-window-bridge` | Hyprland IPC, window manager, Wayland foreign surface & sync/control | None | Excluded; untouched |
| `android/mai-input-bridge` | Android & Wayland input translation stubs | None | Excluded; untouched |
| `android/mai-graphics-bridge` | DRM/GBM/EGL/GLES/Vulkan/virgl/dma-buf/Wayland surface stubs | `mai-window-bridge` | Excluded; untouched |
| `android/mai-audio-bridge` | Android audio stream/device/mixer, PipeWire/PulseAudio backends | None | Excluded; untouched |
| `android/mai-clipboard-bridge` | Android/Wayland clipboard sync | None | Excluded; untouched |
| `android/mai-notification-bridge` | Android listener, notification manager, Wayland notifications | None | Excluded; untouched |
| `android/mai-android-runtime` | Legacy runtime coordinator (`pause`/`resume` unimplemented) | `mai-core`, `mai-window-bridge`, `mai-graphics-bridge`, `mai-input-bridge`, `mai-audio-bridge`, `mai-android-platform` | Excluded; untouched |
| `android/mai-android-platform` | Legacy direct LXC/Binder/image/network/storage manager | None | Excluded; untouched |
