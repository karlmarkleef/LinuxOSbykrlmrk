# M4.18.9F.9 — Cargo and Toolchain Inventory

Date: 2026-12-09; updated 2026-12-10 after the approved export and verification
Status: inventory PASS; approved H:-only export PASS; offline dependency
resolution and workspace compilation PASS; no `cargo fetch` was needed.
Correction: the earlier count of 59 absent registry sources was superseded by
the verified count of 58 (`zvariant_utils 4.2.0` is present).

This document records the actual Cargo/Rust state observed for F.9. Sections
1-7 are the pre-export inventory retained as history. Section 8 records the
approved H:-only export executed on 2026-12-10 and the observed build results.

## 1. Constraints in force

- All Cargo/Rust data must remain on `H:`.
- `C:\Users\Admin\.rustup` (and any other `C:` toolchain or Cargo home) must not
  be read, used, modified, or deleted.
- No automatic toolchain or dependency download.
- A single consolidated approval request is required for any provisioning.
- No WSL/VM/container/kernel/ISO/disk modification.

## 2. H: inventory (complete scan)

The following locations were checked:

- `H:\.cargo`
- `H:\Cargo`
- `H:\rustup`
- `H:\LinuxOSbykrlmrk\.cargo`
- `H:\LinuxOSbykrlmrk\android\.cargo`
- `H:\LinuxOSbykrlmrk\vendor`
- targeted `cargo.exe` / `rustc.exe` searches on `H:`
- a full recursive `H:` scan of `H:\LinuxOSbykrlmrk` and the other top-level
  `H:` roots for `cargo.exe`, `rustc.exe`, `rustup.exe`, `rustfmt.exe`, and
  `clippy-driver.exe` (completed 2026-12-10)

Result:

- No H:-resident Cargo home, registry index, registry source cache, or crate
  archive directory was found in those locations.
