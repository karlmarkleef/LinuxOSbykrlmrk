# M4.18.9F.12 - Permission Security Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope

F.12 closes the remaining permission findings from F.10/F.11:

- persistence must be atomic with the in-memory mutation (save-failure
  rollback, no partially applied grant/revoke/policy change);
- corrupt persisted state must fail closed;
- permission-name resolution must be complete and fail closed;
- no unknown/unsupported name may alias `Camera` or another permission;
- alias and canonical spellings must identify the same modeled permission
  (supplementary audit F-5);
- load/initialize must not race mutation+save (supplementary audit F-4).

Files: `android/mai-security-manager/src/permissions.rs`,
`android/mai-security-manager/src/lib.rs`.

## 2. Persistence atomicity

`PermissionManager` owns a per-instance `tokio::sync::Mutex<()>`
`persist_lock`.

- `save()` acquires the lock and calls private `save_snapshot()`.
- `grant_permission`, `revoke_permission`, `set_permission`, `set_policy`,
  and `revoke_all_permissions` hold the lock across mutation + save.
- If save fails, each method restores the previous per-app entry (or the
  previous policy table) and returns `SecurityError::PersistenceError`.
- `initialize()` holds the lock across `load_snapshot()` + default seeding;
  public `load()` holds the lock around `load_snapshot()`. A concurrent
  mutation+save can no longer be overwritten by a load (F-4).
- The durable write path is preserved (temp file, `sync_all`, rename,
  parent-directory `sync_all`). The rename is the commit point: a
  post-rename directory-sync failure is a warning, not a save error, so the
  caller never rolls back memory that already matches disk (F-3).

The F.12 `await_holding_lock` Clippy finding was fixed by scoping the
`std::sync::RwLock` guard in a block before the async save; the async persist
lock is held across the critical section by design.

## 3. Fail-closed name resolution

`ALL_PERMISSIONS: [Permission; 32]` and `Permission::from_name()` were added.
`SecurityManager::str_to_permission` now delegates to it.

Accepted:

- lowercase API aliases: `camera`, `microphone`, `location`,
  `read_contacts`, ..., `network`, `bluetooth`, `usb`, `vpn`;
- legacy aliases kept for compatibility: `sms` -> `SendSms`,
  `storage` -> `WriteExternalStorage`;
- exact canonical `android_name()` values (for example
  `android.permission.CAMERA`,
  `org.marklinux.mai.permission.USB`).

Aliases and canonical names resolve to the same variant. Three aliases were
made consistent in F.12 (F-5):

| Alias | Before | After (same as canonical) |
|---|---|---|
| `fine_location` | `FineLocation` | `Location` |
| `record_audio` | `RecordAudio` | `Microphone` |
| `contacts` | `Contacts` | `ReadContacts` |

Rejected with `PolicyViolation("unknown or unsupported permission: ...")`:

- empty string;
- unknown strings;
- real Android permissions that MAI does not model
  (for example `read_phone_state`);
- non-canonical case variants.

Unmodeled permissions are never mapped to a different modeled permission.
Policy storage is not runtime enforcement; this report makes no runtime
enforcement claim.

## 4. Corrupt-file behavior

`initialize()` propagates a deserialization error and does not seed permissive
defaults over a corrupt file. `load()`/`load_snapshot()` fail without mutating
the in-memory state. A fresh manager pointed at a corrupt file fails closed.

## 5. Tests added (10)

`permissions.rs`:

1. `permission_names_resolve_fail_closed` - aliases/canonical names resolve;
   invalid and unmodeled names return `None`.
2. `every_modeled_permission_resolves_from_its_canonical_name` - all 32
   permissions round-trip through `android_name()`.
3. `aliases_resolve_to_the_same_variant_as_their_canonical_name` - alias and
   canonical pairs resolve identically; the three formerly divergent aliases
   are locked to their canonical variant.
4. `save_failure_rolls_back_grant_without_touching_the_file` - injected save
   failure rolls back memory; the last durable JSON is unchanged; retry
   persists.
5. `save_failure_rolls_back_revoke_of_a_default_grant` - failed revoke keeps
   the default grant in memory and after restart.
6. `save_failure_rolls_back_revoke_all` - every permission restored after a
   failed `revoke_all_permissions`.
7. `save_failure_rolls_back_policy_change` - policy change rolls back in
   memory and on disk.
8. `corrupt_permission_file_is_rejected_without_mutating_memory` - `load`
   fails; in-memory state intact; fresh `initialize` fails closed.

`lib.rs`:

9. `unknown_or_unsupported_permission_strings_fail_closed` - including
   `read_phone_state`.
10. `known_permission_strings_resolve_to_the_same_permission` - alias and
    canonical forms.

The existing restart test also verifies that a revoked `AudioPlayback`
permission stays revoked.

## 6. Results

`cargo test -p mai-security-manager --lib --locked --offline`: 15 passed,
0 failed (was 5 before F.12; +10).

## 7. Residual limitations (documented, not fixed)

| ID | Limitation |
|---|---|
| F-6 | Dropping the future during an `await` inside `save_snapshot` leaves the in-memory mutation without rollback; persistence writes are not detached |
| F-7 | `SecurityError::PersistenceError` is produced only by the test hook; production I/O errors use generic I/O variants (rollback still triggers on any `Err`) |

## 8. Reconciliation

| Requirement | Status | Evidence |
|---|---|---|
| Mutation + save atomicity | PASS (source) | persist lock; 4 save-failure tests |
| Save-failure rollback | PASS (source) | grant/revoke/revoke-all/policy tests |
| Load/initialize synchronization | PASS (source) | persist lock in `initialize` and `load` |
| Post-rename sync is not a failed save | PASS (source) | rename commit point + warning path |
| Corrupt file fails closed | PASS (source) | corrupt-file test |
| Unknown/unmodeled names fail closed | PASS (source) | resolver tests in both modules |
| Alias/canonical consistency | PASS (source) | consistency test |
| Default least-privilege policy (F.11) | PASS (source) | existing policy tests |
| Cancellation mid-save rollback | OPEN (F-6) | documented residual |
| Android runtime permission enforcement | NOT RUNTIME VERIFIED | no runtime session |
