# M4.18.9F.10 — Permission Policy Audit

Date: 2026-12-10
Scope: F.9 permission-policy change in `android/mai-security-manager/src/permissions.rs`
(plus `android/mai-security-manager/src/lib.rs` and call sites).
Read-only source audit. No Rust source, manifest, or lock file was modified.

## 1. Method

- Read the source of `permissions.rs`, `lib.rs`, and every workspace call site of
  `check_permission` / `grant_permission` / `revoke_permission`.
- Compared `Permission::is_dangerous()` (permissions.rs:89-116) with the set of
  permissions seeded by `PermissionManager::initialize()` (permissions.rs:170-218).
- Traced revoke semantics (`revoke_permission`, permissions.rs:259-273),
  default-policy fallback (`check_permission`, permissions.rs:222-233,
  `get_default_policy`, permissions.rs:306-313), and permission-name mapping
  (`SecurityManager::str_to_permission`, lib.rs:162-176).
- No runtime execution of the security manager; verdicts are policy-level
  conclusions from source evidence only.

## 2. Classification definitions

- **SAFE** — no least-privilege violation found in the policy classification.
- **NEEDS POLICY CHANGE** — the classification is defensible but the mapping,
  revocation, or default-grant behavior does not match the intent.
- **SECURITY DEFECT** — least privilege is violated (a sensitive capability is
  default-granted without consent, or a revocation cannot take effect).
- **INSUFFICIENT EVIDENCE** — no conclusion possible from source.

## 3. Policy classification vs. default-policy seeding

`is_dangerous()` (permissions.rs:89-116) lists 21 dangerous permissions:
Camera, Microphone, Location, FineLocation, CoarseLocation, ReadContacts,
WriteContacts, ReadCallLog, WriteCallLog, ReadSms, SendSms, ReceiveSms,
ReadExternalStorage, WriteExternalStorage, ReadMediaImages, ReadMediaVideo,
ReadMediaAudio, RecordAudio, BodySensors, Phone, Calendar, Contacts
(23 variants counting Location vs. FineLocation vs. CoarseLocation and the
three ReadMedia* variants separately).

`initialize()` (permissions.rs:170-218) seeds explicit policies for only 8 of
those dangerous permissions: Camera, Microphone, Location, FineLocation,
CoarseLocation, ReadContacts, WriteContacts, RecordAudio. The remaining dangerous
permissions (ReadCallLog, WriteCallLog, ReadSms, SendSms, ReceiveSms,
ReadExternalStorage, WriteExternalStorage, ReadMediaImages, ReadMediaVideo,
ReadMediaAudio, BodySensors, Phone, Calendar, Contacts) have no entry.

Consequence: for those unseeded dangerous permissions, `check_permission`
falls back to `get_default_policy()` → `PermissionPolicy::default()`
(default_granted = false, requires_user_consent = true) (permissions.rs:306-313,
`Default for PermissionPolicy`, permissions.rs:151-160). They are therefore
denied by default. This is fail-closed, but the seeding is incomplete and the
behavior relies on the fallback rather than an explicit policy entry.

The ten non-dangerous permissions (permissions.rs:195-206) are seeded with
`default_granted: true`:
NetworkAccess, WaylandSurface, WaylandInput, ClipboardAccess, NotificationAccess,
AudioPlayback, AudioCapture, BluetoothAccess, UsbAccess, VpnAccess.

## 4. Permission-by-permission verdicts

