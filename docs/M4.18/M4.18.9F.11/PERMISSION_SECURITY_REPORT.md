# M4.18.9F.11 - Permission Security Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope

F.11B required least-privilege permission defaults, real revoke
semantics, permission persistence, corrected Android permission
mappings, and capability isolation.

Files: `android/mai-security-manager/src/permissions.rs`,
`android/mai-security-manager/src/lib.rs`,
`android/mai-security-manager/src/capabilities.rs`,
`android/mai-security-manager/src/seccomp.rs`,
`android/mai-security-manager/src/sandbox.rs`,
`android/mai-security-manager/src/selinux.rs`.

## 2. Permission mappings (B3)

`Permission::android_name` mappings were corrected:

- `NotificationAccess` -> `org.marklinux.mai.permission.NOTIFICATION_LISTENER`
  (the Android name `android.permission.BIND_NOTIFICATION_LISTENER_SERVICE`
  was replaced by the MAI capability name).
- `BluetoothAccess` -> `org.marklinux.mai.permission.BLUETOOTH`
  (`android.permission.BLUETOOTH` is a deprecated alias).
- `UsbAccess` -> `org.marklinux.mai.permission.USB`
  (`android.permission.USB_PERMISSION` does not exist).
- `VpnAccess` -> `org.marklinux.mai.permission.VPN`
  (`android.permission.BIND_VPN_SERVICE` does not exist).

The remaining standard Android permissions keep their correct
`android.permission.*` names.

## 3. Default policy (B1)

`PermissionManager::initialize` now seeds an explicit policy for
every known permission via `all_permissions()`, so the seeded table
cannot drift from the `is_dangerous()` classification.

Least-privilege defaults:

- Default-granted: `NetworkAccess`, `AudioPlayback` only.
- Default-deny (require explicit user consent): all dangerous
  permissions (Camera, Microphone, Location, FineLocation,
  CoarseLocation, ReadContacts, WriteContacts, ReadCallLog,
  WriteCallLog, ReadSms, SendSms, ReceiveSms, Read/WriteExternalStorage,
  ReadMediaImages, ReadMediaVideo, ReadMediaAudio, RecordAudio,
  BodySensors, Phone, Calendar, Contacts) and the remaining
  host-integration permissions (AudioCapture, ClipboardAccess,
  WaylandSurface, WaylandInput, NotificationAccess, BluetoothAccess,
  UsbAccess, VpnAccess).

## 4. Revoke semantics (B2)

`revoke_permission` now records an explicit per-app deny (creating
the entry if the permission was not previously recorded), so revoking
a default-granted permission works and `check_permission` reflects
the deny after restart.

`grant_permission`, `revoke_permission`, `set_permission`,
`set_policy` and `revoke_all_permissions` now persist after the
mutation and roll back the in-memory change if the save fails.

## 5. Persistence

`PermissionManager` gained `save()` / `load()`:

- The state is serialized as `PersistedPermissions` (app permission
  states plus default policies).
- `save()` writes to a temporary file, `sync_all`s it, renames it
  over the destination, and syncs the parent directory.
- `load()` restores the persisted state; a missing file is not an
  error.
- `initialize()` loads persisted state first and then seeds default
  policies for permissions missing from the persisted state.

A regression test
(`permissions::tests::permission_state_persists_across_restart`)
verifies that a grant and a revocation survive a manager restart.

## 6. Unknown permission strings (fail closed)

`SecurityManager::check_permission`, `grant_permission` and
`revoke_permission` now reject unknown permission strings with
`SecurityError::PolicyViolation` instead of silently mapping them to
`Camera`.

## 7. Capability isolation (B4)

- `CapabilityManager::get_app_capabilities` returns no implicit
  capability set (capabilities are process-scoped and must be granted
  explicitly).
- `SeccompManager::get_filter_for_app` resolves the filter scoped to
  `app_id` instead of returning the global `"default"` filter.
- `SandboxManager::get_sandbox_info` resolves the sandbox scoped to
  `app_id` (new `sandbox_handle_to_info` helper, also used by
  `SandboxManager::get_info`).
- `SelinuxManager::get_context_for_app` documents that SELinux
  contexts are PID-scoped in this manager (no app registry exists).

## 8. Test results

`cargo test -p mai-security-manager --lib` passes: 5 tests (3
sandbox, 1 policy initialization, 1 permission persistence).

## 9. Not done

No Android runtime enforcement is available; the milestone requires
distinguishing policy state from runtime enforcement, which is
documented here and in the remaining blockers.
