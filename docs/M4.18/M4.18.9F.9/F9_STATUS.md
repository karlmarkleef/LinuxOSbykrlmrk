# M4.18.9F.9 — Final Status

Date: 2026-12-09 / 2026-12-10
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD at start and end of this work: `9718e29918c74126348dea7b0d939dce3a088e07`

**Overall status: PARTIAL (Clippy gate failed).** The H:-only toolchain export
was approved with the exact phrase `APPROVE H-ONLY EXPORT` and executed on
2026-12-10. Workspace compilation, the full test suite, and formatting now PASS
on the H:-resident Rust 1.89.0 toolchain and Cargo cache. Clippy fails on
pre-existing lint debt outside the permitted F.9 fix scope. Independent audit
Pass 2 and xKCode remain NOT RUN. Signature verification remains BLOCKED (no
backend). Graphics runtime remains BLOCKED. A1.0 remains **NOT APPROVED**.

Executed evidence is in §10 and `VERIFICATION_LOG.md` §10. The earlier
"not compiled" narrative in §§4-5 is retained as history and is superseded.

This milestone did not create a plan-only deliverable: it changed source,
removed fabricated-success paths, added transaction/journal behavior and tests,
and produced a concrete graphics contract with evidence. It also does not claim
a PASS that was not verified.

## 1. Baseline preservation

Verified with `git` before and after the work:

| Item | Value |
|---|---|
| HEAD | `9718e29918c74126348dea7b0d939dce3a088e07` |
| Branch | `main` |
| Dirty entries now | 185 |
| Modified tracked files | 40 |
| Untracked entries | 144 |
| Deleted tracked files | 1 (pre-existing `tools/Clone/Clone of MarkLinux installer test.vmx`) |
| `git diff --check` | exit 0 (only LF→CRLF warnings) |

The previously reported count was 184. The difference is the new untracked
`docs/M4.18/M4.18.9F.9/` directory created by this milestone. The dirty
worktree, including the pre-existing deletion, was preserved. No reset, clean,
stash, checkout, commit, or push was performed.

## 2. Subsystem status

| Subsystem | Status | Evidence / reason |
|---|---|---|
| Git preservation | **PASS** | §1; no destructive command |
| Cargo inventory | **PASS** | read-only inventory; see `CARGO_INVENTORY.md` |
| Toolchain / Cargo export to H: | **PASS** | approved `APPROVE H-ONLY EXPORT`; three commands exit 0; sizes/hashes verified; §10 |
| Locked dependency coverage | **PASS** | 526 packages, 514 registry, 456 sources present, 58 absent; offline resolution proved sufficient; no fetch |
| Package Manager ↔ Registry transactions | **PASS (source + tests)** | compiled; 23 fault-injection tests executed and passed |
| APK installer | **PASS (source + tests)** | container precheck, digest-checked install; 17 tests executed and passed |
| Registry persistence | **PASS (source + tests)** | 15 tests executed and passed; cross-package save limitation documented |
| Signature verification | **BLOCKED** | no verifier backend exists; default policy fails closed; no fake verification |
| APK Inspector / Lifecycle source | **PASS (compiled + tests)** | compiled; its tests passed within the 245-test workspace run |
| Graphics source | **BLOCKED** | contract and gap analysis only; graphics source not modified |
| Graphics runtime | **NOT RUN** | no real app producer, no Hyprland window; A1.0 not approved |
| Workspace compilation | **PASS** | `cargo check --workspace --locked --offline`, exit 0 |
| Workspace tests | **PASS** | `cargo test --workspace --locked --offline`, exit 0: 245 passed, 0 failed |
| Rustfmt (whole workspace) | **PASS** | `cargo fmt --all -- --check`, exit 0 |
| Clippy | **FAIL** | exit 101: 330 denied warnings/lints in 9 crates; pre-existing lint debt, graphics not reached |
| Independent audit | **PARTIAL** | Pass 1 completed and fixed; Pass 2 failed on provider limit; xKCode **NOT RUN** |
| Runtime / VM / ISO / LXC / BinderFS / AOSP / kernel / disk | **NOT RUN** | out of authorized scope |