| Permission | Android / MAI name | Sensitive? | Default granted? | Revocable? | Mapping | Enforcement? | Verdict |
|---|---|---|---|---|---|---|---|
| Camera | `android.permission.CAMERA` | Yes (camera) | No (explicit policy, default_granted=false) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed) |
| Microphone | `android.permission.RECORD_AUDIO` | Yes (microphone) | No | Yes | Valid (aliased to RECORD_AUDIO) | No call sites | SAFE (fail-closed) |
| Location / FineLocation / CoarseLocation | `ACCESS_FINE_LOCATION` / `ACCESS_COARSE_LOCATION` | Yes (location) | No | Yes | Valid | No call sites | SAFE (fail-closed) |
| ReadContacts / WriteContacts / Contacts | `READ_CONTACTS` / `WRITE_CONTACTS` | Yes (contacts) | No | Yes | Valid | No call sites | SAFE (fail-closed) |
| ReadCallLog / WriteCallLog | `READ_CALL_LOG` / `WRITE_CALL_LOG` | Yes (call log) | No (fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| ReadSms / SendSms / ReceiveSms | `READ_SMS` / `SEND_SMS` / `RECEIVE_SMS` | Yes (SMS) | No (fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| ReadExternalStorage / WriteExternalStorage | `READ/WRITE_EXTERNAL_STORAGE` | Yes (user files) | No (fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| ReadMediaImages / ReadMediaVideo / ReadMediaAudio | `READ_MEDIA_*` | Yes (user media) | No (F.9 reclassified as dangerous; fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| RecordAudio | `RECORD_AUDIO` | Yes (microphone) | No (explicit policy) | Yes | Valid | No call sites | SAFE (fail-closed) |
| BodySensors | `BODY_SENSORS` | Yes (sensors) | No (fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| Phone | `CALL_PHONE` | Yes (phone calls) | No (fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| Calendar | `READ_CALENDAR` | Yes (calendar) | No (fallback deny) | Yes (explicit entry only) | Valid | No call sites | SAFE (fail-closed via fallback) |
| AudioPlayback | `org.marklinux.mai.permission.AUDIO_PLAYBACK` (custom) | No | **Yes** | No (revoke is a no-op for default grants) | Custom (MAI namespace) | No call sites | SAFE (non-sensitive) but revoke broken (F-001) |
| AudioCapture | `org.marklinux.mai.permission.AUDIO_CAPTURE` (custom) | Yes (microphone, same as RECORD_AUDIO) | **Yes** | No (revoke is a no-op) | Custom (MAI namespace) | No call sites | **SECURITY DEFECT** (mic access default-granted without consent) |
| BluetoothAccess | `android.permission.BLUETOOTH` | Partially (legacy BT) | **Yes** | No (revoke is a no-op) | Invalid on Android 12+ (needs BLUETOOTH_CONNECT/BLUETOOTH_SCAN runtime permissions) | No call sites | **NEEDS POLICY CHANGE** (stale mapping) |
| UsbAccess | `android.permission.USB_PERMISSION` | Unknown | **Yes** | No (revoke is a no-op) | Invalid: no such Android permission exists | No call sites | **NEEDS POLICY CHANGE** (invalid mapping) |
| VpnAccess | `android.permission.BIND_VPN_SERVICE` | Unknown | **Yes** | No (revoke is a no-op) | Invalid for an ordinary app: BIND_VPN_SERVICE is signature/privileged | No call sites | **NEEDS POLICY CHANGE** (invalid mapping) |
| NetworkAccess | `android.permission.INTERNET` | No | **Yes** | No (revoke is a no-op) | Valid (normal permission) | No call sites | SAFE (non-sensitive) but revoke broken |
| WaylandSurface / WaylandInput | `org.marklinux.mai.permission.*` (custom) | Unknown (host integration) | **Yes** | No (revoke is a no-op) | Custom (MAI namespace) | No call sites | **NEEDS POLICY CHANGE** (cannot be revoked, no enforcement) |
| ClipboardAccess | `org.marklinux.mai.permission.CLIPBOARD_ACCESS` (custom) | Yes (clipboard read/write) | **Yes** | No (revoke is a no-op) | Custom (MAI namespace) | No call sites | **SECURITY DEFECT** (clipboard access default-granted without consent) |
| NotificationAccess | `android.permission.BIND_NOTIFICATION_LISTENER_SERVICE` | Unknown | **Yes** | No (revoke is a no-op) | Invalid for an ordinary app: service-binding permission | No call sites | **NEEDS POLICY CHANGE** (invalid mapping) |

Notes on "can be revoked": `revoke_permission` (permissions.rs:259-273) only mutates entries that already exist in `app_permissions`. For a permission with no explicit per-app entry (all default grants), the revoke is a silent no-op and `check_permission` (permissions.rs:222-233) still returns the default (`true`) for the ten default-granted permissions. Additionally, there is no persistence of `app_permissions` or `default_policies`: the `PermissionManager` holds in-memory `HashMap`s only (permissions.rs:137-140), so all grants/revocations are lost on restart.

## 5. Findings

- **F-001 — Revocation cannot revoke default grants.** `revoke_permission`
  (permissions.rs:259-273) does nothing when the app has no explicit entry,
  and `check_permission` (permissions.rs:222-233) falls back to
  `default_granted: true` for the ten default-granted permissions
  (permissions.rs:195-206). Revocation of AudioCapture, UsbAccess, VpnAccess,
  BluetoothAccess, ClipboardAccess, WaylandSurface, WaylandInput,
  NotificationAccess, AudioPlayback, NetworkAccess is therefore impossible.
- **F-002 — No persistence.** `PermissionManager` has no save/load of
  `app_permissions` or `default_policies`. Restart re-applies defaults.
- **F-003 — Default-policy seeding diverges from `is_dangerous()`.**
  `initialize()` seeds only 8 of the 23 dangerous variants; the rest rely on
  the deny-by-default fallback (permissions.rs:306-313). A future refactor
  that trusts the seeded table would silently change behavior.
- **F-004 — Invalid/stale Android permission mappings.**
  - BluetoothAccess → `android.permission.BLUETOOTH` (permissions.rs:83); on
    Android 12+ Bluetooth access requires runtime
    `BLUETOOTH_CONNECT`/`BLUETOOTH_SCAN`.
  - UsbAccess → `android.permission.USB_PERMISSION` (permissions.rs:84); no
    such Android permission exists.
  - VpnAccess → `android.permission.BIND_VPN_SERVICE` (permissions.rs:85);
    service-binding permission, not grantable at runtime by an app.
  - NotificationAccess → `android.permission.BIND_NOTIFICATION_LISTENER_SERVICE`
    (permissions.rs:77-79); same.
- **F-005 — Unrecognized permission names remap to Camera.**
  `SecurityManager::str_to_permission` (lib.rs:162-176) falls back to
  `Permission::Camera` for unknown strings. `grant_permission(app, "usb")`
  therefore records a grant for Camera; `revoke_permission(app, "vpn")`
  revokes Camera. Mis-targeted grant/revoke.
- **F-006 — AudioCapture default-granted.** Microphone-family capability
  default-granted (permissions.rs:201-206) violates least privilege.
- **F-007 — ClipboardAccess default-granted.** Clipboard read/write is user
  data; default-granted violates least privilege.
- **F-008 — No enforcement call sites.** `check_permission` /
  `grant_permission` / `revoke_permission` are exposed only through
  `SecurityManager` (lib.rs:131-160). No workspace code calls
  `SecurityManager::check_permission` to gate any operation; the permission
  model is advisory only.
- **F-009 — `is_dangerous()` and `set_permission` can disagree.**
  `set_policy` (permissions.rs:315-325) lets a caller override any permission,
  including dangerous ones, to `default_granted: true`. The `is_dangerous()`
  classification is not enforced against policy overrides.

## 6. Recommendation

1. Make default policy table explicit for every permission (seed all 23
   dangerous with deny; decide explicit opt-in for the ten non-dangerous).
2. Fix revocation: `revoke_permission` must remove/clear the default policy
   effect (e.g., record an explicit deny entry) and must work for default
   grants.
3. Add persistence (save/load of `app_permissions` and policy overrides)
   behind the existing registry persistence mechanism.
4. Fix permission-name mapping (BluetoothAccess → modern runtime
   permissions, UsbAccess/VpnAccess/NotificationAccess → no-op or explicit
   unsupported, and remove the `=> Camera` fallback or return an error).
5. Re-evaluate AudioCapture, ClipboardAccess, Wayland* default grants against
   least privilege.
6. Wire enforcement: call `SecurityManager::check_permission` at the
   operations that consume these permissions.

No source changes were made in F.10.
