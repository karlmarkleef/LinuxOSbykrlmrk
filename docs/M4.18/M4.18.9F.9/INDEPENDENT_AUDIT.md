# M4.18.9F.9 — Independent Audit Record

Date: 2026-12-09 / 2026-12-10
Scope: Package Manager ↔ Registry transaction implementation, APK installer
changes, Registry persistence changes, and the F.9 documentation claims.

This document records three separate things and does not conflate them:

1. **Pass 1** — a genuinely independent, read-only subagent audit that
   completed and produced findings.
2. **Pass 2** — a second independent audit that was started and **failed for
   environmental reasons** (provider usage limit), so it produced no findings.
3. **Internal re-audit** — a read-only static review performed by the primary
   implementation agent after Pass 2 failed. It is **not independent** and is
   labeled as such.

xKCode was not available in this environment. **xKCode audit: NOT RUN.** No
xKCode result is claimed anywhere in F.9.

## 1. Pass 1 — independent subagent (completed)

Method: fresh-context read-only subagent; no edits, no Cargo, no network.

Findings and disposition:

| # | Severity | Finding | Disposition | Evidence |
|---|---|---|---|---|
| 1 | CRITICAL | `concurrent_installs_are_serialized_and_second_is_rejected` passed a temporary `PathBuf` into a stored future (`&harness.path("app.apk")`), which cannot compile | FIXED: bind the path once before `tokio::join!` | `transaction.rs:1991-2000` |
| 2 | HIGH | Install paths read the APK file before checking that a container was configured, so a misconfigured installer could surface a filesystem error and read an arbitrary path first | FIXED: `require_container()` runs before `read_apk_file`; `install_apk_data` re-checks | `apk_installer.rs:75-85`, `101-108`, `118-134`, `144-145` |
| 3 | MEDIUM | `mark_updating` / `mark_uninstalling` mutated the live map, then saved; a save failure left the entry in a mid-transition state | FIXED: snapshot and roll back on save failure | `app_registry.rs:717-752` |
| 4 | MEDIUM | A caller that skipped `initialize` could start a new operation while an older journal for the same package was unresolved | FIXED: `ensure_no_pending_transactions` resolves or blocks before install/update/uninstall | `transaction.rs:835-904`, `405-406`, `484-485`, `572` |
| 5 | MEDIUM | An interrupted update whose previous and pending version codes were both unknown had no resolution path and could stay `Updating` forever | FIXED: restore the previous snapshot in both failure and recovery paths | `transaction.rs:1110-1124`, `1262-1272` |
| 6 | MEDIUM | `commit_verified_install` / `restore_snapshot` could leave an in-memory `Installed` entry after a save failure | FIXED: roll back the previous map entry | `app_registry.rs:881-894`, `919-934` |
| 7 | LOW | Update reset `installed_at` as if it were a fresh install | FIXED: preserve the original timestamp | `app_registry.rs:882-887` |
| 8 | LOW | Missing manifest label was replaced with the package name | FIXED: unknown label stays empty | `transaction.rs:95-97` |
| 9 | LOW | Registry commit helpers lacked empty-package, duplicate, and package-rewrite guards | FIXED: guards added | `app_registry.rs:769-773`, `874-879`, `903-918` |
| 10 | LOW | Per-instance/per-process lock scope was undocumented, inviting a false multi-process assumption | FIXED: documented on the type and in the design doc | `transaction.rs:331-340` |
| 11 | LOW | Minor test issues (`usize::from(bool)`, an unused test variable) | FIXED: `as usize` arithmetic; unused binding removed | `transaction.rs:2001` |

Pass 1 also identified no further Critical/High issue after these fixes in the
files it reviewed.

## 2. Pass 2 — independent subagent (FAILED, no findings)

A second fresh-context read-only audit was launched to verify the fixes and
re-scan for compile errors. It terminated with:

> Free usage limit reached. Connect a provider or subscribe to OpenCode Go to
> keep going, or switch models.

Consequences:

- Pass 2 produced **no** verification, **no** findings, and **no** confirmation.
- The fixes above are **not** confirmed by a second independent pass.
- Nothing in this document may be read as "Pass 2 passed".

## 3. Internal re-audit (primary agent, not independent)

After Pass 2 failed, the primary agent performed a read-only static review of
the same working-tree files. This is a self-review; it carries less weight than
an independent audit.

New findings and fixes:

