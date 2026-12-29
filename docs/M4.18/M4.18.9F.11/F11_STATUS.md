# M4.18.9F.11 - Final Status

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD at start and end of this work: `9718e29918c74126348dea7b0d939dce3a088e07`

**Overall status: PARTIAL.** Source remediation for the F.10 findings was
implemented, the workspace compiles and all tests pass, but the Clippy gate
(152 remaining findings), the formatting gate (125 files need reformatting),
the real APK signature verifier, and the independent audit gate remain
unresolved.

## 1. Gate status

| Gate | Status | Evidence |
|---|---|---|
| Toolchain export | PASS (carried from F.9/F.10) | existing H:-resident toolchain used; no new toolchain operation |
| Offline dependency resolution | PASS | `--locked --offline` used for all runs |
| Workspace compilation (`cargo check --workspace --locked --offline`) | PASS | exit 0; all crates compiled (warnings only) |
| Workspace tests (`cargo test --workspace --all-targets --locked --offline`) | PASS | exit 0; 19 test binaries; 246 passed, 0 failed, 0 ignored |
| Formatting (`cargo fmt --all -- --check`) | FAIL | exit 1; 125 files need reformatting (pre-existing repo-wide debt; not reformatted to avoid unrelated mass changes) |
| Clippy (`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`) | FAIL | exit 101; ~152 findings remain (lower bound; 11 of the 163 warning lines are cargo "profiles for the non root package" notices, not clippy findings) |
| Independent audit (xKCode) | NOT RUN | provider HTTP 521; audit gate PARTIAL |
| Real APK Signature Scheme v2/v3 verifier | BLOCKED | no offline dependency path exists (see `APK_SIGNATURE_VERIFICATION_REPORT.md`) |
| Git preservation | PASS (verified at end) | HEAD/branch unchanged; dirty worktree preserved; `.gitignore` SHA-256 unchanged |

## 2. Source remediation summary

- Registry atomicity (A1/A2/A3): `AppRegistry` renamed its save lock to
  `persist_lock`; `save()` was split into `save_snapshot()` (no lock) with
  durable atomic replacement (temp file, `sync_all`, rename, parent
  directory `sync_all`). Every mutating registry method acquires
  `persist_lock` across the mutation and its save, and restores the
  previous in-memory state when the save fails.
- Transaction journal durability (A3): `write_journal` now writes the
  journal to a temporary file, `sync_all`s it, renames it into place, and
  syncs the parent directory.
- APK bypass closure (A4): the low-level `ApkInstaller` public install and
  update entry points (`install_apk`, `install_apk_after_permission_review`,
  `install_apk_after_permission_review_checked`, `update_package`,
  `update_package_after_permission_review`) were demoted to `pub(crate)`;
  the only public installation/update path is the journaled transaction
  path.
- Permission policy (B1/B2/B3): permission name mappings were corrected
  (NotificationAccess, BluetoothAccess, UsbAccess, VpnAccess now map to
  MAI capability names instead of nonexistent Android permission names);
  `initialize()` seeds an explicit policy for every known permission with
  least-privilege defaults (only `NetworkAccess` and `AudioPlayback` are
  default-granted; `AudioCapture`, `ClipboardAccess`, `WaylandSurface`,
  `WaylandInput` and all dangerous permissions are denied by default);
  `revoke_permission` records an explicit deny (including for
  default-granted permissions); unknown permission strings are rejected
  (`PolicyViolation`) instead of silently mapping to `Camera`.
- Permission persistence (B2): `PermissionManager` gained `save()`/
  `load()` with atomic durable replacement, wired into `initialize()`;
  grant/revoke/set_policy/revoke_all mutations persist and roll back on
  save failure.
- Capability isolation (B4): `CapabilityManager::get_app_capabilities`
  no longer returns an implicit capability set; `SeccompManager::
  get_filter_for_app` and `SandboxManager::get_sandbox_info` now resolve
  per-`app_id` instead of returning a global default.
- Lifecycle (B5): `AppState::can_transition_to` is now defined in terms of
  `AppState::valid_next_states` (single source of truth); the transition
  set preserves the original superset so existing recovery paths
  (`Resuming -> Paused`, `Crashed -> Stopping`) keep working; the dropped
  `subscribe` future in `window_manager.rs` is now awaited.

## 3. Known remaining gaps

- ~152 clippy findings remain (dead code fields, unused stub variables,
  `ptr_arg`, `Arc` without `Send + Sync`, `MutexGuard` held across await,
  `field_reassign_with_default`, type complexity, etc.).
- Formatting: 125 files need reformatting (pre-existing).
- Real APK v2/v3 signature verification: BLOCKED (no offline crates).
- Registry concurrency tests required by A1 (deterministic interleavings)
  were not added; existing registry tests pass.
- Launch timeout handling and panic-path tests for lifecycle were not
  added (B5 partially addressed).
- xKCode / Antigravity / supplementary subagent audits: NOT RUN.

See the individual reports for details.
