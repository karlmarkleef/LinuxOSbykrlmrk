# M4.18.9F.11 - Registry Atomicity Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope

F.11A required that Registry mutation and persistence be atomic with
respect to other package mutations, that a concurrent save cannot
persist a mutation that another operation has rolled back, that a
single consistent lock ordering exists, that memory and disk converge
to the same committed snapshot, and that the journal recovery
guarantees are preserved. Files: `android/mai-core/src/app_registry.rs`,
`android/mai-package-manager/src/transaction.rs`.

## 2. Changes

### 2.1 Lock rename

`save_lock` was renamed to `persist_lock` (one lock, one ordering:
persist lock first, then the registry write lock).

### 2.2 `save()` split

`save()` was split into:

- `save_snapshot()` - snapshots the in-memory map and replaces the
  registry file on disk. It does not take the persist lock.
- Mutating methods acquire the persist lock before mutating and call
  `save_snapshot()` while still holding it.

### 2.3 Rollback on persistence failure

Methods that previously mutated memory and then persisted without any
rollback (`update_install_state`, `record_launch`, `set_runtime_available`,
`update_runtime_info`, `update_metadata`, `update_config`,
`sync_from_runtime`, `mark_installed`, `mark_install_failed`,
`mark_installing`, `unregister`) now restore the previous
in-memory state when `save_snapshot()` fails, so memory and disk
converge to the same committed snapshot.

`register`, `commit_fresh_install`, `commit_verified_install` and
`restore_snapshot` keep the insert/remove/commit/restore changes
rolled back on save failure as well.

### 2.4 Durability

`save_snapshot()` writes the serialized registry to a temporary file,
`sync_all`s the file, renames the temporary file over the registry
path, and `sync_all`s the parent directory. If any step fails, the
previous registry file remains in place.

### 2.5 Journal durability

`write_journal` (transaction.rs) received the same treatment: write
to a temporary file, `sync_all`, rename, parent directory `sync_all`.

## 3. Concurrency design

- Single ordering: `persist_lock` -> registry write lock. No method
  takes the registry write lock and then the persist lock, so no
  deadlock is possible.
- A mutation and its persistence are one critical section: while a
  method holds `persist_lock`, no other mutation or save can interleave,
  so a save cannot persist a mutation that a rollback is about to undo.

## 4. Tests

Existing registry tests pass (34 mai-core lib tests, including
`app_registry::tests::*`). The deterministic concurrency tests listed
in the milestone (A1 test cases 1-7) were not added in this milestone;
that is a remaining gap, recorded in `REMAINING_BLOCKERS.md`.

## 5. Known limitation (pre-existing)

Cross-package persistence is not atomic: a registry save performed by
one package can interleave with another package's registry save.
The per-registry persist lock only serializes saves within one
registry instance.

## 6. Transaction recovery edge cases (B6, reviewed)

Behavior verified by source review and existing transaction tests
(23 transaction tests, 17 APK-installer tests; all pass):

- Both-unknown version codes: the last known-good snapshot is
  restored (no unproven assumption is fabricated).
- Unknown PM response: the journal is retained (not removed) so a
  later reconciliation can complete the operation.
- Version comparison and downgrade rejection are enforced before
  commit.
- Pending journals are resolved or blocked before a new operation
  (`ensure_no_pending_transactions`).
- Update completed but response lost: the registry reflects the
  committed update; the stale journal is discarded only after PM
  and Registry agree.
- Uninstall completed but response lost: same rule, the registry
  reflects the removal only after PM and Registry agree.
