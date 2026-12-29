# Package Manager ↔ Application Registry Transaction Design

Milestone: M4.18.9F.9
Date: 2026-12-09
Implementation: `android/mai-package-manager/src/transaction.rs`,
`android/mai-package-manager/src/apk_installer.rs`,
`android/mai-core/src/app_registry.rs`
Status: source implemented; **not compiled and not executed** in this milestone.

## 1. Problem

Two components describe the same Android package:

- The Android package manager (`pm` inside the Waydroid/LXC container) is the
  authority for what is actually installed and at which version.
- `AppRegistry` is the persistent record the launcher reads.

Before F.9 these could diverge:

- The high-level `PackageManager::install` returned success without installing.
- `remove` returned an empty success list.
- `show` returned `PackageInfo::default()`.
- `verify` returned `true` unconditionally.
- No caller connected a successful `pm install` to a Registry entry, and no
  caller reconciled a Registry entry after `pm uninstall`.

F.9 replaces the fabricated success paths with explicit failures and adds a
journaled transaction coordinator.

## 2. Authority rule

> A Registry entry may say `Installed` only after the package manager has
> independently confirmed the exact package.

Consequences:

- Standard output of `pm install` is not sufficient. The coordinator performs a
  separate `is_installed` query.
- When the inspected APK declares a version code, the installed version code
  must match before the Registry is committed.
- Recovery never creates an `Installed` entry from an absent package.
- `reconcile` is conservative: it can remove a stale entry after confirmed
  absence; it never creates an entry.

## 3. Data model

### 3.1 RegisteredApp

`RegisteredApp` now stores `apk_path: Option<PathBuf>` in addition to metadata,
config, runtime info, and `InstallState`.

`InstallState` values used by the transaction layer:

```
NotInstalled | Installing | Installed | Failed(String) | Updating | Uninstalling
```

`Installed` is a claim about package-manager state. `Updating` and
`Uninstalling` are intent markers written before the package manager is
mutated.

### 3.2 App identity

`AppId` is `"{package_name}/{activity_name}"`. When the Inspector cannot
determine an activity, callers pass an empty string. The transaction layer
never guesses an activity.

`commit_fresh_install` preserves the activity name of an existing
failed/not-installed entry for the same package instead of replacing it with an
empty value. If the preserved activity changes the derived `AppId`, the entry is
migrated to the new key in the same critical section.

### 3.3 Unknown metadata

The Inspector's optional fields map to Registry fields as follows:

| APK value | Registry value |
|---|---|
| `version_code: None` | `version_code: 0` |
| `version_name: None` | `version_name: ""` |
| `label: None` | `label: ""` (never the package name) |
| `min_sdk_version: None` | `min_sdk_version: 0` |
| `target_sdk_version: None` | `target_sdk_version: 0` |
| activity unknown | `activity_name: ""` |

Zero and empty string mean unknown; they are not presented as verified facts.

## 4. Components

### 4.1 PackageBackend

An async trait with five operations:

```rust
async fn inspect(&self, apk_path: &Path) -> Result<ApkInspection>;
async fn install(&self, apk_path, inspected_sha256, approved_permissions) -> Result<PackageInfo>;
async fn uninstall(&self, package_id: &str) -> Result<()>;
async fn is_installed(&self, package_id: &str) -> Result<bool>;
async fn installed_version_code(&self, package_id: &str) -> Result<Option<i64>>;
```

`ApkInstaller` is the production implementation. It issues real `pm` commands
through `lxc-attach`; `is_installed` requires an exact package-name match, and
`installed_version_code` parses `dumpsys package` without substituting a default.

The trait exists so fault-injection tests can exercise every failure boundary.
It is not a production mock: no fake backend satisfies a runtime verification
claim.

### 4.2 PackageTransactionManager

State:

- `backend: Arc<dyn PackageBackend>`
- `registry: Arc<AppRegistry>`
- `journal_dir: PathBuf`
- `policy: TransactionPolicy`
- `locks: Mutex<HashMap<String, Arc<Mutex<()>>>>` (per-package, per-instance)

Public operations: `initialize`, `install`, `update`, `uninstall`, `verify`,
`reconcile`, `recover`.

### 4.3 TransactionPolicy

```rust
pub struct TransactionPolicy {
    pub require_verified_signature: bool, // default true
    pub allow_downgrade: bool,            // default false
}
```

`from_config` derives both from `PackageManagerConfig`.
`allowing_unverified_signatures()` is an explicit opt-out for environments with
no verifier; it does not make an unverified APK verified.

