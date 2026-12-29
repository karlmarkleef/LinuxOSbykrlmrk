# M4.18.9F.9 — Verification Log

Date: 2026-12-09
Milestone: M4.18.9F.9 — source defects, Package Manager ↔ Registry
transactions, Android graphics path, audit, documentation.

This log records **only what was actually executed**. Authored tests are not
PASS until they compile and run.

Environment:

- Host: Windows 11, PowerShell.
- Repository: `H:\LinuxOSbykrlmrk`, branch `main`.
- WSL distribution used read-only for inventory: `MarkLinuxBuildTools`.
- No usable H:-resident Rust toolchain or Cargo registry for this workspace;
  the only H: Rust binaries are incompatible AOSP prebuilts (see §2).
- `C:\Users\Admin\.rustup` was not read, used, or modified.

## 1. Baseline repository state — PASS

Commands:

```powershell
git -C H:\LinuxOSbykrlmrk rev-parse HEAD
git -C H:\LinuxOSbykrlmrk branch --show-current
git -C H:\LinuxOSbykrlmrk status --porcelain
git -C H:\LinuxOSbykrlmrk diff --check
```

Observed:

| Item | Value |
|---|---|
| HEAD | `9718e29918c74126348dea7b0d939dce3a088e07` |
| Branch | `main` |
| Status entries | 185 |
| Modified tracked files | 40 |
| Untracked files | 144 |
| `git diff --check` exit code | 0 |

`git diff --check` emitted only LF→CRLF working-copy warnings; no whitespace
errors. No commit, push, reset, clean, or checkout was performed. The dirty
worktree was preserved.

## 2. Cargo/toolchain inventory — PASS (read-only)

Full evidence and the consolidated provisioning request:
`CARGO_INVENTORY.md`.

Summary:

| Item | Result |
|---|---|
| H:-resident Cargo home / registry | not found |
| H:-resident Rust executables | only AOSP prebuilts 1.72.1-dev / 1.73.0-dev, unusable (below) |
| H:-resident `rustup.exe` | not found |
| WSL `MarkLinuxBuildTools` rustc | 1.89.0 (`29483883e`) |
| WSL `MarkLinuxBuildTools` cargo | 1.89.0 (`c24e10642`) |
| WSL `/root/.cargo` | 1.2 GiB |
| WSL 1.89.0 toolchain | 1.3 GiB |
| WSL `rustfmt` binary | present |
| WSL `cargo-clippy` / `clippy-driver` | present |
| H: free space | 78,850,723,840 bytes (~78.8 GB) |
| `H:\MarkLinuxRust` | does not exist |

Relevant command output:

```text
cargo
cargo-clippy
cargo-fmt
clippy-driver
rustc
rustdoc
rustfmt
...
rustfmt-present
cargo-clippy-present
clippy-driver-present
```

No WSL distribution, package, file, or registry entry was modified.

### 2.1 Full H: executable scan — completed

