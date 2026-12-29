# M4.18.9F.10 — Remediation Plan (F.11 proposal)

Date: 2026-12-10
Status: PROPOSED ONLY. No source changes were made in F.10; F.11 requires a
separate explicit user approval of scope.

## 1. Principles

- Minimal, evidence-driven changes; each item cites the audit finding it
  addresses.
- Correctness over speed; no speculative features.
- Preserve public interfaces unless a task requires the change and all
  callers are updated.
- Every remediation ships with regression tests.

## 2. P0 — Concurrency and persistence correctness (High/Critical)

### 2.1 Make registry mutation + save one critical section
- Files: `android/mai-core/src/app_registry.rs`.
- Change: hold the `apps` write lock across the mutation *and* the save for
  all mutating APIs (`mark_updating`, `mark_uninstalling`,
  `update_install_state`, `update_metadata`, `update_config`,
  `sync_from_runtime`, `commit_fresh_install`, `commit_verified_install`,
  `restore_snapshot`, `unregister`, `register`). Rollback on save failure
  must happen under the same lock, before any other task can snapshot.
  Design option A is described in
  `TRANSACTION_CONCURRENCY_AUDIT.md` §3.5.
- Tests:
  1. Fault-inject a registry save failure during `mark_updating` while
     another package's `commit_fresh_install` completes; assert the
     on-disk registry (fresh `AppRegistry` load) contains no
     transitional state for the failed package.
  2. Assert that when `mark_updating`'s save fails, the in-memory map is
     restored before any concurrent save can snapshot (disk == memory).
  3. For `update_install_state`, `update_metadata`, `update_config`,
     `sync_from_runtime`, `unregister`: assert save failure leaves the
     in-memory map unchanged.
  4. Cross-package interleaving test with two tokio tasks performing
     mutations for different packages while one save is forced to fail.

### 2.2 Add fsync for registry and journal writes
- Files: `android/mai-core/src/app_registry.rs` (`save`, lines 394-403),
  `android/mai-package-manager/src/transaction.rs` (`write_journal`,
  lines 1322-1336).
- Change: after writing the temp file, `sync_all` the temp file, then rename,
  then `sync_all` the parent directory. Same for journals.
- Tests: fault-injection is impractical for fsync; covered by review and,
  where possible, a durability test that checks the temp file is synced
  (mock filesystem or code inspection test is not feasible in unit tests).

## 3. P0 — Signature policy enforcement at the installer layer

### 3.1 Close the low-level bypass
- Files: `android/mai-package-manager/src/apk_installer.rs`
  (`install_apk`, `install_apk_after_permission_review`,
  `update_package`, `update_package_after_permission_review`).
- Change: the low-level install entry points must either (a) take the
  transaction policy / a signature result and fail closed, or (b) become
  `pub(crate)` so the only public install path is the journaled
  transaction path. `install_apk_data` must not be reachable without a
  signature decision.
- Tests: unit tests asserting that unsigned APKs are rejected when the
  policy requires verification, and accepted only through the transaction
  path.

### 3.2 Implement the APK signature verifier backend (design from
`APK_SIGNATURE_DESIGN.md`)
- New crate/module (not in F.10): parse the APK Signing Block (v2 id
  `0x7109871a`, v3 id `0xf05368c0`, v4 `.idsig`/JWS), parse the certificate
  chain, verify the digest algorithm and signature, and produce
  `SignatureVerification::Verified { verifier }` / `Invalid` / `Unsupported`
  only from real verification.
- Wire into the `ApkBackend for ApkInstaller::inspect` (transaction.rs:155-185)
  so `ApkInspection.signature` is populated.
- Tests: real APK fixtures with valid/invalid signatures; fail-closed tests
  when no verifier is available.

## 4. P0 — Permission policy remediation

Files: `android/mai-security-manager/src/permissions.rs`,
`android/mai-security-manager/src/lib.rs`.
- Seed explicit default policies for all permissions (all dangerous denied;
  decide each non-dangerous).
- Fix `revoke_permission` so default grants can be revoked (record an
  explicit deny for the app).
- Add persistence for `app_permissions` and policy overrides (reuse the
  registry persistence mechanism or a dedicated store).
- Fix mappings: BluetoothAccess (modern runtime permissions), UsbAccess
  (remove or map to a real capability), VpnAccess (remove or map correctly),
  NotificationAccess.
- Remove the `=> Permission::Camera` fallback in
  `SecurityManager::str_to_permission` (lib.rs:162-176) or return an error.
- Re-evaluate default grants: AudioCapture (mic) and ClipboardAccess should
  not be default-granted; WaylandSurface/WaylandInput/NetworkAccess need a
  documented justification.
- Wire enforcement: call `SecurityManager::check_permission` at consuming
  operations.
- Tests: per-permission policy tests (verdict per permission, revoke of
  default grants, persistence round-trip, unknown name handling).

## 5. P1 — Lifecycle gaps

- Add a launch timeout (e.g., configurable timeout around
  `driver.launch_app`) so a hung launch does not strand the app in
  `Starting`; on timeout set `Crashed` (or `Failed`).
- Handle panic in detached lifecycle operations: map the JoinError and
  advance the state (e.g., to `Crashed`) rather than leaving it in
  `Starting`/`Resuming`/`Stopping`.
- Unify `AppState::can_transition_to` and `AppState::valid_next_states`
  (lib.rs:172-207).
- Resolve the dual-registry issue (`MaiRuntime` vs
  `AppLifecycleManager`) by consolidation or explicit documentation.

## 6. P1 — Clippy cleanup (mechanical)

- The 330 findings (see `CLIPPY_TRIAGE.md`) are pre-existing debt; cleanup
  is a separate milestone because it is broad (45 files). Suggested order:
  unused imports/variables first (no behavior change), then dead code,
  then refactor lints, then correctness lints
  (`let_underscore_future`, `arc_with_non_send_sync`).

## 7. Out of scope for F.11 (until separately approved)

- Graphics runtime workstream.
- Any change to F.9 reports or F.8 history.
- New dependencies beyond what the workspace already declares (except where
  a new crate is required for the signature verifier, which must be
  explicitly approved).

## 8. Acceptance for each P0/P1 item

Each item is complete only when: (1) the code change is minimal and localized,
(2) regression tests are added and pass, (3) the previously failing
scenario is covered (e.g., the cross-package race reproduction test).
