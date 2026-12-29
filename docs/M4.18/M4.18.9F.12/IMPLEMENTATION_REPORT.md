# M4.18.9F.12 - Implementation Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07` (unchanged)

## 1. Scope

F.12 closes the remaining source-level defects recorded by the F.10/F.11
audits and adds deterministic regression tests. A supplementary read-only
source audit (initially **FAIL**) identified further gaps in the F.12
claims; the fixable findings were remediated and the residual ones are
documented.

- Task A: Registry atomicity/concurrency (F.10 C-1, H-1).
- Task B: Permission persistence and policy fail-closed behavior (F.10 H-3).
- Task C: Lifecycle timeout and panic safety, plus Stop after a failed
  launch with the production driver (supplementary F-2).
- Task D: Clippy correctness cleanup.
- Task E: Format only F.12-touched files.
- Task F: APK policy-gate boundary audit (supplementary F-1).
- Task G: Full offline verification.
- Task H: Reconciliation table.
- Reports: ten files under `docs/M4.18/M4.18.9F.12/`.

No physical disk, EFI, partition, bootloader, WSL, VM, VHDX, AOSP, LXC,
BinderFS, kernel, or ISO change was made. No download, `cargo fetch`, or
network-backed Cargo operation occurred. No commit or push occurred.

## 2. Task A - Registry atomicity (F.10 C-1 / H-1)

File: `android/mai-core/src/app_registry.rs`

### Problem

Each `AppRegistry` handle owned its own `RwLock<HashMap<..>>` and its own
persist lock. Two handles for the same registry file could:

- lose each other's updates (memory divergence), and
- persist an older snapshot after another handle had rolled a mutation back,
  leaving a transitional `Updating`/`Uninstalling` entry on disk.

Several mutation APIs returned a save error without rolling the in-memory
change back (H-1).

### Change

- Added `RegistryShared`:
  - `apps: RwLock<HashMap<AppId, RegisteredApp>>`
  - `persist_lock: tokio::sync::Mutex<()>`
  - `initialized: AtomicBool`
  - `#[cfg(test)] fail_next_save: AtomicBool`
- Process-wide `OnceLock<Mutex<HashMap<PathBuf, Weak<RegistryShared>>>>`
  keyed by the **canonical registry directory**. Live entries are reused;
  dead entries are replaced.
- `AppRegistry` now holds `Arc<RegistryShared>` plus `registry_path`. The
  unused `schema_version` field was removed.
- `AppRegistry::new` canonicalizes the directory and loads the persisted file
  exactly once per shared state, under the persist lock.
- Every mutating method holds the persist lock across mutation + save:
  `register_new`, `update_install_state`, `update_metadata`, `update_config`,
  `sync_from_runtime`, `mark_installed`, `mark_install_failed`,
  `mark_installing`, `mark_updating`, `mark_uninstalling`,
  `commit_fresh_install`, `restore_snapshot`, `unregister`.
- Save failure rolls the in-memory map back to the last persisted snapshot and
  returns `RegistryError::PersistenceFailure`.
- Added `#[cfg(test)]` hooks `fail_next_save()` and
  `forget_shared_state_for_tests()` for deterministic save-failure and
  restart simulation.
- Commit-point semantics: in `save_snapshot`, the rename is the commit point.
  A parent-directory open/sync failure after the rename is logged as a
  warning and the save returns `Ok`, so the caller cannot roll back memory
  that already matches disk.

### Explicit non-claim

The lock is per canonical file inside **one process**. Cross-process
concurrency is not claimed; MAI assumes a single process owns a registry file.

## 3. Task B - Permission persistence and policy (F.10 H-3)

Files: `android/mai-security-manager/src/permissions.rs`,
`android/mai-security-manager/src/lib.rs`

- Added a per-instance `tokio::sync::Mutex<()>` persist lock.
  `save()` locks and delegates to private `save_snapshot()`; mutation methods
  hold the lock across mutation + save and roll back on failure.