## 3. What was implemented in source

### 3.1 Package Manager ↔ Registry

`android/mai-package-manager/src/transaction.rs`:

- `PackageBackend` trait with inspect, install, uninstall, exact-presence query,
  and installed-version query.
- `PackageTransactionManager` with per-package async locks and a journal
  directory.
- Journaled `install`, `update`, `uninstall`, `verify`, `reconcile`, `recover`,
  and `initialize`.
- Install commits a Registry entry only after a separate package-manager
  confirmation and (when known) a version-code match.
- Update preserves the previous Registry snapshot and restores it on a
  failed/unconfirmed update; downgrade is rejected unless explicitly allowed.
- Uninstall never reports removal unless the package manager confirms absence;
  a stale Registry entry is reconciled when the package was already absent.
- Recovery resolves only known states; unknown states retain the journal.
  Unknown-both version codes restore the last known-good snapshot.
- `ensure_no_pending_transactions` blocks or resolves a prior journal before a
  new operation on the same package.
- Default signature policy rejects `SignatureVerification::Unsupported`; an
  explicit policy opt-out is required and still records the absence of
  verification.

`android/mai-core/src/app_registry.rs`:

- `RegisteredApp.apk_path` with `#[serde(default)]` for old registry files.
- Atomic save under `save_lock`.
- `commit_fresh_install`, `commit_verified_install`, `restore_snapshot`,
  `mark_updating`, `mark_uninstalling`.
- In-memory rollback when a save fails.
- Guards for empty package names, duplicate live entries, and package-name
  rewrites under an existing AppId.
- Update preserves `installed_at`.

### 3.2 High-level Package Manager

`android/mai-package-manager/src/lib.rs`:

- The fabricated-success `install`, `remove`, `show`, and `verify` paths now
  fail closed with explicit errors.
- Dead placeholder helpers and their unused imports/dead channel were removed.
- The supported path is `PackageTransactionManager` + `ApkInstaller`.

### 3.3 APK installer

`android/mai-package-manager/src/apk_installer.rs`:

- `require_container()` runs before reading the APK on every install path.
- Digest-checked install (`install_apk_after_permission_review_checked`).
- Exact package-presence query (`is_package_installed`).
- Installed version-code query (`installed_version_code`) that returns `None`
  rather than inventing a default.
- Parser tests for package lists, runtime SDK levels, runtime ABIs, permission
  review, and version codes.
- Split-APK support remains explicitly unsupported.

### 3.4 Types

`android/mai-package-manager/src/types.rs`:

- `SignatureVerification::{Unsupported, Invalid, Verified}` with fail-closed
  semantics.
- Unknown metadata is represented as `None`/empty, not as factual defaults.
- `AndroidPackageMetadata` and `ApkValidationResult`.

## 4. Testing (executed 2026-12-10)

| File | Tests | Result |
|---|---|---|
| `transaction.rs` | 23 | 23 passed |
| `apk_installer.rs` | 17 | 17 passed |
| `app_registry.rs` | 15 | 15 passed |

Full workspace: **245 passed, 0 failed, 0 ignored**, exit 0
(`cargo test --workspace --locked --offline`, 16 test binaries; 12 doc-test
suites ran with 0 tests). No assertion was removed or weakened.

New transaction tests added after the audit:

- an unresolved pending journal blocks a new install and is retained;
- a resolvable pending journal is cleared before a new install;
- recovery restores the previous snapshot when both version codes are unknown.

## 5. Cargo and build blocker (historical, superseded by §10)

> **Superseded 2026-12-10.** The export below was approved and executed; the
> toolchain now exists and runs from `H:\MarkLinuxRust`. Gates are recorded in
> §10 and `VERIFICATION_LOG.md` §10. This section is retained as history.

