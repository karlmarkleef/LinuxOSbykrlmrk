# F.13 Persistence Error Semantics

Milestone: M4.18.9F.13 (Task C, F-7)
Status: **IMPLEMENTED; TESTED (simulated I/O); RUNTIME NOT VERIFIED**

This report defines the error contract for Registry and permission persistence:
pre-commit failures, post-commit durability failures, journal cleanup failures,
and what callers can safely conclude from each.

---

## 1. Commit point and error classes

The commit point is the atomic rename onto the real file:

- **Pre-commit failure**: the new snapshot is not on disk. In-memory state is
  rolled back (or marked for reload). The caller may retry the mutation.
- **Post-commit failure**: the new snapshot is visible on disk, but a later
  durability step (parent-directory sync) failed. The in-memory state matches
  disk and must be kept. The caller must not treat this as "nothing was
  written".

Both the Registry and the permission manager now expose distinct error variants
for these two classes.

## 2. Registry error semantics

`RegistryError` (`mai-core/src/app_registry.rs:45-80`):

- `PersistenceFailure(String)` — pre-commit: lock acquisition, load, serialize,
  temp open/write/sync, or rename failure (`save_snapshot`, `:688-769`).
  Includes the failing path and the OS error.
- `PersistenceCommittedAfterError { path, reason }` (`:79`) — post-commit:
  parent-directory open/sync failed after the rename (`:788-815`). The path and
  reason are preserved.

Every pre-commit I/O and serialization error in `save_snapshot` is mapped
explicitly with `map_err` to `PersistenceFailure` (`:725-769`); none of these
paths convert an error into `Ok(())`. The previous behavior of logging a
parent-sync failure and returning success was removed.

`committed_after_error` (`:821-826`) builds the post-commit variant with the
registry path, so callers can distinguish it without parsing prose.

Test evidence:

- `post_commit_parent_sync_failure_reports_committed_and_keeps_state`
  (`app_registry.rs:2370`) injects a parent-sync failure and asserts the
  committed-after-error variant, the committed snapshot, and the path/reason.
- `test_failed_save_rolls_back_commit_fresh_install` (`:2303`) injects a
  pre-commit failure and asserts rollback plus `PersistenceFailure`.
- `pre_commit_io_error_is_a_persistence_failure_with_context`
  (`permissions.rs:1556`) exercises a real missing-directory open failure
  (not only the injected hook).
- Additional cancellation tests assert the pre/post-commit rollback split
  (see `PERSISTENCE_CANCELLATION.md`).

## 3. Permission error semantics

`SecurityError` (`mai-security-manager/src/lib.rs:39-90`):

- `PersistenceError(String)` — pre-commit: serialization, temp open/write/sync,
  or rename failure. All are mapped with the failing path
  (`permissions.rs:577-623`).
- `PersistenceCommittedAfterError { path, reason }` (`lib.rs`, added in F.13) —
  post-commit parent-directory open/sync failure
  (`permissions.rs:646-672`).

The prior implementation logged a warning on parent-sync failure and returned
`Ok(())`; F.13 replaced that with the typed post-commit error, and the
`tracing::warn` import was removed because it is no longer used for this path.

`load()` still uses `SerializationError` for a corrupt persisted file
(`permissions.rs:1220-1223`); that is a load failure before any mutation, and
`initialize()` fails closed instead of starting from permissive defaults
(`permissions.rs:1387-1407`).

Test evidence:

- `post_commit_durability_error_is_distinct_and_keeps_state` (`:1522`).
- `pre_commit_io_error_is_a_persistence_failure_with_context` (`:1556`).
- `permission_state_persists_across_restart` (`:1061`).

## 4. Journal error semantics

- `write_journal` (`transaction.rs:1513-1548`) propagates serialization, temp
  file, sync, rename, and parent-sync errors as `PackageManagerError::IoError`
  (serialization as a serde error through `?`). A failure before the rename
  leaves no published journal; a failure after the rename (parent sync) returns
  an error while the journal **is** published. Recovery will resolve it; this
  is intentionally not reported as a successful transaction.
- `remove_journal` (`:1550-1560`) logs a cleanup failure instead of returning
  it. The operation's installed/failed outcome is already decided by the
  package-manager observation; the retained journal is the safety record and is
  resolved on the next recovery. This is documented as residual C-1 in
  `PERSISTENCE_CANCELLATION.md`.
- `handle_install_failure` (`:1231-1248`) retains the journal when the package
  manager state cannot be queried or the package is present, and includes the
  original error plus the query error in the returned message. It never reports
  success in those cases.
- `handle_update_failure` (`:1250-1330`) restores the previous snapshot or marks
  the install failed, and retains the journal if the registry cannot be
  restored.

Regression tests:

- `registry_conflict_after_install_retains_the_journal` (`:2014`).
- `install_failure_leaves_no_installed_registry_entry` (`:1976`).
- `failed_update_restores_previous_registry_snapshot` (`:2134`).
- `failed_uninstall_keeps_registry_installed` (`:2174`).
- `recovery_removes_installed_state_when_the_package_is_absent` (`:2333`).
- `recovery_restores_previous_version_after_interrupted_update` (`:2371`).

## 5. Sensitive-data review

Error strings contain:

- file paths (registry/permissions/journal/temp paths),
- OS error text,
- package names/ids and operation names.

They do **not** contain APK bytes, hashes of secrets, credentials, tokens, or
environment contents. The transaction token's `Debug` derive would print its
fields, but production code does not log the token; it logs only the package
and transaction id (`transaction.rs:316-320`). This is acceptable for local
filesystem errors.

## 6. Residual limitations

- **E-1 (Low, accepted):** journal removal failure is log-only (C-1 above).
- **E-2 (Low):** `PackageManagerError::IoError` messages rely on the OS error
  text and may not name the operation; callers must inspect context. This is
  pre-existing and does not convert failures to success.
- **E-3 (Info):** parent-directory sync support depends on the filesystem;
  `sync_all` on a directory open may fail on some filesystems. That is now a
  typed post-commit error rather than a silent warning.

## 7. Verdict

| Invariant | Result |
|---|---|
| Distinct pre/post-commit error variants | **PASS (source + tests)** |
| No I/O error converted to generic success on save paths | **PASS (source + tests)** |
| Root cause and path preserved without sensitive data | **PASS (source review)** |
| Journal cleanup failure does not corrupt outcome | **PASS (source + tests)**; log-only residual |
| Runtime behavior on real disk/power loss | **NOT RUNTIME VERIFIED** |
