# M4.18.9F.10 — Independent Security Audit

Date: 2026-12-10
Scope: `android/mai-package-manager/src/transaction.rs`,
`android/mai-package-manager/src/apk_installer.rs`,
`android/mai-package-manager/src/types.rs`,
`android/mai-core/src/app_registry.rs`,
`android/mai-core/src/app_lifecycle.rs`,
`android/mai-security-manager/src/permissions.rs`.

## 1. Audit execution record

| Auditor | Result | Evidence |
|---|---|---|
| xKCode (v2.5.2, `C:\Users\Admin\AppData\Local\xKCode\bin\xkcode.exe`) | **NOT RUN (BLOCKED)** | CLI exists, `auth list` shows xKiro connected; headless plan-mode prompt run exited 1: `xKCode: could not load the xKiro model list (HTTP 521)` / `Error: No model is available`. The provider returned HTTP 521; no model was available, so no audit prompt could execute. |
| Antigravity | **NOT RUN** | CLI not installed in this environment (`ANTIGRAVITY_CLI_NOT_FOUND`). |
| Supplementary read-only subagent (transaction) | **NOT RUN** | Subagent session ended with `Free usage limit reached`; no report produced. |
| Supplementary read-only subagent (permissions/APK/lifecycle) | **NOT RUN** | Subagent session ended with `Free usage limit reached`; no report produced. |
| Coordinator source-level audit | **Completed (internal, NOT independent)** | All six files read; findings listed below. This audit is explicitly not an independent audit and must not be relabeled as one. |

Because no independent auditor could execute, the independent-audit gate
remains **PARTIAL**. Per the task rules, internal review results are not
counted as independent evidence.

## 2. Consolidated findings (internal source-level audit)

Severity follows the task definitions (Critical / High / Medium / Low).
Each finding cites file:line and is cross-referenced to the dedicated audit
reports.