Evidence: `CARGO_INVENTORY.md` and `VERIFICATION_LOG.md`.

- A completed full recursive `H:` scan found no usable toolchain. The only Rust
  executables on `H:` are AOSP prebuilts inside pre-existing untracked
  `aosp-minimal\prebuilts\rust\windows-x86\`: Android Rust Toolchain
  `1.72.1-dev` and `1.73.0-dev` (`host: x86_64-pc-windows-gnu`), plus zero-byte
  `stable\rustfmt.exe` / `stable\rust-analyzer.exe` placeholders. All workspace
  crates are `edition = "2024"`, which requires 1.85+; these prebuilts cannot
  parse the workspace. No `rustup.exe` and no H: Cargo registry/index/vendor
  source exists. The prebuilts were probed read-only and not modified.
- WSL `MarkLinuxBuildTools` has rustc/cargo 1.89.0, rustfmt, and clippy.
- `/root/.cargo` is 1.2 GiB; the 1.89.0 toolchain is 1.3 GiB.
- 455 of 514 locked registry sources are present in WSL; 59 are absent and have
  no `.crate` archive.
- H: has ~78.8 GB free; `H:\MarkLinuxRust` does not exist.

No Cargo, Rustc, or Clippy command was run. The existing WSL-hosted
`rustfmt` 1.8.0-stable binary was executed directly in `--check`/format mode on
the six changed files; it does not invoke Cargo, does not download anything,
and did not modify WSL. All six pass `rustfmt --check --edition 2024
--config skip_children=true`. That is a parser/formatter check, not
compilation. No dependency or toolchain was downloaded. `C:\Users\Admin\.rustup`
was not read, used, or modified.

### 5.1 The single approval request

Approve a **read-only export** of the existing WSL toolchain/registry to H:,
with no network download:

| Item | Value |
|---|---|
| Source (read-only) | `/root/.cargo` and `/root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu` in WSL `MarkLinuxBuildTools` |
| Version | rustc 1.89.0 (`29483883e`), cargo 1.89.0 (`c24e10642`) |
| Destination | `H:\MarkLinuxRust\cargo-home`, `H:\MarkLinuxRust\toolchain` |
| Uncompressed size | ~2.5 GiB |
| Free space | ≥ 5 GiB recommended; H: currently has ~78.8 GB |
| Network | none |
| WSL changes | none (read-only source) |
| Repository changes | none; build output only under new `android\target\f9-verify` |

Exact commands are in `CARGO_INVENTORY.md` §6 (Option A). They use `tar` from
WSL to write archives on `H:`, then extract on `H:`.

If the export succeeds but the offline build reports missing Linux-target
crates, the same approval must explicitly cover **one** bounded
`cargo fetch --locked` into `H:\MarkLinuxRust\cargo-home\registry`
(estimated < 200 MiB, exact size to be recorded before/after). No fetch is
performed without that separate approval.

If Option A is rejected, Option B (an H:-only rustup download, < 250 MiB
estimated) is documented in `CARGO_INVENTORY.md` and also requires approval.

## 6. Graphics status

Evidence: `GRAPHICS_PRODUCER_CONTRACT.md`.

- The only producer code is `mai-android-agent`, with an agent-owned loopback
  source and an ImageReader source that has no cooperating app in the
  repository.
- Protocol v1 carries exactly one fd, single-plane metadata, no fence, and no
  damage rectangle.
- No `xdg_toplevel`, `xdg_surface`, or configure lifecycle exists under
  `android/`.
- The host can import/receive single-plane buffers; it cannot present an
  application window.
- Graphics source was not modified. It is owned by Antigravity and no
  coordinated change was authorized.

Graphics runtime is **BLOCKED/NOT RUN**, not PASS.

## 7. Independent audit

Evidence: `INDEPENDENT_AUDIT.md`.

- Pass 1 independent subagent: completed; 1 Critical, 1 High, 4 Medium, 5 Low;
  all fixed in source.
- Pass 2 independent subagent: **failed** on a provider free-usage limit; no
  findings and no confirmation.
- Internal re-audit: found and fixed unused imports/dead fields, corrected an
  inaccurate test claim, added three missing tests, and documented a
  cross-package persistence limitation.
- xKCode: **NOT RUN**; unavailable.

No unresolved Critical/High source defect is known from static review, but the
audit gate is PARTIAL because Pass 2 and xKCode did not run.

## 8. Prohibited operations not performed

No A1.0, runtime deployment, LXC/BinderFS, AOSP sync, kernel, ISO, WSL
modification, VMware/VMX/VMDK, disk/partition, system package installation,
dependency/toolchain download, `.gitignore` change, F.8 rewrite, commit, push,
reset, clean, stash, or checkout was performed. No graphics source was changed.

## 9. Remaining actions

1. Clippy: decide whether to authorize workspace-wide lint cleanup. The gate
   fails with 330 denied warnings/lints in 9 crates (mostly unused imports,
   dead code, and mechanical clippy lints). Fixing only F.9 files cannot make
   the gate pass, and graphics source is off-limits, so the gate remains FAIL
   until a separately approved cleanup.
2. Independent audit: Pass 2 and xKCode were not run. Re-run against the compiled
   state, including the two source fixes made during verification.
3. Signature verification: no verifier backend exists; remains BLOCKED pending a
   design/implementation decision.
4. Graphics runtime: A1.0 NOT APPROVED; an app-connected producer, multi-plane
   metadata, acquire/release fences, DMA-BUF import, and the `xdg_toplevel`
   lifecycle are still required.
5. Keep F.9 at PARTIAL until the Clippy decision and independent audit are
   resolved. Toolchain recovery, dependency resolution, compilation, tests, and
   formatting are PASS and are no longer blockers.

## 10. Verification addendum — 2026-12-10

### 10.1 Authorization and export

- Authorization: exact user message `APPROVE H-ONLY EXPORT`.
- Source (read-only): `/root/.cargo` and
  `/root/.rustup/toolchains/1.89.0-x86_64-unknown-linux-gnu` in WSL
  `MarkLinuxBuildTools`.
- Destination: `H:\MarkLinuxRust\` (`cargo-home`, `toolchain`, `tmp`, later
  `system-libs`).
- Method: direct `cp -a` (no intermediate archive), `/root/.cargo/bin` excluded
  (rustup proxy symlinks only).
- All three export commands exited 0.
- Cargo-home destination: 1,047,224,360 bytes vs 1,047,224,183 computed source
  subset (+177 bytes of directory metadata). Toolchain: 1,204,302,937 bytes,
  exactly equal to source. Counts: 827 source dirs, 827 `.crate` archives, 565
  index files — all equal to source.
- Toolchain identity executed from H: matches the Windows-side report:
  rustc 1.89.0 (`29483883e`), cargo 1.89.0 (`c24e10642`), rustfmt 1.8.0-stable
  (`29483883ee`), clippy 0.1.89, with identical SHA-256 for all six binaries
  (recorded in `CARGO_INVENTORY.md` §8.3).

### 10.2 Executed gates

Environment: `CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home`, `RUSTC`/`RUSTDOC`
pinned to the H: toolchain, `CARGO_TARGET_DIR` under
`android\target\f9-verify`, `CARGO_NET_OFFLINE=true`. No `cargo fetch` was run
and no dependency was downloaded.

| Gate | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo check --workspace --locked --offline` | 0 | PASS — compiled after one source fix |
| 2 | `cargo test --workspace --locked --offline` | 0 | PASS — 245 passed, 0 failed, 0 ignored |
| 3 | `cargo fmt --all -- --check` | 0 | PASS — empty diff |
| 4 | `cargo clippy --workspace --locked --offline -- -D warnings` | 101 | FAIL — 330 denied warnings/lints in 9 crates |