A recursive scan of `H:\LinuxOSbykrlmrk` and every other top-level `H:` root
found exactly nine Rust executables, all in the pre-existing untracked
`aosp-minimal\prebuilts\rust\windows-x86\` tree:

| Binary | Reported version |
|---|---|
| `1.72.1\bin\rustc.exe` | `rustc 1.72.1-dev (d5c2e9c34) (Android Rust Toolchain ...)` |
| `1.72.1\bin\cargo.exe` | `cargo 1.72.1-dev` |
| `1.73.0\bin\rustc.exe` | `rustc 1.73.0-dev (cc66ad468) (Android Rust Toolchain ...)` |
| `1.73.0\bin\cargo.exe` | `cargo 1.73.0-dev` |
| `1.73.0\bin\rustfmt.exe`, `clippy-driver.exe` | 1.73.0-dev |
| `stable\rustfmt.exe`, `stable\rust-analyzer.exe` | zero-byte placeholders |

`rustc -vV` reports `host: x86_64-pc-windows-gnu`, `release: 1.73.0-dev`.
Every `android/` crate is `edition = "2024"`, which requires 1.85+; these
prebuilts reject the workspace before type checking. They were probed with
`--version` / `-vV` only and were not modified. SHA-256 and sizes are recorded
in `CARGO_INVENTORY.md` §2. No Cargo registry, index, vendor tree, or
`.cargo/config.toml` for the Android workspace exists on `H:`.

## 3. Locked dependency coverage — PASS (read-only)

From `android/Cargo.lock`:

| Metric | Value |
|---|---|
| Total packages | 526 |
| Registry packages | 514 |
| Workspace/local packages | 12 |
| Size | 132,610 bytes |
| SHA-256 | `06BCDC224B8359D4C5383C3786657CDF07C99FEEF1F76E769F8C0042EA1E526E` |
| WSL sources present | 456 / 514 |
| Sources absent (and without `.crate` archive) | 58 |

The 58 absent crates are listed in `CARGO_INVENTORY.md` §5.1. (An earlier count
of 59 was superseded on 2026-12-10: `zvariant_utils 4.2.0` is present.)
Whether any is required for `x86_64-unknown-linux-gnu` was a hypothesis until
the build ran; §10 records that none was required.

## 4. Build, test, format, lint — NOT RUN at the time (superseded 2026-12-10; see §10)

> Historical section. The approved export and the executed gates are recorded in
> §10. The statements below describe the pre-export state only.

No usable H:-resident Rust toolchain exists. Exporting the WSL toolchain to
`H:` was not approved during this milestone and was not executed.

| Command | Status | Reason |
|---|---|---|
| `cargo check --workspace --locked` | NOT RUN | no H: toolchain/registry |
| `cargo test --workspace --locked` | NOT RUN | no H: toolchain/registry |
| `cargo fmt --all -- --check` | NOT RUN | no H: toolchain |
| `cargo clippy --workspace --locked -- -D warnings` | NOT RUN | no H: toolchain/registry |

Direct formatter check that did not need Cargo:

| Command | Result |
|---|---|
| WSL rustfmt 1.8.0-stable (29483883ee) `--check --edition 2024 --config skip_children=true` on the six changed files | PASS after in-place formatting (exit 0 for all six) |

Files checked: `transaction.rs`, `apk_installer.rs`, `types.rs`,
`mai-package-manager/src/lib.rs`, `app_registry.rs`, `mai-core/src/lib.rs`.

This proves the files parse as Rust 2024 and are formatted by the pinned
formatter. It does **not** prove type checking, borrow checking, trait
resolution, `Send` bounds, linkage, or test execution. `cargo fmt --all --
--check` over the whole workspace was NOT RUN.

Consequences:

- No compile error or warning was observed or cleared by a compiler.
- All authored tests are **NOT RUN**, not PASS.
- Static review cannot substitute for compilation.

The exact commands prepared for a future approved run are in
`CARGO_INVENTORY.md` §6. They write new output only under
`android\target\f9-verify` and the new `H:\MarkLinuxRust` tree.

## 5. Source implementation — authored (execution recorded in §10)

Implemented or changed in the working tree:

| File | Change |
|---|---|
| `android/mai-package-manager/src/transaction.rs` | new transaction coordinator, journal, recovery, fault-injection tests |
| `android/mai-package-manager/src/apk_installer.rs` | container precheck, digest-checked install, version queries, parser tests |
| `android/mai-package-manager/src/types.rs` | `SignatureVerification`, policy-related types |
| `android/mai-package-manager/src/lib.rs` | fail-closed high-level placeholders; dead unimplemented helpers and unused imports removed |
| `android/mai-core/src/app_registry.rs` | `apk_path`, atomic save, commit/restore/mark helpers, rollback on save failure, guards |

Authored test attributes (counted by static scan, **not executed**):

| File | `#[test]` / `#[tokio::test]` attributes |
|---|---|
| `transaction.rs` | 23 |
| `apk_installer.rs` | 17 |
| `app_registry.rs` | 15 |

## 6. Static checks — PASS (limited scope)

These are static inspections, not runtime verification.

| Check | Result |
|---|---|
| `xdg_toplevel` / `XdgToplevel` / `xdg_surface` / `create_xdg` under `android/` | no matches |
| MAIB protocol header size | 48 bytes, version 1, exactly one fd |
| Multi-plane export in `fd_extractor.cpp` | warns and sends primary plane only |
| App-connected producer in repository | not found |
| `#![forbid(unsafe_code)]` in graphics bridge | not claimed; `unsafe` used for `sendmsg`/`recvmsg`/libc |

Detailed graphics evidence: `GRAPHICS_PRODUCER_CONTRACT.md`.

## 7. Independent audit — see `INDEPENDENT_AUDIT.md`

- First read-only audit: completed; findings fixed in the working tree.
- Second read-only audit (fresh context): results recorded in
  `INDEPENDENT_AUDIT.md`.
- xKCode audit: **NOT RUN** — unavailable in this environment. No xKCode result
  is claimed.

## 8. Per-subsystem status (pre-export; final status in §10)

