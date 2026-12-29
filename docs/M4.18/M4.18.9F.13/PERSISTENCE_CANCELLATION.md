# F.13 Persistence Cancellation

Milestone: M4.18.9F.13 (Task B, F-6)
Status: **IMPLEMENTED; TESTED (deterministic hooks); RUNTIME NOT VERIFIED**

This report defines the persistence commit points, how cancellation at each
phase is handled, which journal states are recoverable, and the deterministic
tests that exercise them. It covers the Registry, permission manager, and
package transaction journal.

---

## 1. Persistence phases and commit points

A persistence operation has these phases:

1. mutate in-memory state;
2. serialize a snapshot;
3. open/write/sync a temporary file;
4. **atomic rename onto the real path (commit point)**;
5. sync the parent directory (durability);
6. return success.

The commit point is the rename. Before it, the old file is still the durable
state and a dropped future must restore memory. After it, the new file is
visible and memory must keep the new state even if the caller is cancelled or a
later durability step fails.

## 2. Registry cancellation handling

Implementation (`mai-core/src/app_registry.rs`):

- `RegistryPersistGuard` (`:340-383`) holds an undo action and a `committed`
  flag. On drop, if the guard is armed and the save has not committed, it
  restores the previous in-memory entry (`try_write`).
- If the write lock is contended, `try_write` fails; the guard sets
  `shared.needs_reload` (`:376-380`) and the next read/write calls
  `ensure_synced` (`:620-640`) to reload the persisted snapshot. Stale
  transitional state is therefore never treated as durable.
- `save_snapshot` (`:688-819`) sets `committed` synchronously immediately after
  the rename (`:770`). The rename is the only commit point.
- Every mutation (`register`, `update_install_state`, `mark_*`,
  `commit_fresh_install`, `commit_verified_install`, `restore_snapshot`,
  `unregister`) acquires `begin_mutation` (`:608-616`): in-process persist
  lock, cross-process file lock, then an unconditional `load()`. All
  persist-lock acquisitions in the file go through `begin_mutation`,
  `reload`, the initial load path, and `ensure_synced`; no mutation bypasses
  the persist lock.
- `reload()` (`:567-573`) is public so another process or a cancelled-save
  convergence path can force a fresh read under both locks.

Commit-point behavior:

| Cancellation point | Result |
|---|---|
| Before `begin_mutation` returns | No mutation yet; nothing to roll back |
| After mutation, before temp write | Guard restores memory |
| During temp write or temp sync | Guard restores memory; old file intact; temp file is unpublished |
| After temp sync, before rename | Guard restores memory; old file intact |
| After rename, before guard disarm | `committed` is true; guard keeps the new state (already durable) |
| After rename, during parent sync | Distinct post-commit error; new state kept; no rollback |

## 3. Permission-manager cancellation handling

Implementation (`mai-security-manager/src/permissions.rs`):

- `PermissionUndo` (`:319-398`) covers `SetAppPermission`, `RemoveApp`, and
  `SetPolicy`.
- `PermissionPersistGuard` (`:400-434`) restores memory when the save future is
  dropped before commit, or when the save fails before the rename. The blocking
  `write()` in `Drop` is safe because no in-memory lock guard is held across an
  await point and lock holders never await while holding it.
- `save_snapshot` (`:547-675`) sets `committed` after the rename (`:640`) and
  maps all pre-commit serialization/open/write/sync/rename failures to
  `SecurityError::PersistenceError` with path context.
- Grant, revoke, grant-with-flags, policy update, and revoke-all all use the
  guard and preserve the previous state (`:690-930` area).

| Cancellation point | Result |
|---|---|
| Before memory mutation | Nothing to undo |
| After memory mutation, before rename | Guard restores the exact previous entry/policy |
| After rename | Committed flag keeps the new state; restart observes it |

## 4. Transaction journal cancellation and recovery

Implementation (`mai-package-manager/src/transaction.rs`):