Offline resolution succeeded: all 514 locked registry packages resolved with the
H: cache and sparse index; none of the 58 absent sources was needed for
`x86_64-unknown-linux-gnu`.

### 10.3 Source changes made during verification

| File | Change | Reason |
|---|---|---|
| `android/apk-installer/src/apk.rs` | `entries == u16::MAX` → `entries == u16::MAX as usize` | compile error E0308; `entries` is already `usize`; ZIP64 sentinel semantics unchanged |
| `android/mai-core/src/app_lifecycle.rs` | rustfmt only (import ordering, blank line, chain wrapping) | required by `cargo fmt --check`; no semantic change |
| `android/mai-security-manager/src/permissions.rs` | added `ReadMediaImages/Video/Audio` to `is_dangerous()`; added `AudioPlayback`, `AudioCapture`, `BluetoothAccess`, `UsbAccess`, `VpnAccess` to the default-granted non-dangerous list | the existing regression test failed because the classification and policy seed tables had drifted; Android treats `READ_MEDIA_*` as dangerous runtime permissions |

No test was modified or weakened. `Cargo.lock` was not changed
(SHA-256 `06BCDC…526E`).

### 10.4 Test counts

| Measure | Count |
|---|---|
| F.9 tests authored | 55 (23 transaction + 17 APK installer + 15 Registry) |
| F.9 tests compiled | 55 |
| F.9 tests executed | 55 |
| F.9 tests passed | 55 |
| F.9 tests failed | 0 |
| Whole workspace tests executed | 245 |
| Whole workspace tests passed | 245 |
| Whole workspace tests failed | 0 |