- The full `H:` scan found exactly nine Rust executables, all inside the
  pre-existing untracked `aosp-minimal\prebuilts\rust\windows-x86\` tree:

| Path | Version / identity | Size | SHA-256 |
|---|---|---|---|
| `1.72.1\bin\rustc.exe` | `1.72.1-dev (d5c2e9c34)`, Android Rust Toolchain | 124,416 | `3315E403D45B62261FA74806235BBFB99E9F5D6004D90E500737516653FCD12C` |
| `1.72.1\bin\cargo.exe` | `1.72.1-dev` | 28,809,728 | `E6D0AE08D292370B224E09D3ECFE520481F879FC7F01912BF734448D00589A43` |
| `1.73.0\bin\rustc.exe` | `1.73.0-dev (cc66ad468)`, Android Rust Toolchain | 124,416 | `75111CC5994C0409C9F6A493F61BC4CE4DD60299EEC664C0A0444A3FED4364D7` |
| `1.73.0\bin\cargo.exe` | `1.73.0-dev` | 30,263,296 | `51D7FB0EEF882C70AE502AE19F0C1F31CBE9FBDF29DB2ED02B1CE961C6EF7F43` |
| `stable\rustfmt.exe`, `stable\rust-analyzer.exe` | zero-byte placeholders | 0 | n/a |

  The remaining three executables are `clippy-driver.exe` and `rustfmt.exe` in
  the same two version directories. `rustc -vV` reports
  `host: x86_64-pc-windows-gnu` and `release: 1.73.0-dev`.

- These prebuilts **cannot build this workspace**. Every `android/` crate uses
  `edition = "2024"`, which requires Cargo/Rust 1.85 or newer; 1.73.0-dev
  rejects it. They are also AOSP development snapshots targeting
  `x86_64-pc-windows-gnu` (needing a MinGW linker), not the pinned 1.89.0
  Linux toolchain. They are pre-existing user data under untracked
  `aosp-minimal/` and were only version-probed read-only; nothing there was
  modified.
- No `rustup.exe` exists anywhere on `H:`.
- The repository pins Rust 1.89.0 in `H:\LinuxOSbykrlmrk\rust-toolchain.toml`
  with `rustfmt`, `clippy`, and `x86_64-unknown-linux-gnu`.
- No Cargo registry, sparse index, git index, vendored crate tree, or
  `.cargo/config.toml` source replacement for the Android workspace was found
  on `H:`. The `registry/` and `vendor/` directories that a recursive name
  search matches under `aosp-minimal/` are AOSP/Mesa source directories, not
  Cargo registry data.

Existing build artifacts under `android\target` are not proof of a usable
toolchain: `android\target\.rustc_info.json` records a prior prohibited
`C:`-resident rustup toolchain. Those artifacts were not reused as evidence and
were not deleted.

## 3. WSL inventory (read-only)

Distribution: `MarkLinuxBuildTools` (WSL2, running at inventory time).

Observed with read-only commands:

| Item | Observed value |
|---|---|
| `rustc --version` | `rustc 1.89.0 (29483883e 2025-08-04)` |
| `cargo --version` | `cargo 1.89.0 (c24e10642 2025-06-23)` |
| `/root/.cargo` | 1.2 GiB |
| `/root/.cargo/registry` | 1.2 GiB |
| `/root/.cargo/registry/cache` | 151 MiB |
| `/root/.cargo/registry/src` | 950 MiB |
| `/root/.cargo/registry/index` | 38 MiB |
| `/root/.rustup` | 2.8 GiB |
| `1.89.0-x86_64-unknown-linux-gnu` toolchain | 1.3 GiB |
| `stable-x86_64-unknown-linux-gnu` toolchain | 1.5 GiB |
| `ipnet-2.12.3` source | present at `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/ipnet-2.12.3` |

The active compiler matches the repository pin. The presence of `ipnet 2.12.3`
source resolves the specific F.8 blocker, but only inside WSL, not on `H:`.

No WSL distribution, package, registry, or file was modified. The checks used
`du`, `ls`, `rustc --version`, `cargo --version`, and two read-only shell
scripts.

## 4. Locked dependency inventory

From `H:\LinuxOSbykrlmrk\android\Cargo.lock`:

| Metric | Value |
|---|---|
| Total packages | 526 |
| Registry packages | 514 |
| Workspace/local packages | 12 |
| File size | 132,610 bytes |
| SHA-256 | `06BCDC224B8359D4C5383C3786657CDF07C99FEEF1F76E769F8C0042EA1E526E` |

Workspace/local entries: `mai-android-platform`, `mai-android-runtime`,
`mai-audio-bridge`, `mai-clipboard-bridge`, `mai-core`, `mai-graphics-bridge`,
`mai-input-bridge`, `mai-notification-bridge`, `mai-package-manager`,
`mai-security-manager`, `mai-window-bridge`, `mark-apk-inspector`.

The 514 registry entries were written to
`C:\Users\Admin\AppData\Local\Temp\opencode\android-registry-packages.txt` for
coverage checking.

## 5. WSL registry coverage result

Script: `C:\Users\Admin\AppData\Local\Temp\opencode\check-registry.sh`
(reads `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`).

Result: **456 of 514** registry sources present; **58 absent**. The earlier
count of 59 was superseded on 2026-12-10 when `zvariant_utils 4.2.0` was found
present. Both totals were measured against the same `Cargo.lock`
(SHA-256 `06BCDC…526E`).

Script: `C:\Users\Admin\AppData\Local\Temp\opencode\check-registry-cache.sh`
(checks both source directories and `.crate` archives).

Result: all **58 absent sources also lack a `.crate` archive**. There is no
archive-only set to extract.

### 5.1 The 58 absent crates (verified 2026-12-10)

```
arrayref 0.3.9
arrayvec 0.5.2
async-process 2.6.0
async-recursion 1.2.0
async-signal 0.2.15
blake2b_simd 0.5.11
cesu8 1.1.0
combine 4.6.9
core-foundation 0.9.4
core-foundation 0.10.1
coreaudio-rs 0.11.3
coreaudio-sys 0.2.18
fs2 0.4.3
getrandom 0.1.16
hermit-abi 0.1.19
jni 0.21.1
jni-sys 0.3.1
jni-sys 0.4.1
jni-sys-macros 0.4.1
kernel32-sys 0.2.2
mach2 0.4.3
ndk 0.8.0
ndk-context 0.1.1
ndk-sys 0.5.0+25.2.9519653
num_enum 0.7.6
num_enum_derive 0.7.6
oboe 0.6.1
oboe-sys 0.6.1
redox_syscall 0.1.57
redox_users 0.3.5
rust-argon2 0.8.3
schannel 0.1.30
security-framework 3.7.0
security-framework-sys 2.17.0
system-configuration 0.7.0
system-configuration-sys 0.6.0
wasi 0.9.0+wasi-snapshot-preview1
wasm-streams 0.4.2
web-sys 0.3.107
web-time 1.1.0
winapi 0.2.8
winapi-build 0.1.1
windows 0.54.0
windows_aarch64_gnullvm 0.42.2
windows_aarch64_msvc 0.42.2
windows_i686_gnu 0.42.2
windows_i686_msvc 0.42.2
windows_x86_64_gnu 0.42.2
windows_x86_64_gnullvm 0.42.2
windows_x86_64_msvc 0.42.2
windows-core 0.54.0
windows-link 0.101.0
windows-registry 0.6.1
windows-result 0.1.2
windows-sys 0.52.0
windows-sys 0.101.0
windows-sys 0.45.0
windows-targets 0.42.2
```

### 5.2 Target relevance (pre-build assessment, confirmed 2026-12-10)

The build target is `x86_64-unknown-linux-gnu`. Most absent crates are
target-gated to other platforms and should not be compiled for that target:
`windows*`, `winapi*`, `kernel32-sys`, `schannel`, `core-foundation*`,
`security-framework*`, `system-configuration*`, `mach2`, `coreaudio*`,
`redox*`, `hermit-abi`, `wasi`, `wasm-streams`, `web-sys`, `web-time`.

Crates that may be required on Linux and are currently unavailable anywhere:

- `async-process`
- `async-signal`
- `async-recursion`
- `fs2`
- `rust-argon2`
- `blake2b_simd` (and possibly its `arrayref`/`arrayvec 0.5.2` deps)
- `num_enum`
- `num_enum_derive`
- `zvariant_utils`

`jni`, `jni-sys`, `jni-sys-macros`, `ndk*`, `oboe*`, `cesu8`, and `combine`
appear Android-specific; whether any is feature-enabled for the Linux build was
**unknown until the build was attempted**. This was explicitly a hypothesis, not
a result.

**Verified outcome (2026-12-10):** none of the 58 absent sources was needed for
`x86_64-unknown-linux-gnu`. `cargo check --workspace --locked --offline` and
`cargo test --workspace --locked --offline` both resolved and compiled the
workspace with `CARGO_NET_OFFLINE=true`, with no fetch and no `.crate` download.
The target-gating readings above (zbus 4.4.0, memmap 0.5.2, cpal 0.15.3,
redox-only chain) were therefore sufficient. All 54 unique missing names were
already present in the sparse index (`NOT_INDEXED=0`).

## 6. Recovery plan (historical; Option A was approved and executed 2026-12-10)

Option A was approved with the exact user phrase `APPROVE H-ONLY EXPORT` and
executed with `cp -a` (no intermediate archive), as recorded in §8. The tar-based
commands below are retained as the original plan; they were **not** used.

### Option A — read-only export of the existing WSL toolchain/registry to H: (preferred, no download)

Source (read-only): `/root/.cargo` and
`/root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu` in
`MarkLinuxBuildTools`.

Destination: `H:\MarkLinuxRust\` (new directory outside the repository).

Consolidated approval request:

| Item | Value |
|---|---|
| Package | Existing WSL Rust toolchain + Cargo registry snapshot |
| Version | rustc/cargo 1.89.0 (`29483883e` / `c24e10642`) |
| Uncompressed size | ~2.5 GiB (Cargo home 1.2 GiB + toolchain 1.3 GiB) |
| Encoded size | unknown until created; plan for ~0.8–1.5 GiB plus extraction headroom |
| Destination | `H:\MarkLinuxRust\cargo-home`, `H:\MarkLinuxRust\toolchain` |
| Free-space recommendation | at least 5 GiB on `H:` |
| Network | none |

Commands (read WSL; write only `H:`):

```powershell
New-Item -ItemType Directory -Force -Path 'H:\MarkLinuxRust\cargo-home','H:\MarkLinuxRust\toolchain' | Out-Null