| Subsystem | Status | Evidence |
|---|---|---|
| Git baseline / worktree preservation | PASS | §1 |
| Cargo/toolchain inventory | PASS | §2, `CARGO_INVENTORY.md` |
| Dependency lock analysis | PASS | §3 |
| PM↔Registry transaction source | PARTIAL | authored, not compiled |
| APK installer source | PARTIAL | authored, not compiled |
| Registry persistence source | PARTIAL | authored, not compiled |
| Rustfmt parse/format (changed files) | PASS | direct WSL rustfmt `--check`, exit 0 |
| Signature verification | BLOCKED | no verifier backend; default policy fails closed |
| Android graphics path | BLOCKED | contract only; no app-connected producer, no fence, no `xdg_toplevel` |
| Build / test / fmt / clippy | NOT RUN | no H: toolchain |
| Runtime / VM / ISO / LXC / BinderFS / AOSP / kernel / disk | NOT RUN | out of authorized scope; A1.0 NOT APPROVED |
| Independent audit | PARTIAL | subagent passes only; xKCode NOT RUN |

## 9. What is still required before claiming F.9 closure (updated 2026-12-10)

> Steps 1–3 are complete; see §10. Remaining: the Clippy decision and a fresh
> independent audit.

1. ~~Approve and execute the H:-only toolchain export.~~ DONE (approved and
   executed 2026-12-10).
2. ~~Run `cargo check`, `cargo test`, `cargo fmt --check`, `cargo clippy`.~~ DONE:
   check/test/fmt PASS; clippy FAIL with pre-existing lint debt.
3. ~~Fix every compiler/test failure that appears; do not weaken tests.~~ DONE
   (three source fixes; no test weakened).
4. Decide whether to authorize workspace-wide Clippy cleanup.
5. Re-run the audit against the compiled state.
6. Only then reassess whether F.9 can move from PARTIAL to PASS.

Runtime graphics and Android container validation remain separately
authorized work and are not part of this verification log.

## 10. Executed verification — 2026-12-10

This section supersedes §§4–5 and §8. Everything below was executed, not
inferred.

### 10.1 Authorization and export

- Authorization: exact user message `APPROVE H-ONLY EXPORT`.
- Source (read-only): `/root/.cargo` and
  `/root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu` in WSL
  `MarkLinuxBuildTools`.