- Journal publication (`write_journal`, `:1513-1548`): serialize, write
  `<uuid>.json.tmp`, `sync_all`, rename to `<uuid>.json`, sync the parent
  directory. The rename is the journal commit point.
- A `.json.tmp` file is unpublished and is ignored by recovery. Recovery reads
  only `.json` files (`recover`, `:940-1010`).
- A published journal is deleted only after a defined recovery outcome:
  - install: registry confirms `Installed`, or the package manager confirms the
    package is absent (`handle_install_failure`, `:1231-1248`);
  - update: new version confirmed, or the previous snapshot restored;
  - uninstall: package confirmed removed and the registry entry removed.
- If the package manager reports the package present but registration did not
  complete, the journal is retained for recovery (`:1241-1246`).
- Recovery (`recover_entry`, `:1337-1490`) resolves install/update/uninstall
  from observed package-manager state. A late package-manager success is
  committed from the journal without re-running the install
  (`:1382-1388`).
- Cancellation while the coordinator waits on the backend leaves the journal
  published; the backend call is abandoned, not reported as success.

Deterministic regression tests (no sleeps, all use a one-shot install gate):

- `cancelled_install_retains_journal_and_recovers_to_absent` (`:2875`) —
  journal exists before the backend install starts; cancellation keeps it;
  recovery resolves to "absent" and deletes it.
- `cancelled_install_recovery_commits_a_late_package_manager_success` (`:2920`)
  — recovery commits the registry entry from the journal and does **not**
  re-run the install (`install_calls == 1`).
- `cancelled_update_retains_journal_and_restores_previous_snapshot` (`:2953`)
  — cancellation during update keeps the journal; recovery restores the
  previous version (v1) in both registry and package manager.
- `recovery_ignores_partial_journal_temp_files` (`:3007`) — an orphan
  `.json.tmp` is not interpreted or deleted; no false recovery.

Registry cancellation tests:

- `cancelled_save_before_commit_restores_memory_and_disk` (`app_registry.rs:2397`).
- `cancelled_save_after_commit_keeps_the_committed_state` (`:2426`).
- `cancelled_save_marks_reload_when_rollback_lock_is_held` (`:2455`).
- `cancelled_commit_fresh_install_before_commit_leaves_no_installed_entry`
  (`:2483`).
- `test_failed_save_rolls_back_commit_fresh_install` (`:2303`).

Permission cancellation tests:

- `cancelled_save_before_commit_rolls_back_grant` (`permissions.rs:1403`).
- `cancelled_save_before_commit_rolls_back_revoke_all` (`:1442`).
- `cancelled_save_after_commit_keeps_the_grant` (`:1483`).

## 5. Residual limitations

- **C-1 (Low, accepted):** journal deletion failure is logged, not surfaced
  (`transaction.rs:1550-1560`). The operation's committed outcome is still
  correct; the retained journal is resolved on the next recovery. It is not a
  swallowed persistence failure that changes an install result.
- **C-2 (Info):** registry recovery after a cancelled save can serve stale
  reads if the disk reload itself fails; `ensure_synced` logs and keeps
  `needs_reload` set (`app_registry.rs:620-640`). Writes still fail closed
  because `begin_mutation` reloads before mutating.
- **C-3 (Design constraint):** `PackageTransactionManager` supports one
  coordinator per journal directory. Cross-process journal coordination is not
  implemented; see `CROSS_PROCESS_REGISTRY.md`.

## 6. Verdict

| Invariant | Result |
|---|---|
| No journal deletion before a defined recovery outcome | **PASS (source + tests)** |
| Cancellation before commit restores state | **PASS (source + tests)** |
| Cancellation after commit keeps durable state | **PASS (source + tests)** |
| Unpublished temp files are ignored | **PASS (source + tests)** |
| Late package-manager success is not double-installed | **PASS (source + tests)** |
| Runtime behavior under real process kill/power loss | **NOT RUNTIME VERIFIED** |
