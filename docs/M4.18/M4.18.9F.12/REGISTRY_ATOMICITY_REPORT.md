# M4.18.9F.12 - Registry Atomicity Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Findings addressed

| ID | F.10 finding | F.12 disposition |
|---|---|---|
| C-1 | Cross-handle race can persist a rolled-back transitional registry state; journal recovery cannot repair it | FIXED in source; regression tests added |
| H-1 | Mutation APIs returned save errors without rolling back in-memory state | FIXED; every mutation now rollback-on-save-failure |
| F-3 (supplementary) | A parent-directory fsync failure after rename made the caller roll back memory while disk held the new state | FIXED; rename is the commit point, post-rename sync failure is a warning |

## 2. Design

`AppRegistry` handles for the same canonical registry directory now share one
process-wide `RegistryShared`:

```text
RegistryShared {
    apps: RwLock<HashMap<AppId, RegisteredApp>>,
    persist_lock: tokio::sync::Mutex<()>,
    initialized: AtomicBool,
    #[cfg(test)] fail_next_save: AtomicBool,
}
```

The shared entry is stored in
`OnceLock<Mutex<HashMap<PathBuf, Weak<RegistryShared>>>>` keyed by the
canonicalized registry directory. Live handles reuse the entry; when all
handles are dropped the weak entry is replaced on the next `AppRegistry::new`.

`AppRegistry::new` loads the persisted file exactly once per shared state,
while holding `persist_lock`, so a concurrent mutation cannot interleave with
the load.

Every persistent-state mutation follows the same critical section:

1. acquire `persist_lock`;
2. mutate `apps` under its write lock;
3. snapshot and save (`save_snapshot`);
4. on error before the rename commit point, restore the previous map and
   return `RegistryError::PersistenceFailure`.

Because other handles cannot save without the same persist lock, a rolled-back
mutation cannot be resurrected by another handle.

### Commit-point semantics

`save_snapshot` writes a temp file, syncs it, renames it over the registry
file, then syncs the parent directory. The rename is the commit point: after
it, the new snapshot is visible on disk. A failure to open or sync the parent
directory after the rename is therefore logged as a warning and the save
returns `Ok`; returning an error would roll memory back to a state that no
longer matches disk.

### Scope limit

This synchronizes handles inside one process. Cross-process access to the same
registry file is **not** supported or claimed; MAI assumes a single owning
process. This limit is unchanged from the F.11 design.

## 3. Mutation coverage

Lock + save + rollback are present in:

- `register_new`
- `update_install_state`
- `update_metadata`
- `update_config`
- `sync_from_runtime`
- `mark_installed`
- `mark_install_failed`
- `mark_installing`
- `mark_updating`
- `mark_uninstalling`
- `commit_fresh_install` (new and existing-entry paths)
- `restore_snapshot`
- `unregister`

## 4. Deterministic tests added

9 new tests in `android/mai-core/src/app_registry.rs`:

1. `test_registry_handles_share_state` - two handles see each other's
   committed mutation.
2. `test_concurrent_installs_via_two_handles_do_not_lose_updates` - a joined
   concurrent `register_new` pair keeps both packages in memory and on disk.
3. `test_failed_save_rolls_back_register` - memory and disk stay empty after
   an injected save failure.
4. `test_failed_save_rolls_back_install_state` - state reverts to
   `NotInstalled` in memory and after reload.
5. `test_failed_save_rolls_back_transitional_state` - failed `Updating` entry
   reverts to `Installed`; reload confirms.
6. `test_later_save_persists_rolled_back_state` - a later successful mutation
   writes the rolled-back state, not the failed transition.
7. `test_failed_save_rolls_back_unregister` - failed unregister keeps the app.
8. `test_failed_save_rolls_back_commit_fresh_install` - failed fresh-install
   commit leaves no registry entry.
9. `test_rolled_back_transition_is_not_persisted_by_other_handle` - the
   original C-1 scenario: handle A fails to persist `Uninstalling`, handle B
   writes a different package, reload shows the pre-transition state.

The tests use an injected `fail_next_save` flag and a test-only
`forget_shared_state_for_tests` restart simulation. No sleeps, no wall-clock
timing, no thread scheduling assumptions.

## 5. Negative control (proves the tests catch C-1)

`shared_registry_state` was temporarily changed to the pre-F.12 behavior
(every handle gets a fresh state), then the registry tests were rerun. Result:
3 deterministic failures.

```text
test result: FAILED. 21 passed; 3 failed; ...
failures:
    app_registry::tests::test_concurrent_installs_via_two_handles_do_not_lose_updates
    app_registry::tests::test_registry_handles_share_state
    app_registry::tests::test_rolled_back_transition_is_not_persisted_by_other_handle
```

The fix was restored immediately after the control run.

## 6. Test results

`cargo test -p mai-core --lib --locked --offline`: 49 passed, 0 failed
(includes registry, lifecycle, and other core tests).

## 7. Residual limitations (documented, not fixed)

| ID | Limitation |
|---|---|
| F-6 | Dropping the future during an `await` inside `save_snapshot` leaves the in-memory mutation without rollback; persistence writes are not detached |
| F-7 | `RegistryError::PersistenceFailure` is produced only by the test hook; production I/O errors use generic `Io`/`Context` variants (rollback still triggers on any `Err`) |
| B-5 | Cross-process concurrency is not supported or claimed |

## 8. Reconciliation

| Requirement | Status | Evidence |
|---|---|---|
| C-1 shared state per canonical registry file | PASS (source) | `RegistryShared`, `shared_registry_state`, 2 concurrency tests |
| C-1 no rolled-back persistence by another handle | PASS (source) | `test_rolled_back_transition_is_not_persisted_by_other_handle` |
| H-1 rollback on every save-failure mutation | PASS (source) | 6 rollback tests + code inspection |
| F-3 no rollback after the rename commit point | PASS (source) | commit-point handling in `save_snapshot` |
| Deterministic tests, no sleep/timing | PASS | injection + `tokio::join!` only |
| Cancellation mid-save rollback | OPEN (F-6) | documented residual |
| Cross-process concurrency | NOT CLAIMED | documented limitation |
| Runtime app registration | NOT RUNTIME VERIFIED | no Android runtime session |