- Destination: `H:\MarkLinuxRust\` (`cargo-home`, `toolchain`, `tmp`,
  `system-libs`).
- Method: direct `cp -a`; `/root/.cargo/bin` excluded (rustup proxy symlinks
  only).

| Command | Exit |
|---|---|
| `mkdir -p /mnt/h/MarkLinuxRust/cargo-home /mnt/h/MarkLinuxRust/toolchain /mnt/h/MarkLinuxRust/tmp` | 0 |
| `cp -a /root/.cargo/registry /root/.cargo/git /root/.cargo/env /root/.cargo/.global-cache /root/.cargo/.package-cache /root/.cargo/.package-cache-mutate /mnt/h/MarkLinuxRust/cargo-home/` | 0 |
| `cp -a /root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu/. /mnt/h/MarkLinuxRust/toolchain/` | 0 |

Observed destination sizes/counts: cargo-home 1,047,224,360 bytes (source
subset 1,047,224,183; +177 bytes of directory metadata); toolchain
1,204,302,937 bytes (exact); 827 source directories; 827 `.crate` archives; 565
sparse-index files. All six toolchain binaries were executed from H: and their
SHA-256 values matched the WSL source byte-for-byte (table in
`CARGO_INVENTORY.md` §8.3).

### 10.2 Environment

```text
CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home
RUSTC=/mnt/h/MarkLinuxRust/toolchain/bin/rustc
RUSTDOC=/mnt/h/MarkLinuxRust/toolchain/bin/rustdoc
CARGO_TARGET_DIR=/mnt/h/LinuxOSbykrlmrk/android/target/f9-verify
TMPDIR=/tmp                     # test rerun only; see §10.4
CARGO_NET_OFFLINE=true
LIBSECCOMP_LIB_PATH=/mnt/h/MarkLinuxRust/system-libs
PATH=/mnt/h/MarkLinuxRust/toolchain/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
```

No `cargo fetch` was executed and no dependency or toolchain was downloaded.
No C: toolchain was read or used.

### 10.3 Gate 1 — `cargo check --workspace --locked --offline`

- First run: exit 101, one compile error at
  `apk-installer/src/apk.rs:125` (`usize` compared with `u16::MAX`). No
  dependency-resolution error.
- Fix: `entries == u16::MAX as usize` (semantics unchanged).
- Second run: **exit 0**, "Finished `dev` profile ... in 8m 29s". PASS.
- Final re-run after all fixes: **exit 0**. PASS.

Classification: dependency resolution PASS; compile error found and fixed.

### 10.4 Gate 2 — `cargo test --workspace --locked --offline`

| Run | Exit | Result |
|---|---|---|
| 1 | 101 | link failure `ld: cannot find -lseccomp`; no test binary ran |
| 2 (local seccomp shim) | 101 | 6 `mai-graphics-bridge` listener tests failed at `bind` with `EOPNOTSUPP` (Unix socket on 9p/DrvFs); all others passed |
| 3 (`TMPDIR=/tmp`) | 101 | 1 real failure: `permissions::tests::initialize_policies_follow_is_dangerous` |
| targeted fix check | 0 | `mai-security-manager` 4/4 passed |
| 4 (final) | **0** | **245 passed, 0 failed, 0 ignored** |

The six listener failures were environmental: the test binds a
`SOCK_SEQPACKET` Unix socket under `std::env::temp_dir()`, and H: is 9p/DrvFs,
where socket-file creation returns `EOPNOTSUPP`. No graphics source was changed;
the rerun used WSL-local ephemeral `/tmp`, while build artifacts stayed on H:.

The permissions failure was real: `Permission::ReadMediaImages` was not in
`is_dangerous()`, and five non-dangerous Mark permissions had no default-granted
policy. Fixed in source (see §10.7); no test assertion was changed.

### 10.5 Gate 3 — `cargo fmt --all -- --check`

- First run: exit 1; diffs confined to
  `mai-core/src/app_lifecycle.rs` (import ordering, one blank line, method-chain
  wrapping).
- `cargo fmt --all` applied; diff was style-only.
- Re-check and final re-check: **exit 0**, empty output. PASS.

### 10.6 Gate 4 — `cargo clippy --workspace --locked --offline -- -D warnings`

**FAIL, exit 101.** 330 denied warnings/lints across 9 crates before
dependency-order abort:

| Crate | Denied items |
|---|---|
| `mai-android-platform` | 103 |
| `mai-core` | 64 |
| `mai-window-bridge` | 48 |
| `mai-audio-bridge` | 38 |
| `mai-security-manager` | 23 |
| `mai-notification-bridge` | 22 |
| `mai-clipboard-bridge` | 17 |
| `mai-input-bridge` | 10 |
| `mark-apk-inspector` | 5 |

Dominant categories: unused imports/variables, never-read fields,
`derivable_impls` (19), `collapsible_if` (19), `ptr_arg` (8). These are
pre-existing, workspace-wide, and outside the permitted F.9 fix scope.
`mai-graphics-bridge` was not reached because `mai-core` failed first; its own
78 rustc warnings guarantee the gate cannot pass while graphics source is
off-limits. This result is reported as FAIL, not waived.

### 10.7 Source changes made during verification

| File | Change | Reason |
|---|---|---|
| `android/apk-installer/src/apk.rs` | `entries == u16::MAX` → `entries == u16::MAX as usize` | E0308 compile error; already `usize`; ZIP64 sentinel semantics unchanged |
| `android/mai-core/src/app_lifecycle.rs` | rustfmt only | formatting gate; no semantic change |
| `android/mai-security-manager/src/permissions.rs` | `ReadMediaImages/Video/Audio` added to `is_dangerous()`; `AudioPlayback`, `AudioCapture`, `BluetoothAccess`, `UsbAccess`, `VpnAccess` added to default-granted policies | real regression-test failure; aligns policy seed with the documented `is_dangerous` invariant; Android treats `READ_MEDIA_*` as dangerous runtime permissions |

No test was removed, ignored, or weakened. `Cargo.lock` was not modified
(SHA-256 `06BCDC224B8359D4C5383C3786657CDF07C99FEEF1F76E769F8C0042EA1E526E`).

### 10.8 Test counts

| Measure | Count |
|---|---|
| F.9 tests authored | 55 (23 transaction + 17 APK installer + 15 Registry) |
| F.9 tests compiled | 55 |
| F.9 tests executed | 55 |
| F.9 tests passed | 55 |
| F.9 tests failed | 0 |
| Workspace tests passed | 245 |
| Workspace tests failed | 0 |
| Workspace tests ignored | 0 |

### 10.9 Logs and artifacts

- `android/target/f9-verify/logs/check.log`, `check2.log`, `check-final.log`
- `test.log`, `test2.log`, `test3.log`, `test4.log`
- `fmt.log`, `fmt2.log`, `fmt-apply.log`, `fmt-final.log`
- `clippy.log`, `clippy-final.log`
- `security-test.log`

### 10.10 Final classification

| Subsystem | Status |
|---|---|
| Rust toolchain recovery | **PASS** |
| Cargo dependency resolution (offline) | **PASS** |
| Workspace compilation | **PASS** |
| Workspace tests | **PASS** (245/245) |
| Formatting | **PASS** |
| Clippy | **FAIL** (pre-existing lint debt; separate approval required) |
| PM/Registry transaction tests | **PASS** (55/55 F.9 tests) |
| PM/Registry independent audit | **PARTIAL** (Pass 2/xKCode not run) |
| Signature verification | **BLOCKED** (no backend) |
| Graphics source | **BLOCKED** (unchanged, Antigravity-owned) |
| Graphics runtime | **NOT RUN** (A1.0 not approved) |
