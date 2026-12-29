# F.13 Cross-Process Registry

Milestone: M4.18.9F.13 (Task F)
Status: **REGISTRY CROSS-PROCESS LOCKING IMPLEMENTED AND MULTI-PROCESS TESTED; JOURNAL/PACKAGE COORDINATION NOT CROSS-PROCESS**

This report describes the cross-process behavior of the application Registry,
what the multi-process test proves, and what remains unsupported.

---

## 1. Design

`AppRegistry` state is shared per canonical registry directory inside one
process (`mai-core/src/app_registry.rs:402-434`). That in-process sharing is
**not** cross-process safety on its own.

Cross-process safety uses an OS advisory lock on `<registry>.lock`:

- `RegistryFileLock` opens/creates the lock file and calls
  `std::fs::File::lock()` inside `spawn_blocking`
  (`app_registry.rs:385-400`, `:575-603`). `File::lock` is stable in Rust 1.89;
  no new dependency was added.
- The lock is released when the file handle is dropped or explicitly unlocked;
  the lock file itself is not deleted (avoiding an unlink/recreate race).
- `begin_mutation` (`:608-616`) orders:
  1. in-process `persist_lock`;
  2. cross-process `File::lock`;
  3. unconditional `load()` from disk;
  4. mutate and save;
  5. rename (commit), parent sync.
- Unconditional reload before every write prevents a process from overwriting
  another process's committed entries with a stale in-memory map.
- `reload()` (`:567-573`) takes both locks before re-reading, for explicit
  convergence after another process wrote.
- `ensure_synced` (`:620-640`) reloads on read if a cancelled save could not
  roll back synchronously.

## 2. Multi-process test

`registry_cross_process_writes_merge` (`app_registry.rs:2528-2580`):

1. Parent creates a registry in a temp directory.
2. Parent spawns the same test executable as a child with
   `--ignored --exact app_registry::tests::registry_child_writer` and
   `MAI_REGISTRY_CHILD_DIR` pointing at the same directory
   (`:2532-2545`).
3. Child registers 10 apps (`registry_child_writer`, `:2508-2526`).
4. Parent concurrently registers 10 different apps (`:2547-2554`).
5. Parent waits for the child, calls `reload()`, and asserts all 20 entries are
   present (`:2556-2580`).

This is a real two-process test, not an in-process mutex simulation. A lost
update would yield fewer than 20 entries. The test passed in the F.13 test run
(see `REGRESSION_TEST_RESULTS.md`). The child helper is `#[ignore]` so normal
test runs do not execute it standalone; the parent invokes it explicitly.

Environment: WSL2 `MarkLinuxBuildTools`, temp directory on ext4 under `/tmp`.
The production target filesystem (Arch Linux root) was not runtime-tested.

## 3. What is proven

- Two processes using the public mutation APIs against the same registry
  directory do not lose each other's committed entries.
- The OS lock serializes the read-modify-write section.
- A process that acquired the lock observes the latest persisted snapshot
  before mutating.
- In-process handles for the same directory share state and the persist lock.

## 4. What is not proven / unsupported

- **F-1 (Medium, deployment constraint):** the package transaction
  coordinator (`PackageTransactionManager`) is **not** cross-process
  coordinated. Its `package_lock` is an in-process `tokio::sync::Mutex`
  (`transaction.rs:1501-1507`), and its journal recovery assumes one
  coordinator per journal directory. Running two coordinators against the same
  journal directory can race on journal files. The deployment contract is one
  package-manager process per journal directory; this is documented, not fixed.
- **F-2 (Low):** the permission manager persists with an in-process
  `persist_lock` only (`mai-security-manager/src/permissions.rs`), with no OS
  file lock. Two processes writing the same permissions file can lose updates.
  Permissions are currently a single-service concern; cross-process locking is
  deferred.
- **F-3 (Low):** `ensure_synced` can serve stale reads if the reload itself
  fails (it logs and keeps `needs_reload`). Writes still fail closed because
  `begin_mutation` reloads first.
- **F-4 (Info):** advisory locks depend on filesystem semantics (local ext4/
  btrfs expected). NFS/DrvFs lock behavior was not validated for production;
  the WSL test used ext4.
- **F-5 (Info):** crash/power-loss durability depends on the atomic rename plus
  parent-directory sync. The parent-sync failure is surfaced as a typed
  post-commit error; no power-loss injection test was run.

## 5. Verdict

| Question | Answer |
|---|---|
| Is the in-process mutex claimed as cross-process safety? | **No** |
| Does the Registry use a real cross-process lock? | **Yes** (`File::lock`) |
| Is there a two-process regression test? | **Yes**, `registry_cross_process_writes_merge` |
| Are lost updates prevented in the tested scenario? | **PASS** |
| Is journal/package coordination cross-process safe? | **NO — documented constraint F-1** |
| Is permission persistence cross-process safe? | **NO — documented F-2** |
| Production filesystem/runtime validation | **NOT RUNTIME VERIFIED** |