- Added `SecurityError::PersistenceError(String)` and a cfg(test)
  `fail_next_save()` hook.
- Added `ALL_PERMISSIONS: [Permission; 32]` and `Permission::from_name()`
  (crate-visible), shared by `SecurityManager::str_to_permission`.
  - Accepts the existing lowercase aliases (`camera`, `network`, ...,
    legacy `sms`, `storage`).
  - Accepts exact canonical `android_name()` values.
  - Ambiguous canonical names resolve deterministically to the first modeled
    permission.
  - Unknown/unsupported names return `None`; callers fail closed with
    `PolicyViolation`.
- Supplementary F-5 fix: `fine_location`, `record_audio`, and `contacts` now
  resolve to the same variant as their canonical name (`Location`,
  `Microphone`, `ReadContacts` respectively), with a consistency test.
- Supplementary F-4 fix: `initialize()` holds the persist lock across
  `load_snapshot()` + default seeding; public `load()` locks and delegates
  to `load_snapshot()`.
- Commit-point semantics: as in the registry, a post-rename parent-directory
  sync failure is a warning, not a save failure.
- `initialize()` fails closed on a corrupt permission file instead of starting
  from permissive defaults.
- All mutation rollback paths restore both the per-app map and the default
  policy table.

## 4. Task C - Lifecycle correctness

File: `android/mai-core/src/lib.rs`

- Added `MaiError::Timeout(String)`.
- Launch is wrapped in a 30 s `LAUNCH_TIMEOUT`. A driver that never confirms
  the launch moves the app to `Crashed` and returns `MaiError::Timeout`.
  `Running` is only set after a confirmed positive PID.
- Added `run_detached_lifecycle(handle, panic_fallback, operation)`:
  - a panicked/aborted spawned task returns
    `MaiError::ResourceUnavailable` and applies a deterministic fallback;
  - Start -> `Crashed`; Resume -> `Paused`; Stop -> last confirmed
    `Running`/`Paused` when known; Pause -> no fallback.
- Supplementary F-2 fix: a `MaiError::AppNotFound` returned by
  `driver.stop_app` (the production runtime never tracked the app, for
  example after a failed launch) is treated as an idempotent successful
  stop; the app reaches `Stopped`.
- A `Start` from `Running` is rejected without changing state.
- Added `tokio` `test-util` as a dev-dependency for deterministic
  paused-time timeout tests (no sleeps, no wall-clock timing).

## 5. Task F - APK policy gate

Files: `android/mai-package-manager/src/apk_installer.rs`,
`android/mai-package-manager/src/transaction.rs`.

- Confirmed `ApkInstaller::install_apk`, `install_apk_after_permission_review`,
  `install_apk_after_permission_review_checked`, `update_package`, and
  `update_package_after_permission_review` remain `pub(crate)`.
- Supplementary F-1 fix: a crate-private capability token
  `TransactionAuthorization` was added. `PackageBackend::install` and
  `PackageBackend::uninstall` require `&TransactionAuthorization`; only
  `PackageTransactionManager` can mint it (private field, `pub(crate)`
  constructor). The `ApkInstaller` and test `FakeBackend` implementations were
  updated accordingly, as were all manager call sites.
- Doctest coverage (5 total):
  - 2 `compile_fail` doctests on `ApkInstaller` (inherent `pub(crate)`
    boundary: `install_apk`, `update_package`).
  - 1 ordinary doctest on `TransactionAuthorization` proving the type path is
    publicly nameable.
  - 2 `compile_fail` doctests on `TransactionAuthorization` proving
    external construction fails (`new()` and tuple construction).
- Signature verification failure fails closed; no fake `Verified` is
  produced. A real APK Signature Scheme v2/v3 verifier remains BLOCKED (see
  `APK_SIGNATURE_VERIFICATION_REPORT.md`).