### 10.5 Clippy failure detail

`cargo clippy --workspace --locked --offline -- -D warnings` exits 101 with 330
denied warnings/lints before dependency-order abort:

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

The dominant categories are unused imports/variables, never-read fields,
`derivable_impls` (19), `collapsible_if` (19), and `ptr_arg` (8). These are
pre-existing workspace-wide issues, not introduced by F.9. `mai-graphics-bridge`
was not reached because `mai-core` failed first; its own 78 rustc warnings mean
the gate cannot pass while graphics source is off-limits.

### 10.6 Environment adjustments

- `libseccomp` dev linker name missing; with user approval, the existing runtime
  `libseccomp.so.2.6.0` was copied to
  `H:\MarkLinuxRust\system-libs\libseccomp.so` (SHA-256 `c851a237…c2f27`) and
  `LIBSECCOMP_LIB_PATH` was set. No package install, no system modification.
- `TMPDIR` was moved from H: to WSL-local `/tmp` for the test run because
  9p/DrvFs returns `EOPNOTSUPP` when binding Unix socket files; the six graphics
  listener tests failed only for that environmental reason on the first run.
  Build artifacts remained on H:.
- `libpulse` dev package is absent; `pulse-simple` linked through the crates'
  documented runtime fallback, so no shim was needed.

### 10.7 Preservation

HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`; the dirty
worktree remains 185 entries (40 modified tracked, 144 untracked, 1 pre-existing
deleted VMX). No reset, clean, stash, checkout, commit, or push was performed.
No C: toolchain was read or used. No `.gitignore`, F.8 document, or MAI
M3.7–M3.20 history was modified.

### 10.8 Per-subsystem classification

| Subsystem | Status |
|---|---|
| Rust toolchain recovery | **PASS** |
| Cargo dependency resolution (offline) | **PASS** |
| Workspace compilation | **PASS** |
| Workspace tests | **PASS** (245/245) |
| Formatting | **PASS** |
| Clippy | **FAIL** (pre-existing lint debt; needs separate cleanup approval) |
| PM/Registry transaction tests | **PASS** (55/55 F.9 tests) |
| PM/Registry independent audit | **PARTIAL** (Pass 2/xKCode not run) |
| Signature verification | **BLOCKED** (no backend) |
| Graphics source | **BLOCKED** (unchanged, Antigravity-owned) |
| Graphics runtime | **NOT RUN** (A1.0 not approved) |