### 4.4 Journal

Each in-flight operation writes `<uuid>.json` atomically (`.json.tmp` then
rename) before mutating the package manager:

```rust
pub struct JournalEntry {
    pub transaction_id: Uuid,
    pub operation: TransactionOperation, // Install | Update | Uninstall
    pub package_name: String,
    pub previous: Option<RegisteredApp>, // snapshot before the operation
    pub pending_metadata: Option<AppMetadata>,
    pub pending_config: Option<AppConfig>,
    pub apk_path: Option<PathBuf>,
    pub created_at: SystemTime,
}
```

The journal is an intent record, not a claim of success. It is removed only
after the package manager and Registry reach a consistent state.

## 5. Signature policy

`SignatureVerification` has three states:

```
Unsupported | Invalid(String) | Verified { verifier: String }
```

- `ApkInstaller` has no verifier backend. Its inspections report
  `Unsupported`.
- The default policy rejects `Unsupported` and `Invalid` before any install.
- `TransactionPolicy::allowing_unverified_signatures()` allows `Unsupported`
  but still rejects `Invalid`.
- No code path converts `Unsupported` into `Verified`.

Therefore, with the default policy, installs are intentionally blocked until a
real verifier is integrated. This is fail-closed behavior, not a successful
verification.

## 6. Operation flows

### 6.1 Install

1. Inspect the APK; validate package name, signature policy, and complete
   permission review.
2. Acquire the per-package lock.
3. Re-inspect and require identical package name and SHA-256 (closes the
   inspect-to-install race).
4. Resolve any pending journal for the package; refuse to continue if it is
   unresolved.
5. Require `is_installed == false`.
6. Write the Install journal.
7. `backend.install` with the inspected digest and approved permissions.
8. Independently require `is_installed == true`.
9. If the APK declares a version code, require `installed_version_code` to match.
10. `registry.commit_fresh_install` (refuses duplicate live entries; persists).
11. Remove the journal and return the Registry entry.

Failure handling:

| Observed state | Action |
|---|---|
| Package absent | Remove journal; return original error |
| Package present, Registry not committed | Retain journal; return `TransactionFailed` |
| Package-manager state unknown | Retain journal; return `TransactionFailed` |

### 6.2 Update

1. Inspect and validate as in install.
2. Acquire the per-package lock; re-inspect and check the digest.
3. Resolve pending journals.
4. Require a Registry entry in `Installed` state.
5. Require the package manager to report the package present.
6. Enforce downgrade policy when both version codes are known.
7. Snapshot the previous `RegisteredApp`; write the Update journal.
8. `registry.mark_updating` before touching the package manager.
9. `backend.install`; require presence and version match.
10. `registry.commit_verified_install` (preserves `installed_at`, refuses a
    package-name rewrite, rolls back memory on save failure).
11. Remove the journal.

Failure handling:

| Observed state | Action |
|---|---|
| Package absent | Mark Registry failed; remove journal |
| Previous version still installed | Restore previous snapshot; remove journal |
| Both version codes unknown | Restore previous snapshot; remove journal |
| Any other version reported | Retain journal; require recovery |
| Package-manager query failed | Retain journal |

Rationale for the both-unknown case: version comparison cannot decide which APK
is installed. Restoring the last known-good Registry snapshot is the recorded
conservative choice; the alternative is a Registry entry stuck in `Updating`
forever. This does not claim the old APK bytes are installed.

### 6.3 Uninstall

1. Acquire the per-package lock; resolve pending journals.
2. If the package manager already reports the package absent, remove a stale
   Registry entry if present and return `package_removed: false`.
3. Snapshot the Registry entry; write the Uninstall journal.
4. `registry.mark_uninstalling` if an entry exists.
5. `backend.uninstall`.
6. If the command errored but the package is confirmed absent, continue as
   success.
7. If the package remains present, restore the snapshot and fail.
8. If state is unknown, retain the journal and fail.
9. After confirmed absence, unregister the Registry entry, remove the journal,
   and return `package_removed: true`.

A failed uninstall never reports that the package was removed.

### 6.4 Verify

`verify(package)` compares:

- package-manager presence, and
- Registry state == `Installed`.

It returns `consistent = (pm_installed == registry_installed)`. It does not
claim byte-level or signature-level integrity.

### 6.5 Reconcile

- PM installed: Registry is left unchanged (no entry is fabricated).
- PM absent and Registry claims installed/in-progress: remove the stale entry.
- PM absent and Registry is failed/not-installed: leave it unchanged.

