# M4.18.9F.12 - Remaining Blockers

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Blockers (capability absent)

| ID | Blocker | Evidence | Required to close |
|---|---|---|---|
| B-1 | Real APK Signature Scheme v2/v3 verifier | No offline verifier backend or approved crypto dependency; `SignatureVerification::Unsupported` fails closed | An approved offline verifier crate/backend plus signing fixtures and tests; runtime APK install verification |
| B-2 | Independent external security audit | xKCode 2.5.2 present and authenticated, but headless prompt exits 1: `could not load the xKiro model list (HTTP 521)` / `No model is available`; log `android/target/f9-verify/logs/xkcode-audit-f12.log` | xKiro provider recovery, then a fresh read-only audit of the compiled state |
| B-3 | Independent architecture review | Antigravity CLI not installed (`ANTIGRAVITY_CLI_NOT_FOUND`) | Install/authorize the CLI, then a read-only architecture review |
| B-4 | Android runtime verification | No runtime session in this milestone; no Binder IPC, ART, SurfaceFlinger/Wayland, install/launch/uninstall execution | A real device/VM runtime session with evidence; must be reported separately from source tests |
| B-5 | Cross-process registry concurrency | Process-wide `RegistryShared` only; single-owner-process assumption | File-locking protocol and crash tests across processes |

## 2. Supplementary-audit residuals (documented, not fixed)

The supplementary read-only subagent audit initially returned FAIL. F-1
(public `PackageBackend` install bypass) and F-2 (Stop after failed launch
stuck in `Stopping`), F-3 (post-rename fsync divergence), F-4 (unlocked
`load`), and F-5 (alias/canonical divergence) were fixed and re-tested. The
following were accepted as residual limitations:

| ID | Severity | Residual limitation |
|---|---|---|
| F-6 | Low | Caller cancellation mid-save leaves an in-memory mutation without rollback; persistence writes are not detached |
| F-7 | Low | Dedicated persistence error variants (`RegistryError::PersistenceFailure`, `SecurityError::PersistenceError`) are produced only by test hooks; production I/O errors use generic variants (rollback still triggers on any `Err`) |
| F-8a | Low | Release profile uses `panic = "abort"`, so the `JoinError` panic fallback cannot run in release |
| F-8b | Low | Resume sets `Running` on driver `Ok` without re-confirming a positive PID |
| F-8c | Low | A 30 s launch timeout can cancel the driver future after `am start`/PID but before the runtime tracks the app, leaving an untracked process while core records `Crashed` |
| F-9a | Info | `PackageTransactionManager` trusts the backend-reported signature; gate strength depends on the backend implementation |
| F-9b | Info | Public `ApkInstaller::remove_package` is an uninstall-only path that bypasses manager journaling/registry reconciliation; no public install/update bypass remains |

## 3. Deferred warnings (not capability blockers)

| Item | Count | Reason |
|---|---|---|
| `arc_with_non_send_sync` | 6 | Backend handles are not `Send + Sync`; changing the threading model is out of F.12 scope |
| `large_enum_variant` | 1 | Boxing `RuntimeCommand::RegisterApp` changes a public enum layout/API |
| Pre-existing rustc dead-code/unused warnings | ~125 warning lines | Broad non-F.12 cleanup across runtime/graphics/window/audio/platform stubs; removing placeholders risks semantic changes |

Consequence: `cargo clippy -- -D warnings` exits 101. The plain Clippy gate
exits 0. No warnings were suppressed with blanket `#[allow]`.

## 4. Pre-existing formatting debt

The Android workspace `cargo fmt --all -- --check` fails on 17 files / 45
diff entries outside the F.12 edit scope. None of the F.12-touched files is
in the diff. The root workspace formatting check passes. Formatting the
remaining 17 files would touch unrelated code and was not done.

## 5. Open correctness item carried from F.10

| ID | Item | Status |
|---|---|---|
| M-2/M-3 | Unknown Package Manager version treated as success; downgrade check skipped when version is unknown | OPEN / deferred (unchanged in F.12) |

This was recorded in F.10 as a Package Manager semantic limitation. F.12 did
not change it because it requires a policy decision on unknown-version
handling; it remains a documented risk.

## 6. Explicit non-claims

- No Android runtime is reported as COMPLETE.
- Binder IPC, ART, SurfaceFlinger/Wayland, and runtime
  install/launch/uninstall are NOT RUNTIME VERIFIED.
- Policy storage is not runtime permission enforcement.
- Cross-process registry/state synchronization is not claimed.
- No independent external audit PASS is claimed. The supplementary audit was
  internal and initially returned FAIL; its fixable findings were remediated,
  and its residuals are listed above.

## 7. Unblock order

1. xKiro provider recovery -> xKCode read-only audit (B-2).
2. Antigravity availability -> architecture review (B-3).
3. Approved offline APK verifier path -> signature verification (B-1).
4. Runtime session -> Binder/ART/SurfaceFlinger/install/launch/uninstall (B-4).
5. Remaining Clippy/format, F-6..F-9, and M-2/M-3 decisions as a separate
   cleanup milestone.