| ID | Severity | Area | Evidence (file:line) | Impact | Recommendation |
|---|---|---|---|---|---|
| C-1 | Critical | Transaction/Registry cross-package race | mutation/drop-lock at `app_registry.rs:718-725`, `app_registry.rs:736-744`; snapshot inside `save()` at `app_registry.rs:383-390`; rollback after `save()` returns at `app_registry.rs:727-731`; journal removed on the failure path at `transaction.rs:539-541` | Disk can persist a rolled-back transitional (`Updating`/`Uninstalling`) entry for one package while memory has the previous state; journal cannot recover because it is removed. Disk/memory divergence after restart. | Make mutation+save one critical section (see `TRANSACTION_CONCURRENCY_AUDIT.md` §3.5). |
| H-1 | High | Registry mutation APIs without rollback | `update_install_state` (`app_registry.rs:552-575`), `update_metadata` (626-639), `update_config` (641-656), `sync_from_runtime` (659-675), `unregister` (940-952) | Save failure returns `Err` but leaves the in-memory map mutated: memory diverges from disk. | Add save-failure rollback to these APIs. |
| H-2 | High | Signature policy bypass via low-level installer API | `ApkInstaller::install_apk` (apk_installer.rs:92-95) → `install_apk_after_permission_review` (100-109) → `install_apk_data` (137+) with no signature check; policy only in `validate_inspection` (transaction.rs:998-1028) | An unsigned APK can be installed through the low-level API even though the default transaction policy refuses unverified signatures. | Route low-level install entry points through the policy or make them non-public. |
| H-3 | High | Permission policy defects | revoke no-op for default grants (permissions.rs:259-273); no persistence (permissions.rs:137-140); invalid mappings (permissions.rs:77-85); `str_to_permission` fallback to Camera (lib.rs:162-176); AudioCapture/ClipboardAccess default grants | Revocations have no effect; state lost on restart; permission names mis-mapped (e.g. unknown name "usb" grants Camera); sensitive capabilities default-granted. | Details in `PERMISSION_POLICY_AUDIT.md` §5. |
| M-1 | Medium | Default-policy seeding diverges from `is_dangerous()` | `is_dangerous()` (permissions.rs:89-116) lists 23 dangerous variants; `initialize()` seeds only 8 (permissions.rs:170-218) | Dangerous permissions rely on the deny-by-default fallback; policy table incomplete; future refactor could silently change behavior. | Seed explicit policy entries for all permissions. |
| M-2 | Medium | Version code not verified on install/update | `verify_installed_version` returns `Ok(())` when the PM reports no version code (transaction.rs:976-996) | Registry metadata can claim a version code the PM never confirmed. | Treat unknown version code as an error (or record unknown explicitly). |
| M-3 | Medium | Downgrade check skipped when version code unknown | downgrade check only compares when both codes are `Some` (transaction.rs:510-524) | Downgrade protection absent for APKs without version codes. | Reject or warn; decide policy. |
| M-4 | Medium | Update recovery with both version codes unknown restores previous snapshot | transaction.rs:1262-1271 | An update that actually completed can be reverted in the registry (metadata no longer matches PM state). | This is the documented conservative choice, but record it as a known limitation; consider persisting version codes in the journal. |
| M-5 | Medium | No fsync on registry/journal writes | `save()` temp+rename without fsync (app_registry.rs:394-403); `write_journal` (transaction.rs:1322-1336) | Power loss can lose/corrupt registry or journals; "durable" claims are not proven. | Add fsync of temp file and parent directory (F.11). |
| M-6 | Medium | Transition table disagreement | `can_transition_to` allows `(Resuming, Paused)` (lib.rs:179) and `(Crashed, Running)` (lib.rs:186); `valid_next_states` disagrees | Inconsistent state machine invariants; callers using one table may bypass validation. | Unify the two tables. |
| M-7 | Medium | Dropped subscription future | window_manager.rs:135 `let _ = ipc_clone.subscribe(...)`; `subscribe` is `async` (hyprland_ipc.rs:184) | The Hyprland window-event subscription future is dropped; window tracking never starts. | Await the future (or restructure to spawn the subscription task). |
| M-8 | Low | Two parallel lifecycle registries | MaiRuntime.apps (lib.rs:478-484) vs AppLifecycleManager.apps (app_lifecycle.rs:18-21) | Registry and lifecycle state can diverge. | Consolidate or document. |
| L-1 | Low | app_registry.rs findings (untracked file) | app_registry.rs:22, 27, 92, 134, 238, 510, 517, 911, 1020 | unused imports, io::Error::other, derivable impl, field_reassign_with_default, dead schema_version, collapsible_if | Triage in `CLIPPY_TRIAGE.md`. |
| L-2 | Low | Placeholder capability/sandbox/seccomp lookups ignore app_id | capabilities.rs:208-214, sandbox.rs:439-443, seccomp.rs:1401-1405 | "for app" queries return generic defaults; per-app isolation not implemented. | Wire real lookups. |

## 3. Areas with no finding (PASS by source evidence)

- PM is the source of truth for install state; registry only claims
  Installed after PM confirmation (transaction.rs:918-938, 954-966).
- Journal is written before mutation in all three operations (transaction.rs:
  431, 537, 608).
- Install path: digest-checked install; container preflight before APK read;
  split APKs rejected; no code path constructs
  `SignatureVerification::Verified`; default signature policy fails closed.
- Lifecycle: duplicate registration atomic; failed launch → Crashed; Running
  requires driver PID confirmation; pause/resume do not fake success.

## 4. Explicit unknowns (not verified in F.10)

- Actual runtime behavior of the lifecycle (no runtime available).
- Actual APK signature verification (no verifier backend; BLOCKED).
- Actual cross-package race (interleaving derived from source; no reproduction
  test added in F.10).
- Whether the persisted registry state after a crash matches memory (needs
  runtime/fs fault injection).

## 5. Verdict

**PARTIAL (independent audit NOT RUN).** The independent-audit gate stays
PARTIAL. The coordinator's source-level audit found the items in §2; none
have been fixed (F.10 is documentation-only for source).