### 6.6 Recovery

`initialize` and `recover` scan `*.json` journals (ignoring `.json.tmp`).
For each entry:

| Journal | PM state | Resolution |
|---|---|---|
| Install | present | Commit Registry from pending metadata, or reconcile an existing entry |
| Install | absent | Remove an active Registry entry; drop journal |
| Update | absent | Mark Registry failed; drop journal |
| Update | pending version installed | Commit pending metadata |
| Update | previous version installed | Restore previous snapshot |
| Update | both version codes unknown | Restore previous snapshot |
| Update | other version | Leave unresolved |
| Uninstall | present | Restore previous snapshot |
| Uninstall | absent | Remove active Registry entry |
| Any | PM query error | Leave unresolved |

Unresolved journals are reported and retained. `ensure_no_pending_transactions`
runs before every new install/update/uninstall for the same package, so a
caller that skips `initialize` still cannot stack a second intent on top of an
unresolved one.

## 7. Registry persistence

- `save()` serializes the map snapshot under a dedicated `save_lock`, writes to
  `.tmp`, then renames. This prevents out-of-order writes from dropping a newer
  snapshot within one `AppRegistry` instance.
- New state-changing helpers roll the in-memory map back when `save()` fails:
  `commit_fresh_install`, `commit_verified_install`, `restore_snapshot`,
  `mark_updating`, `mark_uninstalling`.
- `commit_verified_install` preserves the original `installed_at`; an update is
  not a fresh installation.
- `commit_verified_install` refuses to change the package name under an
  existing `AppId`.
- `restore_snapshot` refuses a snapshot with an empty package name and refuses
  to overwrite a different package at the same `AppId`.

## 8. Concurrency

- Operations on the same package in one `PackageTransactionManager` are
  serialized by a per-package async mutex.
- Two managers — same process or separate processes — do **not** serialize.
  There is no filesystem lock.
- Supported deployment: one coordinator per journal directory.
- The Registry `save_lock` is also per instance. Cross-instance persistence
  ordering is not guaranteed; a single Registry owner is assumed.

## 9. Tests authored (not run)

`transaction.rs` contains fault-injection tests covering:

- install commits only after package-manager confirmation;
- default policy fails closed on unsupported signature verification;
- install failure leaves no `Installed` entry;
- an unconfirmed install leaves no `Installed` entry and closes its journal;
- registry conflict after install retains the journal;
- duplicate install does not overwrite;
- concurrent installs: exactly one succeeds, the other is rejected;
- update commits a new version;
- downgrade rejected;
- failed update restores the previous snapshot;
- failed/unconfirmed uninstall restores or preserves Registry state;
- uninstall when already absent reconciles the Registry;
- an unresolved pending journal blocks a new operation and is retained;
- a resolvable pending journal is cleared before a new install;
- recovery for interrupted install/update/uninstall;
- recovery refuses to guess an unknown version;
- recovery restores the snapshot when both version codes are unknown;
- verify/reconcile detect and fix a stale entry.

`apk_installer.rs` contains parser tests for package lists, runtime SDK, and
installed version codes. `app_registry.rs` contains registry tests.

**None of these tests has been compiled or executed.** See
`VERIFICATION_LOG.md`.

## 10. Known limitations

1. No APK signature verifier; default transactions fail closed.
2. No activity/task extraction from the APK manifest in the transaction path;
   activity is preserved from an existing entry or left empty.
3. Journal recovery is conservative but not a distributed transaction: a crash
   between `pm` mutation and journal write/removal always leaves either an
   absent package or a retained journal, never a silent Registry success.
4. No filesystem-level lock across processes or manager instances.
5. No split-APK support (documented in `apk_installer.rs`).
6. `AppRegistry` and `pm` state are not atomically committed together; the
   journal narrows the window but cannot eliminate it.
7. No runtime backend, container, kernel, BinderFS, or VM operation was
   performed in F.9; Android-side behavior is unverified.
8. The high-level `PackageManager` pipeline remains unimplemented and now fails
   closed; the transaction manager is the supported path.
9. Registry mutation and persistence are not one critical section across
   *different* packages. `save()` snapshots the map under `save_lock`, so writes
   cannot land out of order. However, if package A's save persists a snapshot
   that already contains package B's mutation, and B's own save then fails and
   rolls B back in memory, B's rollback cannot undo the state A persisted. The
   journal still prevents a false `Installed` claim for B's package-manager
   transaction, and recovery reconciles it, but cross-package persistence is
   not atomic. The supported deployment assumes one Registry owner.