| # | Severity | Finding | Disposition |
|---|---|---|---|
| I-1 | MEDIUM (build hygiene) | `mai-package-manager/src/lib.rs` kept imports and a dead `mpsc` channel from the removed placeholder pipeline; several struct fields are never read | FIXED: unused imports removed, dead channel removed, never-read fields explicitly annotated with a reason |
| I-2 | MEDIUM (build hygiene) | `apk_installer.rs` imported `InstallProgress`, `InstallRequest`, `InstallStatus`, `RemoveRequest`, `SearchQuery`, `SearchResult`, `RwLock`, `mpsc`, serde, and unused tracing macros; stored `verify_signatures`/`max_concurrent` fields were never read | FIXED: imports removed; never-read directory fields annotated; the misleading `verify_signatures` field was deleted because no verifier consumes it |
| I-3 | MEDIUM (build hygiene) | `types.rs` imported `HashMap` without use; `mai-core/src/lib.rs` imported unused tracing macros; `app_registry.rs` imported `error!` without use | FIXED: unused imports removed |
| I-4 | MEDIUM (test coverage) | `ensure_no_pending_transactions` and the both-unknown version recovery branch had no direct test, despite being new failure boundaries | FIXED: three tests added (`pending_unresolved_journal_blocks_a_new_install`, `resolvable_pending_journal_is_cleared_before_a_new_install`, `recovery_restores_snapshot_when_both_version_codes_are_unknown`) |
| I-5 | LOW (documentation accuracy) | The design document claimed "unconfirmed install retains the journal", which does not match the code or test | FIXED: corrected, and the test list now matches the actual tests |
| I-6 | MEDIUM (design limitation) | Registry `save()` serializes writes, but mutation + save is not one critical section across different packages. A save by package A can persist package B's unsaved mutation; if B's save then fails, B's in-memory rollback cannot undo what A persisted | DOCUMENTED as a known limitation; per-package journal/recovery still prevents a false `Installed` claim for B's package-manager transaction. Not silently fixed because a real fix requires a registry-wide transaction lock or a different persistence design |
| I-7 | INFO | Static review cannot prove compilation, borrow checking, `Send` bounds, or test execution | Recorded in `VERIFICATION_LOG.md`; build/test remain NOT RUN |

No new Critical or High source defect was found by the internal re-audit.

## 4. What is verified vs. not verified

| Claim | Status |
|---|---|
| Pass 1 findings were applied to the source | PASS (source inspection) |
| Pass 2 independently confirmed the fixes | **NOT VERIFIED** — Pass 2 failed |
| No unresolved Critical/High finding in static review | PARTIAL — internal review only |
| Code compiles | **VERIFIED 2026-12-10** — `cargo check --workspace --locked --offline`, exit 0 |
| Tests pass | **VERIFIED 2026-12-10** — `cargo test --workspace --locked --offline`, exit 0, 245/245 |
| Formatting | **VERIFIED 2026-12-10** — `cargo fmt --all -- --check`, exit 0 |
| Clippy | **FAIL** — 330 denied warnings/lints in 9 crates (pre-existing debt) |
| xKCode audit completed | **NOT RUN** |

## 5. Required next audit steps

1. Re-run an independent audit (xKCode or a fresh subagent) against the
   compiled state.
2. Require the independent auditor to confirm each Pass 1 and internal finding,
   plus the new tests.
3. Do not move F.9 from PARTIAL to PASS until that audit reports no unresolved
   Critical/High findings and the build/test gate has actually run.

## 6. Post-compilation status (2026-12-10)

The H:-only toolchain export was approved and executed. Compilation, the full
workspace test suite, and formatting now pass (see `VERIFICATION_LOG.md` §10).
This section records what changed after the audits above and what a fresh
independent audit must review.

### 6.1 Source changes since the audits

| File | Change | Audit relevance |
|---|---|---|
| `android/apk-installer/src/apk.rs` | `entries == u16::MAX` → `entries == u16::MAX as usize` | compile-only fix; ZIP64 sentinel behavior unchanged |
| `android/mai-core/src/app_lifecycle.rs` | rustfmt only | no semantic change |
| `android/mai-security-manager/src/permissions.rs` | `READ_MEDIA_IMAGES/VIDEO/AUDIO` now classified dangerous; `AudioPlayback`, `AudioCapture`, `BluetoothAccess`, `UsbAccess`, `VpnAccess` now default-granted as non-dangerous | **security-relevant**; fixes the failing `initialize_policies_follow_is_dangerous` regression test; no assertion was changed |

The permissions change is the only security-policy change made during
verification. A fresh audit should confirm that classifying the three
`READ_MEDIA_*` permissions as dangerous is intended and that default-granting
the five Mark permissions matches the documented policy.

### 6.2 What is now verified vs. still unverified

- Verified by execution: compilation (check), all 245 workspace tests, the 55
  F.9 tests, formatting, and the export size/hash integrity.
- Still unverified: independent confirmation of the Pass 1 fixes and the new
  permissions change; xKCode audit; Clippy-clean state (gate fails with 330
  denied items); signature verification (no backend); graphics runtime.
- Pass 2 remains failed and xKCode remains NOT RUN. The audit gate is still
  **PARTIAL**, not PASS.

### 6.3 Independent audit request

A fresh read-only audit should:

1. Re-read `transaction.rs`, `app_registry.rs`, `apk_installer.rs`, `types.rs`,
   and `permissions.rs` against the compiled state.
2. Confirm or reject the permissions classification/default-policy change in
   §6.1.
3. Check whether any of the 330 denied Clippy items indicates a latent
   correctness defect rather than style debt.
4. Report findings without editing source, and state PASS/PARTIAL/FAIL for each
   subsystem.
