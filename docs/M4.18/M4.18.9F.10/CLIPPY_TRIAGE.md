# M4.18.9F.10 — Clippy Triage

Date: 2026-12-10
Command: `cargo clippy --workspace --locked --offline --message-format=json -- -D warnings`
Evidence log: `android\target\f9-verify\logs\clippy-f10.json`
Parsed findings: `android\target\f9-verify\logs\clippy-findings.tsv`
Grouped appendix: `android\target\f9-verify\logs\clippy-grouped.md`

## 1. Method

- Captured JSON diagnostics with `--message-format=json`; kept only
  `reason == "compiler-message"` with `level == "error"` (the `-D warnings`
  escalation makes every lint an error).
- Baseline attribution: for each finding, compared the exact source line text
  against the line set of `git show HEAD:<file>`. A file that is not in HEAD
  is `NEW_FILE_NOT_IN_HEAD`; a tracked file whose line text matches HEAD is
  `LINE_MATCHES_HEAD`; otherwise `CHANGED_OR_NEW_LINE`.
- No lint configuration, `allow`, `-A`, or test was modified in F.10.

## 2. Totals

- Total findings: **330** (exit 101).
- Unique files: **45**.
- Crate coverage: **9 of 12** workspace members linted.
  Not linted (no diagnostics produced): `mai-graphics-bridge`,
  `mai-android-runtime`, `mai-package-manager`. These three were not checked
  because the run aborted when a dependency failed: `mai-graphics-bridge`
  depends on `mai-window-bridge`; `mai-android-runtime` and
  `mai-package-manager` depend on `mai-core`.
- Therefore 330 is a **lower bound**; the true total is unknown.
- Also note: the `mai-package-manager` crate contains the F.10 audit files
  (`transaction.rs`, `apk_installer.rs`, `types.rs`) and produced no
  diagnostics in this run only because the crate was never reached.

## 3. Findings by crate

| Crate | Findings |
|---|---|
| mai_android_platform | 103 |
| mai_core | 64 |
| mai_window_bridge | 48 |
| mai_audio_bridge | 38 |
| mai_security_manager | 23 |
| mai_notification_bridge | 22 |
| mai_clipboard_bridge | 17 |
| mai_input_bridge | 10 |
| mark_apk_inspector | 5 |
| **Total** | **330** |

## 4. Findings by lint

| Lint | Total | LINE_MATCHES_HEAD | CHANGED_OR_NEW_LINE | NEW_FILE_NOT_IN_HEAD |
|---|---:|---:|---:|---:|
| unused_imports | 154 | 151 | 2 | 1 |
| unused_variables | 44 | 44 | 0 | 0 |
| dead_code | 29 | 26 | 2 | 1 |
| clippy::derivable_impls | 29 | 28 | 0 | 1 |
| clippy::collapsible_if | 19 | 11 | 4 | 4 |
| clippy::ptr_arg | 8 | 8 | 0 | 0 |
| clippy::clone_on_copy | 5 | 5 | 0 | 0 |
| clippy::needless_borrow | 4 | 4 | 0 | 0 |
| clippy::field_reassign_with_default | 3 | 2 | 0 | 1 |
| clippy::useless_format | 3 | 3 | 0 | 0 |
| clippy::redundant_closure | 3 | 3 | 0 | 0 |
| clippy::unnecessary_lazy_evaluations | 3 | 3 | 0 | 0 |
| clippy::let_unit_value | 2 | 2 | 0 | 0 |
| clippy::unnecessary_map_or | 2 | 0 | 2 | 0 |
| clippy::unnecessary_cast | 1 | 0 | 0 | 1 |
| clippy::io_other_error | 1 | 0 | 0 | 1 |
| clippy::identity_op | 1 | 1 | 0 | 0 |
| clippy::large_enum_variant | 1 | 1 | 0 | 0 |
| clippy::should_implement_trait | 1 | 1 | 0 | 0 |
| deprecated | 1 | 1 | 0 | 0 |
| clippy::match_like_matches_macro | 1 | 1 | 0 | 0 |
| clippy::manual_map | 1 | 1 | 0 | 0 |
| clippy::manual_contains | 1 | 1 | 0 | 0 |
| clippy::manual_clamp | 1 | 1 | 0 | 0 |
| clippy::let_underscore_future | 1 | 1 | 0 | 0 |
| clippy::arc_with_non_send_sync | 1 | 1 | 0 | 0 |
| clippy::new_without_default | 1 | 1 | 0 | 0 |
| clippy::empty_line_after_doc_comments | 1 | 1 | 0 | 0 |
| **Total** | **330** | **310** | **10** | **10** |

Baseline summary: **310** findings sit on lines byte-identical to HEAD
(pre-existing lint debt), **10** are on changed/new lines, and **10** are in
files absent from HEAD (`NEW_FILE_NOT_IN_HEAD`). It is not valid to call the
whole 330 set pre-existing: only the 310 have baseline evidence.

## 5. Findings without baseline evidence (20)

