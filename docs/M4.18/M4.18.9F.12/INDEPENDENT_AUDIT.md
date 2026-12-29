# M4.18.9F.12 - Independent Audit

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. xKCode independent security audit

Availability re-checked in F.12:

```text
C:\Users\Admin\AppData\Local\xKCode\bin\xkcode.exe --version  -> 2.5.2, exit 0
... auth list -> Connected providers: xkiro xKiro ... (sk-x...13a7), exit 0
```

A self-contained read-only audit brief was written to
`android/target/f9-verify/logs/xkcode-prompt-f12.txt` and run headlessly in
plan mode:

```text
xkcode --prompt <brief> --mode plan --cwd H:\LinuxOSbykrlmrk --no-color
```

Result: **exit 1**, output:

```text
xKCode: could not load the xKiro model list (HTTP 521). Run `xkcode auth list` to check your connections.
Error: No model is available. Run `xkcode auth login` to sign in with xKiro or add a provider API key, then try again.
```

Saved at `android/target/f9-verify/logs/xkcode-audit-f12.log`.

**xKCode audit: NOT RUN (BLOCKED, provider HTTP 521).** No xKCode finding is
claimed.

## 2. Antigravity independent architecture review

Checked `antigravity` and `antigravity-cli` on `PATH`:

```text
ANTIGRAVITY_CLI_NOT_FOUND
```

**Antigravity review: NOT RUN (CLI not installed).** No Antigravity finding is
claimed.

## 3. Supplementary read-only subagent audit

Because both external audits were unavailable, a fresh read-only OpenCode
`explore` subagent audited the F.12 source against its claims. It modified
nothing and ran no builds. Result: **AUDIT RESULT: FAIL**, with findings
F-1..F-9. Two of the four audited claims (lifecycle Stop-after-failed-launch
and the APK no-public-bypass claim) did not hold in production code.

This is supplementary internal evidence, **not** a substitute for an external
independent audit. The external audit gate therefore remains PARTIAL.

A follow-up re-audit of the remediation (F-1..F-5) was attempted but could
not run because the session hit a tool/model usage limit; the remediation is
instead verified by source inspection and the deterministic tests recorded
in the task reports.

## 4. Supplementary findings and disposition

| ID | Severity | Finding | Disposition |
|---|---|---|---|
| F-1 | High | Public `PackageBackend` / `ApkInstaller` trait `install` bypassed `PackageTransactionManager` policy and journaling; the compile-fail doctests only covered inherent `pub(crate)` methods | **FIXED after audit**: `TransactionAuthorization` capability token added; `PackageBackend::install`/`uninstall` require `&TransactionAuthorization`; only the crate can mint it. Two `compile_fail` doctests (crate-private constructor, private tuple field) plus one public-nameability doctest added |
| F-2 | High | Stop after a failed launch was stuck in `Stopping` with the production driver, because `AndroidRuntime::stop_app` returns `AppNotFound` for an app it never tracked; the passing test used an always-`Ok` test driver | **FIXED after audit**: `MaiError::AppNotFound` from `stop_app` is treated as an idempotent successful stop and the app reaches `Stopped`. New production-like `AppNotFoundStopDriver` test added |
| F-3 | Medium | A parent-directory fsync failure after the rename made the caller roll back memory while disk already held the new state | **FIXED after audit**: the rename is treated as the commit point in both registry and permission saves; a post-rename directory-sync failure is logged as a warning and the save returns `Ok` |
| F-4 | Low | `PermissionManager::initialize()` / public `load()` mutated state without the persist lock, allowing lost updates | **FIXED after audit**: `initialize()` holds the persist lock across load + default seeding; `load()` locks and delegates to private `load_snapshot()` |
| F-5 | Low | Alias and canonical spellings of the same Android permission resolved to different enum variants | **FIXED after audit**: `fine_location` -> `Location`, `record_audio` -> `Microphone`, `contacts` -> `ReadContacts` (the first modeled variant for the canonical name); consistency test added |
| F-6 | Low | Cancellation mid-save leaves an in-memory mutation without rollback; persistence writes are not detached | OPEN residual, documented |
| F-7 | Low | `RegistryError::PersistenceFailure` / `SecurityError::PersistenceError` are produced only by test hooks; production I/O errors use generic variants | OPEN residual, documented (rollback still triggers on any `Err`) |
| F-8 | Low | Release profile uses `panic = "abort"`, so the `JoinError` panic fallback cannot run in release; Resume sets `Running` without re-confirming a PID; a launch timeout can cancel the driver future after `am start` but before the runtime tracks the app | OPEN residual, documented |
| F-9 | Info | `PackageTransactionManager` trusts the backend-reported signature; public `ApkInstaller::remove_package` is an uninstall-only path that bypasses manager reconciliation | OPEN residual, documented (uninstall-only; no install/update bypass remains) |

## 5. Internal review after remediation (not independent)

The implementing agent verified by source inspection and deterministic tests:

- Registry handles for one canonical file share `RegistryShared`; every
  persistent mutation holds `persist_lock` across mutation + save and rolls
  back on failure before the rename commit point.
- Permission mutations hold the per-instance persist lock across
  mutation + save; `initialize`/`load` now hold it too; corrupt files fail
  closed; unknown/unmodeled names return `None` and callers return
  `PolicyViolation`.
- Alias and canonical permission names now resolve to the same variant.
- Launch timeout/panic fallback tests pass deterministically without sleeps;
  Stop after a launch the driver never tracked reaches `Stopped`.
- Only `PackageTransactionManager` can authorize backend install/uninstall;
  the token cannot be constructed outside the crate.

These are internal review findings and are not counted as independent audit
evidence.

## 6. Conclusion

| Audit | Status |
|---|---|
| xKCode security audit | NOT RUN (provider HTTP 521) |
| Antigravity architecture review | NOT RUN (CLI absent) |
| Supplementary subagent audit | FAIL before remediation; F-1..F-5 fixed, F-6..F-9 residual |
| Independent audit gate | **PARTIAL** |

No independent external PASS is claimed.
