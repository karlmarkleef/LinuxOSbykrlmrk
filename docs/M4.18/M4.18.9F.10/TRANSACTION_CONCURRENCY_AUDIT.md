# M4.18.9F.10 — Transaction Concurrency Audit

Date: 2026-12-10
Scope: `android/mai-package-manager/src/transaction.rs`,
`android/mai-core/src/app_registry.rs`,
`android/mai-core/src/app_registry.rs` save/rollback paths,
`android/mai-core/src/app_lifecycle.rs`.
Read-only source audit. No Rust source was modified.

## 1. Method

- Read the transaction flow (install/update/uninstall/recover) and the registry
  mutation/save/rollback code.
- Derived the interleaving by hand from the lock/scheduling structure; it was
  not reproduced by a running test (no new tests were added in F.10).
- Baseline evidence for the Clippy side is in `CLIPPY_TRIAGE.md`.

## 2. Invariant-by-invariant verdicts

| # | Invariant | Verdict | Evidence |
|---|---|---|---|
| 1 | Package Manager (PM) is the source of truth for actual installed state | PASS (high-level paths) | `install`/`update`/`uninstall` confirm PM state before registry commit: install confirms `is_installed` at transaction.rs:918 before `commit_fresh_install`; update confirms at transaction.rs:954; uninstall confirms absence at transaction.rs:640-655. |
| 2 | Registry never claims Installed before PM confirmation | PASS | `commit_fresh_install`/`commit_verified_install` are the only paths that set `Installed`, and both require a prior PM confirmation in the transaction flow. |
| 3 | Journal written before any PM mutation | PASS | install: journal written at transaction.rs:421-431, PM install invoked at transaction.rs:912-914; update: journal at 527-537, `mark_updating` at 539-542, PM install at 951; uninstall: journal at 598-608, `mark_uninstalling` at 610-615, PM uninstall at 617. |
| 4 | Journal removed only when PM and Registry agree | Mostly PASS | Install: removed only after registry reports `Installed` (transaction.rs:438-440). Update success: removed after `perform_update` Ok (transaction.rs:554-555) with registry commit inside perform_update (transaction.rs:936-966). Uninstall: removed only after PM absence confirmed (transaction.rs:640-655) and registry entry removed (657-670). Update failure keeps the journal in uncertain-version/query-error paths (transaction.rs:1124-1132). |
| 5 | Failed install leaves no Installed record | PASS | `handle_install_failure` (transaction.rs:1040-1057) removes the journal when PM says absent; if PM says present, the journal is retained for recovery. Registry insert happens only after PM confirmation (transaction.rs:918-938). |
| 6 | Failed update restores the previous state | Partially PASS | `handle_update_failure` (transaction.rs:1059-1134) restores the snapshot via `restore_snapshot` when PM still reports the old version (1097-1108), or when both version codes are unknown (1109-1123). It cannot restore when the installed version is neither old nor new (1124-1128, journal retained). |
| 7 | Downgrade rejected by policy | PASS | Downgrade check at transaction.rs:510-524; `allow_downgrade: false` by default (transaction.rs:227-233). Fail-open: when either version code is unknown, the check is skipped with only a `warn!` (transaction.rs:519-522). |
| 8 | Uninstall confirms the package is really gone | PASS | absence is confirmed at transaction.rs:640-655 before the registry entry is removed (657-670). |
| 9 | Unknown state is never interpreted as success | PARTIAL | `verify_installed_version` (transaction.rs:976-996) returns `Ok(())` when the PM reports no version code (`None`), so an install/update can commit registry metadata whose version code was never confirmed by the PM. The downgrade check is likewise skipped when a version code is unknown (transaction.rs:519-522). |
| 10 | Recovery never destroys the last known-good state | Mostly PASS | Recovery uses journal `previous` snapshots; install recovery removes entries only when PM confirms absence (transaction.rs:1194-1200); update recovery restores the previous snapshot when the PM version matches the old code or when both codes are unknown (transaction.rs:1244-1271). Risk: when both version codes are unknown and the update actually completed, recovery restores the previous metadata even though the PM has the new version (transaction.rs:1262-1271). |

## 3. Cross-package persistence race (high severity)

### 3.1 Code structure

- Registry mutations take the in-memory write lock, mutate, then release it and
  call `save()` (e.g. `mark_updating`, app_registry.rs:717-732;
  `commit_verified_install`, app_registry.rs:858-895).
- `save()` takes a separate `save_lock`, snapshots the whole map, writes a temp
  file and renames it (app_registry.rs:378-407).
- Rollback on save failure re-acquires the write lock and reinserts the
  previous entry (app_registry.rs:727-731 for `mark_updating`;
  app_registry.rs:818-826 for `commit_fresh_install`;
  app_registry.rs:890-893 for `commit_verified_install`).
- The rollback runs in the caller *after* `save()` has returned, i.e. outside
  the `save_lock` critical section.
- `save_lock` only serializes snapshots/writes; it does not cover the
  mutation → rollback window.

### 3.2 Precise interleaving

Notation: `A→Updating` means "package A's registry entry state changed to
`Updating`"; rollback means memory restored to the previous entry.

1. Package A (update flow) calls `registry.mark_updating(A)`:
   - acquires `apps` write lock, sets A to `Updating`
     (app_registry.rs:718-724), drops the lock.
2. Package B (install flow) calls `registry.commit_fresh_install(B)`:
   - inserts B with `Installed`, drops the lock (app_registry.rs:839-843).
3. Package A calls `save()`:
   - acquires `save_lock`, snapshots the map containing
     `A=Updating, B=Installed-new` (app_registry.rs:383-390), then the
     temp-file write fails (e.g. disk full) and `save()` returns `Err`
     (app_registry.rs:396-398).