- Residual (documented): public `ApkInstaller::remove_package` is an
  uninstall-only path that bypasses manager journaling/registry
  reconciliation.

## 6. Task D/E - Clippy and formatting

Clippy fixes (no blanket `#[allow]`, no semantic changes for warnings):

- `await_holding_lock` (3): scoped guards in permission mutations.
- `deprecated base64::encode` (1): `Engine::encode`.
- `type_complexity` (1): `ParsedAndroidManifest` type alias.
- `ptr_arg` (8): `&PathBuf` -> `&Path` in `mai-android-platform` (image/storage/lib).
- `field_reassign_with_default` (6): struct literals with
  `..Default::default()` in sandbox strict/minimal, audio tests, app-registry.
- `should_implement_trait` / `derivable_impls` (1): `SampleFormat` derives
  `Default` with `#[default] F32LE`.
- `empty_line_after_doc_comments` (1): dangling doc comments converted to
  regular comments.
- `unusual_byte_groupings` (1), `double_parens` (1), unreachable match arms
  (2), unused imports (2), unused test variables (1), dead `schema_version`
  field (1).

Formatting: `rustfmt --edition 2024` was run on the 16 F.12-touched Rust
files. The Android workspace still has pre-existing unformatted files outside
the F.12 scope (17 unique files, 45 diff entries).

## 7. Supplementary audit remediation

A read-only supplementary source audit (initially FAIL) found F-1..F-9.
Dispositions:

| ID | Finding | Disposition |
|---|---|---|
| F-1 | Public `PackageBackend::install`/uninstall bypassed the transaction policy gate | FIXED: token requirement; doctests lock it |
| F-2 | Stop after failed launch stuck in `Stopping` with the production driver | FIXED: `AppNotFound` -> `Stopped`; production-like test |
| F-3 | Post-rename parent-dir fsync failure could roll back memory that already matched disk | FIXED: rename is the commit point in registry and permission saves |
| F-4 | Unlocked `PermissionManager::load`/`initialize` could lose updates | FIXED: persist lock held around load + seeding |
| F-5 | Alias and canonical permission spellings resolved to different variants | FIXED: `fine_location`->Location, `record_audio`->Microphone, `contacts`->ReadContacts; consistency test |
| F-6 | Cancellation mid-save leaves mutation without rollback | OPEN residual (documented) |
| F-7 | Dedicated persistence error variants only produced by test hooks | OPEN residual (documented) |
| F-8 | Release `panic = "abort"`; Resume without PID re-confirmation; launch-timeout orphan risk | OPEN residual (documented) |
| F-9 | Backend-trusted signature; public `remove_package` uninstall-only bypass | OPEN residual (documented) |

## 8. Verification summary

- `cargo check --workspace --all-targets --locked --offline`: PASS (0)
- `cargo test --workspace --all-targets --locked --offline`: PASS
  (19 binaries, 271 passed, 0 failed, 0 ignored)
- `cargo test --workspace --doc --locked --offline`: PASS (5 passed:
  1 ordinary + 4 compile-fail, 0 failed)
- `cargo fmt --all -- --check` in `android/`: FAIL on 17 pre-existing files
  / 45 diff entries; none of the 16 F.12-touched files appears.
- Root workspace `cargo fmt --all -- --check`: PASS (0).
- `cargo clippy --workspace --all-targets --locked --offline`: exit 0
  (132 warning lines; 7 remaining Clippy-lint instances, both deferred).
- `cargo clippy ... -- -D warnings`: exit 101 (pre-existing rustc warning
  debt + the 7 deferred lints).
- `git diff --check`: exit 0.

Full evidence: `VERIFICATION_LOG.md`.

## 9. Git state

- HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`
- Branch: `main`
- Dirty worktree: 226 entries (81 modified, 144 untracked, 1 deleted) -
  same composition as the baseline. No reset/clean/stash/checkout/commit/push.