wsl.exe -d MarkLinuxBuildTools -- bash -c "tar -C /root/.cargo -cf - . | gzip -1 > /mnt/h/MarkLinuxRust/cargo-home.tar.gz"
wsl.exe -d MarkLinuxBuildTools -- bash -c "tar -C /root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu -cf - . | gzip -1 > /mnt/h/MarkLinuxRust/toolchain-1.89.0.tar.gz"

tar.exe -xzf 'H:\MarkLinuxRust\cargo-home.tar.gz' -C 'H:\MarkLinuxRust\cargo-home'
tar.exe -xzf 'H:\MarkLinuxRust\toolchain-1.89.0.tar.gz' -C 'H:\MarkLinuxRust\toolchain'
```

Post-provision verification (no project build yet):

```powershell
wsl.exe -d MarkLinuxBuildTools -- bash -c "export PATH=/mnt/h/MarkLinuxRust/toolchain/bin:`$PATH; rustc --version; cargo --version; command -v rustfmt; command -v clippy-driver"
```

If `rustfmt` or `clippy-driver` is absent, the `rust-toolchain.toml` component
requirement is not satisfied by the snapshot and must be reported, not
silently skipped.

### Option B — approved H:-only download (fallback)

Only if Option A is rejected or incomplete:

```powershell
$env:RUSTUP_HOME = 'H:\MarkLinuxRust\rustup-home'
$env:CARGO_HOME = 'H:\MarkLinuxRust\cargo-home'
rustup toolchain install 1.89.0 --profile minimal --component rustfmt --component clippy --target x86_64-unknown-linux-gnu
```

This requires a rustup executable that itself is not on `C:`. The known WSL
rustup is not on `H:`; therefore Option B additionally requires an approved
`rustup-init` download into `H:\MarkLinuxRust\`. Estimated download: < 250 MiB
for the toolchain and components; exact size unverified.

### Conditional dependency fetch

After Option A extraction, run the offline check first. Do **not** fetch if it
succeeds. If it fails because Linux-target crates from §5.2 are missing, the
same approval may cover one bounded fetch into `H:`:

```powershell
wsl.exe -d MarkLinuxBuildTools -- bash -c "export CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home PATH=/mnt/h/MarkLinuxRust/toolchain/bin:`$PATH; cd /mnt/h/LinuxOSbykrlmrk/android; cargo fetch --locked"
```

Estimated download: under 200 MiB (the missing set is mostly small crates);
exact size to be recorded before and after. Download destination:
`H:\MarkLinuxRust\cargo-home\registry`.

### Planned build commands after provisioning

```powershell
wsl.exe -d MarkLinuxBuildTools -- bash -c "export CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home; export PATH=/mnt/h/MarkLinuxRust/toolchain/bin:`$PATH; export CARGO_TARGET_DIR=/mnt/h/LinuxOSbykrlmrk/android/target/f9-verify; cd /mnt/h/LinuxOSbykrlmrk/android; cargo check --workspace --locked --offline"
wsl.exe -d MarkLinuxBuildTools -- bash -c "export CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home; export PATH=/mnt/h/MarkLinuxRust/toolchain/bin:`$PATH; export CARGO_TARGET_DIR=/mnt/h/LinuxOSbykrlmrk/android/target/f9-verify; cd /mnt/h/LinuxOSbykrlmrk/android; cargo test --workspace --locked --offline"
wsl.exe -d MarkLinuxBuildTools -- bash -c "export CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home; export PATH=/mnt/h/MarkLinuxRust/toolchain/bin:`$PATH; cd /mnt/h/LinuxOSbykrlmrk/android; cargo fmt --all -- --check"
wsl.exe -d MarkLinuxBuildTools -- bash -c "export CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home; export PATH=/mnt/h/MarkLinuxRust/toolchain/bin:`$PATH; export CARGO_TARGET_DIR=/mnt/h/LinuxOSbykrlmrk/android/target/f9-verify; cd /mnt/h/LinuxOSbykrlmrk/android; cargo clippy --workspace --locked --offline -- -D warnings"
```

`CARGO_TARGET_DIR` under `android\target\f9-verify` is new output on `H:`; no
existing artifact is overwritten. `android/target` remains otherwise untouched.

## 7. What this inventory does not prove

- It does not prove the project compiles or that any test passes.
- It did not prove the 58 absent crates were unnecessary; §8 proved that by
  executing the offline build and test gates.
- It does not prove the WSL registry index is consistent enough for offline
  resolution; the offline check must confirm it.
- It does not authorize the export, the fetch, or any command in §6.

## 8. Approved H:-only export and observed build results (2026-12-10)

Authorization: the user replied with the exact phrase `APPROVE H-ONLY EXPORT`.
No `cargo fetch`, toolchain download, system package installation, WSL
configuration change, or C: access occurred.

### 8.1 Export executed

Source (read-only): `/root/.cargo` and
`/root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu` in WSL
`MarkLinuxBuildTools`.

Destination: `H:\MarkLinuxRust\cargo-home`, `H:\MarkLinuxRust\toolchain`,
`H:\MarkLinuxRust\tmp`.

Commands and exit codes:

| Command | Exit |
|---|---|
| `mkdir -p /mnt/h/MarkLinuxRust/cargo-home /mnt/h/MarkLinuxRust/toolchain /mnt/h/MarkLinuxRust/tmp` | 0 |
| `cp -a /root/.cargo/registry /root/.cargo/git /root/.cargo/env /root/.cargo/.global-cache /root/.cargo/.package-cache /root/.cargo/.package-cache-mutate /mnt/h/MarkLinuxRust/cargo-home/` | 0 |
| `cp -a /root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu/. /mnt/h/MarkLinuxRust/toolchain/` | 0 |

`/root/.cargo/bin` was excluded: it contains only 13 rustup proxy symlinks and
is not needed when invoking the toolchain binaries directly.

### 8.2 Observed sizes and counts

| Item | Source | H: destination |
|---|---|---|
| Cargo-home subset | 1,047,224,183 bytes (registry 1,047,051,222 + git 629 + env 300 + `.global-cache` 172,032) | 1,047,224,360 bytes (`du -sb`; +177 bytes of directory metadata) |
| Toolchain | 1,204,302,937 bytes | 1,204,302,937 bytes (exact) |
| Registry source dirs | 827 | 827 |
| Registry `.crate` archives | 827 | 827 |
| Sparse-index files | 565 | 565 |
| Total export | ~2,251,527,120 bytes (~2.10 GiB) | matches within directory-metadata bytes |

### 8.3 Toolchain identity executed from H:

| Binary | Version | SHA-256 (source = destination) |
|---|---|---|
| `rustc` | `1.89.0 (29483883e 2025-08-04)` | `c6ac0142c05a60b0f6c15e1a118bd5ac3bd04924cd6dc0c328f501c5f86e4142` |
| `cargo` | `1.89.0 (c24e10642 2025-06-23)` | `5b32bd53b8a08d8e206daed51f3fce40cdc0729038ff96bd0ca845596a2c1019` |
| `rustfmt` | `1.8.0-stable (29483883ee 2025-08-04)` | `69033230f42a74762b84428db8051b51a1713e5675cbbd067533846f762c99e0` |
| `clippy-driver` | `0.1.89 (29483883ee 2025-08-04)` | `034f75d26840ee2d8e0b148e2bd3ec2b1b89218999002a8d344c1501e8d12405` |
| `cargo-clippy` | 1.89.0 | `7f05d03e56e5cff6a15cfab8952079c0b6f4843453e03bfd2518e26e96ce9605` |
| `cargo-fmt` | 1.89.0 | `2fe226770fd02c0caf41982aeb3a3f16a858f02248e79b821b02a7a128c454da` |

All six hashes match the WSL source byte-for-byte, and every binary executes
from `/mnt/h/MarkLinuxRust/toolchain/bin`.

### 8.4 Observed build results

Environment: `CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home`,
`RUSTC`/`RUSTDOC` pinned to the H: toolchain, `CARGO_TARGET_DIR` under
`android\target\f9-verify`, `CARGO_NET_OFFLINE=true`.

| Gate | Result |
|---|---|
| Offline dependency resolution | PASS — no missing crate; 58 absent sources were not required |
| `cargo check --workspace --locked --offline` | PASS, exit 0 |
| `cargo test --workspace --locked --offline` | PASS, exit 0: 245 passed, 0 failed, 0 ignored (16 test binaries; 12 doc-test suites with 0 tests) |
| `cargo fmt --all -- --check` | PASS, exit 0 |
| `cargo clippy --workspace --locked --offline -- -D warnings` | FAIL, exit 101: 330 denied warnings/lints in 9 crates before dependency-order abort; pre-existing lint debt, graphics crate not reached |
| `Cargo.lock` after all gates | unchanged, SHA-256 `06BCDC224B8359D4C5383C3786657CDF07C99FEEF1F76E769F8C0042EA1E526E` |

### 8.5 Environment shims used (H:-only, no download)

- `libseccomp`: the runtime `libseccomp.so.2.6.0` exists but the dev-only
  `libseccomp.so` linker name does not. With user approval, the existing runtime
  file was copied to `H:\MarkLinuxRust\system-libs\libseccomp.so`
  (182,560 bytes, SHA-256 `c851a2378b4ef3a42ada5f8ff1604ad38f6bbcafa2aeea3f6680160d628c2f27`)
  and `LIBSECCOMP_LIB_PATH` was set to that directory. No system package was
  installed and no system file was modified.
- `TMPDIR`: the first test run placed temporary Unix sockets on 9p/DrvFs,
  where `bind` returns `EOPNOTSUPP`; the six graphics listener tests failed for
  that environmental reason. The gate was rerun with `TMPDIR=/tmp` (WSL-local,
  ephemeral). Build artifacts remained on H:.
- `libpulse`: the dev package is absent, but
  `pulse-simple`/`libpulse-simple-sys` linked successfully through the crates'
  documented runtime fallback; no shim was required.

### 8.6 Rollback

Delete only the newly created `H:\MarkLinuxRust` tree and
`H:\LinuxOSbykrlmrk\android\target\f9-verify`. No WSL, repository tracked file,
`Cargo.lock`, `.gitignore`, or historical document was changed by the export.
