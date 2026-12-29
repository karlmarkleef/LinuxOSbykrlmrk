# M4.18.9F.11 - Implementation Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope and method

F.11 implements the F.10 remediation items:

- F.11A: Registry atomicity/rollback/durability, APK low-level bypass
  closure, real APK signature verification (or explicit blocker).
- F.11B: permission policy fixes, revoke semantics, permission
  persistence, Android permission mapping corrections, capability
  isolation, lifecycle correctness, dropped-future fix.
- F.11C: workspace Clippy cleanup without weakening lint
  configuration.

All work was performed offline against the existing H:-resident toolchain
and Cargo cache. No dependency was added that was not already cached.
No `cargo fetch`, no downloads, no commits, no resets.

## 2. Registry atomicity (A1/A2/A3)

Files: `android/mai-core/src/app_registry.rs`.

- The save lock was renamed `save_lock` -> `persist_lock` (single lock
  ordering: persist lock -> registry write lock).
- `save()` was split into `save_snapshot()` (no lock; snapshots the map
  and replaces the file durably).
- Every mutating registry method acquires `let _persist =
  self.persist_lock.lock().await;` before mutating and calls
  `save_snapshot()`, so a mutation and its persistence are one critical
  section and a concurrent save cannot persist a mutation that is later
  rolled back.
- Methods that previously persisted without rollback on failure
  (`update_install_state`, `record_launch`, `set_runtime_available`,
  `update_runtime_info`, `update_metadata`, `update_config`,
  `sync_from_runtime`, `mark_installed`, `mark_install_failed`,
  `mark_installing`, `unregister`) now restore the previous in-memory
  state when the save fails.
- `save_snapshot()` writes to a temporary file, `sync_all`s the file,
  renames over the destination, and `sync_all`s the parent directory.
  The previous valid file is preserved if any step fails.

## 3. Transaction journal durability (A3)

File: `android/mai-package-manager/src/transaction.rs`.

`write_journal` now writes the journal to a temporary file, `sync_all`s
the file, renames it into place, and syncs the parent directory.

## 4. APK bypass closure (A4)

File: `android/mai-package-manager/src/apk_installer.rs`.

The low-level public entry points were demoted to `pub(crate)`:

- `install_apk`
- `install_apk_after_permission_review`
- `install_apk_after_permission_review_checked`
- `update_package`
- `update_package_after_permission_review`

No external caller was found, so no caller updates were required. The
only public installation/update path is the journaled transaction path
(`PackageTransactionManager` / `PackageBackend` implementations), which
performs the signature-policy checks before mutating the registry.

## 5. Permission policy (B1/B2/B3)

Files: `android/mai-security-manager/src/permissions.rs`,
`android/mai-security-manager/src/lib.rs`.

- `Permission::android_name` mappings were corrected:
  `NotificationAccess` -> `org.marklinux.mai.permission.NOTIFICATION_LISTENER`,
  `BluetoothAccess` -> `org.marklinux.mai.permission.BLUETOOTH`,
  `UsbAccess` -> `org.marklinux.mai.permission.USB`,
  `VpnAccess` -> `org.marklinux.mai.permission.VPN`.
- `PermissionManager::initialize` seeds an explicit policy for every
  known permission (`all_permissions()`), so defaults cannot drift from
  the `is_dangerous()` classification.
- Least-privilege defaults: only `NetworkAccess` and `AudioPlayback`
  are default-granted. Dangerous permissions and the remaining
  host-integration permissions (`AudioCapture`, `ClipboardAccess`,
  `WaylandSurface`, `WaylandInput`, `NotificationAccess`,
  `BluetoothAccess`, `UsbAccess`, `VpnAccess`) are default-deny and
  require explicit user consent.
- `revoke_permission` now records an explicit deny (creating the
  per-app entry if needed), so revoking a default grant works and
  revocation takes effect in `check_permission`.
- `SecurityManager::str_to_permission` now returns `Option<Permission>`;
  unknown permission strings produce `SecurityError::PolicyViolation`
  instead of silently mapping to `Camera`.

## 6. Permission persistence (B2)

`PermissionManager` gained:

- a storage `path` (default `$XDG_DATA_HOME`-based, overridable via
  `with_storage_path`),
- `save()` (atomic durable replacement: temp file, `sync_all`, rename,
  parent directory `sync_all`),
- `load()` (restores the persisted `app_permissions` and
  `default_policies`; a missing file is not an error),
- `initialize()` calls `load()` and then seeds default policies for
  permissions missing from the persisted state.

`grant_permission`, `revoke_permission`, `set_permission`, `set_policy`
and `revoke_all_permissions` now persist after the mutation and roll
back the in-memory change if the save fails.

## 7. Capability isolation (B4)

- `CapabilityManager::get_app_capabilities` no longer returns an
  implicit capability set; it returns an empty set (capabilities are
  process-scoped and must be granted explicitly).
- `SeccompManager::get_filter_for_app` resolves the filter scoped to
  `app_id` instead of returning the global `"default"` filter.
- `SandboxManager::get_sandbox_info` resolves the sandbox scoped to
  `app_id` (via a new `sandbox_handle_to_info` helper also used by
  `get_info`).

## 8. Lifecycle (B5)

File: `android/mai-core/src/lib.rs`.

`AppState::can_transition_to` is now defined as
`self.valid_next_states().contains(&new_state)`, so the transition
rules have a single source of truth. The `valid_next_states` table
preserves the original transition superset so existing recovery paths
keep working: `Resuming -> Paused` (used to roll back a failed resume)
and `Crashed -> {Stopped, Starting, Stopping, Running}`.

File: `android/mai-window-bridge/src/window_manager.rs`.

The spawned subscription task now awaits
`HyprlandIPC::subscribe(...)` instead of dropping the future, so the
subscription command is actually sent.

## 9. Automated cleanup (F.11C, part 1)

`cargo fix --workspace --all-targets` and repeated
`cargo clippy --fix --workspace --all-targets` were run. This removed
machine-applicable findings (unused imports/variables where safe,
redundant parentheses, empty lines after doc comments, etc.) across the
workspace. A manual pass also renamed clearly-unused bindings to
`_`-prefixed names and removed a few dead imports. All workspaces
compile and all tests pass after these changes.

## 10. Not done / BLOCKED

See `REMAINING_BLOCKERS.md` and the individual reports.