4. Package B calls `save()`: blocks on `save_lock` (app_registry.rs:383).
5. Package A's task resumes and executes the rollback
   (app_registry.rs:727-731): re-acquires the `apps` write lock and restores
   A's entry to the previous state.
6. Package B's task acquires `save_lock` and snapshots the map again.
   If step 5 happened first, B's snapshot has the rolled-back A; if B's
   task ran between step 3 and 5 (a scheduling hole: A's rollback has not
   executed yet), B's snapshot contains `A=Updating`.

Failure mode (the bug): if B's snapshot in step 6 happens before A's rollback
in step 5, the registry **file on disk contains `A=Updating` even though A's
in-memory entry was rolled back**. Disk and memory diverge: disk claims a
mid-update state for A, memory has A back to the previous state. On registry
load (startup), the persisted `A=Updating` is loaded as-is.

Why the journal does not recover it: for the update flow, the journal is
written at transaction.rs:527-537, then `registry.mark_updating` is called at
transaction.rs:539. When `mark_updating` fails (its `save()` fails), the
transaction removes the journal at transaction.rs:539-541. So the journal no
longer exists to describe A's intended update; recovery has nothing to
restore A to the last known-good state. The disk entry stays `Updating`
forever (nothing scans for transitional states at load; `recover()` only
processes journal files, transaction.rs:780-825).

Same structure affects `mark_uninstalling` (app_registry.rs:736-752) and the
uninstall path (transaction.rs:610-614, journal removed on `mark_uninstalling`
failure). And `commit_fresh_install`'s rollback (app_registry.rs:818-826)
has the same hole: another package's save can persist the not-yet-rolled-back
`Installed` entry.

### 3.3 On-disk and in-memory consequences

- Disk can contain registry entries that memory no longer has (or vice versa:
memory can contain a mutation that was never persisted, if the disk write
failed but the mutation stayed).
- A persisted `Updating`/`Uninstalling`/`Installing` entry for a package that
  the transaction already reported as failed; recovery cannot fix it because
  the journal was deleted.
- The registry is a cache; the PM remains the source of truth, but the registry
  UI/launcher reads from the registry, so a wrong persisted state can drive
  incorrect launch/verify decisions.

### 3.4 Does the journal recover every case?

No. The journal only covers crash/interruption windows between
"journal written" and "journal removed". It does not cover:
- registry save failures (the journal is removed as soon as the registry
  mutation API returns an error, even though the mutation may have been
  persisted by a concurrent save).
- registry load of a transitional state (nothing scans for it).

### 3.5 Minimal fix design (design only)

Restructure the registry mutation + persistence into a single critical
section:

Option A (recommended): make every mutating registry API hold the
`apps` write lock across the mutation *and* the save. I.e., call
`save()` while still holding the write guard; `save()` then snapshots from
the map that is still locked (it can reuse the same lock or take the write
lock itself). The rollback then also happens under the write lock, before
any other task can snapshot. This removes the need for `save_lock` for
consistency (it can remain as a write-ordering guard). Concretely:
- `mark_updating`/`mark_uninstalling`/`update_install_state`/...
  acquire the write lock, mutate, persist, and only then drop; on persist
  error, restore the previous entry while still holding the lock and return
  the error.
- `commit_fresh_install`/`commit_verified_install`/`restore_snapshot`/
  `unregister`/`register` follow the same pattern.

Option B: add a single global persist mutex held across mutation→save→
rollback in every mutating API.

Option A is minimal because `save()` already snapshots under `apps` read
lock; holding the write lock across save just changes who holds it.

### 3.6 Regression tests needed

1. Fault-inject a registry save failure (e.g., make the registry directory
   read-only or inject a save failure) in `mark_updating`; concurrently
   call another package's `commit_fresh_install`; assert that the on-disk
   registry (read back via a fresh `AppRegistry` load) contains no
   transitional state for the failed package.
2. Assert that when `mark_updating`'s save fails, the in-memory map is
   restored *before* any other task's save can snapshot; with Option A
   this is guaranteed by lock ordering.
3. For `update_install_state`, `update_metadata`, `update_config`,
   `sync_from_runtime`, `unregister`: assert that on save failure the
   in-memory map is unchanged (currently it is not).
4. Crash-recovery test: simulate a disk containing a transitional state and
   assert `recover()`/load behavior.

## 4. Other registry mutation/save asymmetry findings

Several registry APIs mutate under the write lock, drop it, then `save()`
with `?` (no rollback on save failure):

- `update_install_state` (app_registry.rs:552-575)
- `update_metadata` (app_registry.rs:626-639)
- `update_config` (app_registry.rs:641-656)
- `sync_from_runtime` (app_registry.rs:659-675)
- `unregister` (app_registry.rs:940-952)

For each, a save failure returns `Err` but leaves the in-memory map mutated,
so memory diverges from disk. The `commit_*`/`mark_*` paths have explicit
rollback; these do not. Same root cause as §3.

## 5. Durability gap

`save()` (app_registry.rs:394-403) and `write_journal`
(transaction.rs:1322-1336) use temp-file + rename without `fsync` of the temp
file or the parent directory. Ordering is guaranteed in the page cache, but
power loss can lose or corrupt the registry or journals. The doc comments
call the journal "durable" (transaction.rs:265-266), which is not proven.

## 6. Summary

- The cross-package persistence race is real (disk can persist a
  rolled-back transitional mutation; journal cannot recover it because the
  journal is removed when the registry mutation API fails).
- Several registry mutation APIs have no rollback on save failure.
- Durability (fsync) is not implemented for registry or journal writes.
- These findings have no code or test changes in F.10; they require F.11
  (see `REMEDIATION_PLAN.md`).
