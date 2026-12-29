# F.13 Final Reconciliation

Milestone: M4.18.9F.13
Baseline HEAD: `9718e29918c74126348dea7b0d939dce3a088e07` (branch `main`)
Status: **F.13 SOURCE CLOSURE COMPLETE WITH DOCUMENTED BLOCKERS; INDEPENDENT AUDIT NOT RUN; RUNTIME NOT VERIFIED**

This report reconciles the F.12 residual findings and the F.13 task results. It
does not alter F.12 history; F.12 reports remain as written.

---

## 1. F.12 residual findings

| ID | F.12 finding | F.13 disposition | Evidence |
|---|---|---|---|
| F-6 | Cancellation during persistence can lose/corrupt state; journal deletion timing | **CLOSED (source + tests)** | Commit-point guards in `app_registry.rs:340-383`, `:688-819`; permission guard `permissions.rs:400-434`, `:547-675`; journal commit/recovery `transaction.rs:1513-1560`, `:1337-1490`; deterministic tests listed in `PERSISTENCE_CANCELLATION.md` |
| F-7 | Persistence errors conflated; post-commit failure swallowed | **CLOSED (source + tests)**; residual E-1 Low | `RegistryError::PersistenceFailure` vs `PersistenceCommittedAfterError` (`app_registry.rs:72-80`); `SecurityError` equivalents (`mai-security-manager/src/lib.rs`); `PERSISTENCE_ERROR_SEMANTICS.md` |
| F-8 | Lifecycle could report Running without a live process; timeout/resume cleanup | **CLOSED (source + tests)**; residual L-1 Medium (driver-reported PID trust) | `mai-core/src/lib.rs:574-792`, `:817-887`; `LIFECYCLE_CRASH_RECOVERY.md` |
| F-9 | Public APK installer/verification trust boundary | **TRUST BOUNDARY CLOSED; REAL VERIFIER BLOCKED** | `apk_installer.rs:38-69`, `:123-160`, `:418`; `types.rs:126-240`; `transaction.rs:292-357`, `:1189-1229`; `APK_SIGNATURE_TRUST_BOUNDARY.md` |
| M-2 | Unknown installed version code skipped downgrade check | **CLOSED** | `transaction.rs:663-682` fails closed on unknown version unless `allow_downgrade` |
| M-3 | Unknown candidate version code skipped downgrade check | **CLOSED** | Same block; tests `update_fails_closed_when_*_version_is_unknown` |

## 2. F.13 task results

| Task | Result | Notes |
|---|---|---|
| A. Public authorization boundary + `remove_package` + token audit | **PASS (source)** | Public API inventory and call graph in `AUTHORIZATION_BOUNDARY_AUDIT.md`; residual A-1 Low (registry metadata APIs) |
| B. Cancellation at every persistence phase (F-6) | **PASS (source + deterministic tests)** | `PERSISTENCE_CANCELLATION.md` |
| C. Persistence error semantics (F-7) | **PASS (source + simulated-I/O tests)** | `PERSISTENCE_ERROR_SEMANTICS.md` |
| D. Lifecycle crash/timeout/resume (F-8) | **PASS (source + simulated-driver tests)** | `LIFECYCLE_CRASH_RECOVERY.md`; runtime not verified |
| E. Signature trust boundary (F-9) | **PASS for sealing/fail-closed; verifier BLOCKED** | `APK_SIGNATURE_TRUST_BOUNDARY.md` |
| F. Cross-process Registry | **PASS for Registry (multi-process test); journal coordination unsupported** | `CROSS_PROCESS_REGISTRY.md` |
| G. Full offline verification | **See `REGRESSION_TEST_RESULTS.md`** | Exact commands/exits/counts recorded there |
| H. Independent audit | **NOT RUN** | xKCode HTTP 403 premium-plan gate; Antigravity CLI absent; see `INDEPENDENT_AUDIT.md` |

## 3. New findings and dispositions

| ID | Severity | Description | Disposition |
|---|---|---|---|
| A-1 | Low | Public Registry metadata mutation APIs can claim an install without PM confirmation | Accepted for F.13; PM remains authoritative; reconciliation detects divergence; API restriction deferred |
| A-2 | Info | In-crate code can mint tokens; crate boundary is the trust boundary | Accepted by Rust visibility model |
| C-1 / E-1 | Low | Journal removal failure is log-only | Accepted: outcome already defined; journal retained and resolved on next recovery |
| C-2 / F-3 | Low | Registry can serve stale reads if a post-cancellation reload fails | Accepted: writes still fail closed via `begin_mutation`; warning logged |
| E-2 | Low | Some `PackageManagerError::IoError` messages lack operation context | Accepted; no success conversion |
| L-1 | Medium | Liveness is only driver-reported PID; no independent OS PID check | Deferred to runtime work; documented |
| L-2 | Low | Launch-timeout cleanup cannot guarantee process death if `stop_app` hangs | Accepted; timeout result is `Crashed` |
| L-3 | Info | `panic = "abort"` prevents production panic recovery | Documented; no production recovery claimed |
| S-1 | Info | `VerifiedSignature::for_tests` exists in test builds | Test-only; no production constructor |
| F-1 | Medium | Package transaction journal is not cross-process coordinated | Deployment contract: one coordinator per journal directory |
| F-2 | Low | Permission persistence has no cross-process file lock | Single-service assumption; deferred |

## 4. Verification and worktree

- Full offline verification: see `REGRESSION_TEST_RESULTS.md` and
  `android/target/f13-logs/`.
- HEAD unchanged at `9718e29918c74126348dea7b0d939dce3a088e07`; no commit, push,
  reset, clean, stash, or mass checkout was performed.
- The pre-existing dirty worktree was preserved; only F.13-related source and
  documentation files were edited.
- F.12 reports and earlier milestone documents were not modified.

## 5. Final disposition

F.13 closes the F.12 source-level residual findings F-6..F-9 and the
authorization boundary work, with the real APK signature verifier and all
Android runtime capabilities remaining BLOCKED. It is **not** evidence of
runtime correctness, and the independent audit gate remains open. A1.0
source/architecture handoff is READY_WITH_BLOCKERS; A1.0 runtime execution is
NOT_READY.