| # | Baseline | File:Line | Lint | Message |
|---|---|---|---|---|
| 1 | CHANGED_OR_NEW_LINE | android/apk-installer/src/apk.rs:913 | dead_code | `parse_string_pool` is never used |
| 2 | CHANGED_OR_NEW_LINE | android/apk-installer/src/apk.rs:988 | dead_code | `read_start_element_package` is never used |
| 3 | CHANGED_OR_NEW_LINE | android/mai-android-platform/src/network.rs:424 | clippy::collapsible_if | `if` can be collapsed |
| 4 | CHANGED_OR_NEW_LINE | android/mai-android-platform/src/network.rs:447 | clippy::unnecessary_map_or | `map_or` can be simplified |
| 5 | CHANGED_OR_NEW_LINE | android/mai-android-platform/src/network.rs:504 | clippy::unnecessary_map_or | `map_or` can be simplified |
| 6 | CHANGED_OR_NEW_LINE | android/mai-android-platform/src/network.rs:523 | clippy::collapsible_if | `if` can be collapsed |
| 7 | CHANGED_OR_NEW_LINE | android/mai-android-platform/src/network.rs:537 | clippy::collapsible_if | `if` can be collapsed |
| 8 | CHANGED_OR_NEW_LINE | android/mai-android-platform/src/network.rs:556 | clippy::collapsible_if | `if` can be collapsed |
| 9 | CHANGED_OR_NEW_LINE | android/mai-core/src/runtime_driver.rs:9 | unused_imports | unused import: `MaiError` |
| 10 | CHANGED_OR_NEW_LINE | android/mai-security-manager/src/seccomp.rs:7 | unused_imports | unused import: `AsRawFd` |
| 11 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:22 | unused_imports | unused imports: `AppConfig`, `AppRuntimeInfo`, `AppState` |
| 12 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:27 | clippy::io_other_error | can be `std::io::Error::other(_)` |
| 13 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:92 | clippy::derivable_impls | `impl` can be derived |
| 14 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:134 | clippy::field_reassign_with_default | field assignment outside of initializer |
| 15 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:238 | dead_code | field `schema_version` is never read |
| 16 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:510 | clippy::collapsible_if | `if` can be collapsed |
| 17 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:517 | clippy::collapsible_if | `if` can be collapsed |
| 18 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:911 | clippy::collapsible_if | `if` can be collapsed |
| 19 | NEW_FILE_NOT_IN_HEAD | android/mai-core/src/app_registry.rs:1020 | clippy::collapsible_if | `if` can be collapsed |
| 20 | NEW_FILE_NOT_IN_HEAD | android/mai-android-platform/src/binder.rs:657 | clippy::unnecessary_cast | cast to the same type |

## 6. Classification by lint kind

| Class | Lints | Rationale |
|---|---|---|
| Correctness (behavior-affecting; verify before "cleanup" decisions) | `clippy::let_underscore_future` (1), `clippy::arc_with_non_send_sync` (1), `clippy::io_other_error` (1), `clippy::unnecessary_cast` (1) | `let_underscore_future` drops the future at `android/mai-window-bridge/src/window_manager.rs:135`; `subscribe` is `async` at `android/mai-window-bridge/src/hyprland_ipc.rs:184`, so the subscription future is never polled (real dropped-future bug). `arc_with_non_send_sync` at `android/mai-audio-bridge/src/pipewire_backend.rs:110` produces non-`Send`/`Sync` `Arc`s. The other two are API-modernization correctness (error construction / identity cast). |
| Refactor (structure only) | `clippy::collapsible_if` (19), `clippy::unnecessary_map_or` (2), `clippy::manual_map` (1), `clippy::manual_contains` (1), `clippy::manual_clamp` (1), `clippy::match_like_matches_macro` (1), `clippy::redundant_closure` (3), `clippy::needless_borrow` (4), `clippy::identity_op` (1), `clippy::large_enum_variant` (1), `clippy::let_unit_value` (2), `clippy::field_reassign_with_default` (3), `clippy::derivable_impls` (29), `clippy::new_without_default` (1), `clippy::should_implement_trait` (1), `clippy::empty_line_after_doc_comments` (1), `clippy::assign_op_pattern` (1) | Pure refactor opportunities; none change observable behavior by themselves. |
| Style / idiom | `unused_imports` (154), `unused_variables` (44), `unused_mut` (6), `dead_code` (29), `clippy::clone_on_copy` (5), `clippy::useless_format` (3), `clippy::unnecessary_lazy_evaluations` (3), `deprecated` (1) | Mostly mechanical. |
| Security-relevant | none identified | Clippy does not detect security defects; the security-relevant findings come from the source audit (`PERMISSION_POLICY_AUDIT.md`, `TRANSACTION_CONCURRENCY_AUDIT.md`, `APK_SIGNATURE_DESIGN.md`, `LIFECYCLE_AUDIT.md`). |

## 7. Per-file line appendix

Full per-file, per-lint, per-line listing is in
`android\target\f9-verify\logs\clippy-grouped.md`.
Top affected files (total findings):
- `android/mai-android-platform/src/lib.rs` — 38
- `android/mai-core/src/metadata.rs` — 19
- `android/mai-android-platform/src/network.rs` — 19
- `android/mai-android-platform/src/storage.rs` — 15
- `android/mai-notification-bridge/src/lib.rs` — 14
- `android/mai-window-bridge/src/lib.rs` — 13
- `android/mai-android-platform/src/image.rs` — 13
- `android/mai-core/src/ipc.rs` — 12
- `android/mai-audio-bridge/src/pipewire_backend.rs` — 11
- `android/mai-window-bridge/src/window_manager.rs` — 10
- `android/mai-android-platform/src/container.rs` — 10

## 8. Explicit non-goals (honored)

- No lint configuration removed/edited.
- No `allow` attributes added, no `-A` flags used, `-D warnings` unchanged.
- No crate skipped; the run simply never reached 3 crates (dependency build
  abort). No test was modified to go green.

## 9. Recommendation

- The 310 baseline findings are pre-existing debt; the 20 without baseline
  evidence (10 changed-line + 10 new-file) need individual review.
- Highest-value correctness items: `let_underscore_future`
  (window_manager.rs:135), `arc_with_non_send_sync`
  (pipewire_backend.rs:110), plus the untracked-file findings in
  `app_registry.rs` and `binder.rs`.
- All Critical/High security findings are documented in the other F.10
  audit reports; Clippy cleanup is a separate future milestone.
