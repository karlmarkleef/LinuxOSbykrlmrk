# M4.18.9F.12 - Clippy Remediation Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Commands

Both runs used the same offline environment and target directory:

```text
source android/target/f9-verify/logs/f11env.sh
CARGO_TARGET_DIR=/mnt/h/LinuxOSbykrlmrk/android/target/f12-verify
cargo clippy --workspace --all-targets --locked --offline
```

Logs:

- before: `android/target/f12-logs/clippy-f12-full.log`
- after: `android/target/f12-logs/clippy-f12-final.log`

## 2. Before / after

| Metric | Before F.12 | After F.12 |
|---|---|---|
| `^warning:` lines | 161 | 132 |
| Clippy-lint instances | 29 | 7 |
| Clippy exit code | 0 | 0 |

Clippy-lint instances removed: 22.

## 3. Lints fixed

| Lint | Count | Fix |
|---|---|---|
| `ptr_arg` | 8 | `&PathBuf` -> `&Path` in `mai-android-platform` (image/storage/lib); callers coerce automatically |
| `field_reassign_with_default` | 6 | struct literals with `..Default::default()` (sandbox strict/minimal, audio tests, app-registry) |
| `await_holding_lock` | 3 | scoped `std::sync::RwLock` guard before the async save; async persist lock still spans the critical section |
| `deprecated base64::encode` | 1 | `base64::Engine::encode` |
| `type_complexity` | 1 | `ParsedAndroidManifest` type alias |
| `should_implement_trait` / `derivable_impls` | 1 | `SampleFormat` derives `Default` with `#[default] F32LE` |
| `empty_line_after_doc_comments` | 1 | dangling `///` converted to regular `//` comments |
| `unusual_byte_groupings` | 1 | `0x0605_4B50` |
| `double_parens` | 1 | removed redundant parentheses |
| unreachable match arms (rustc) | 2 | removed `_` arms after all `DrmFormat` variants were listed |
| unused imports / variables / dead field (rustc) | 5 | removed `AsyncWriteExt` imports, `_apk_path`, unused test binding, dead `schema_version` field |

No blanket `#[allow(...)]` was added and no `unsafe impl Send/Sync` was
introduced.

## 4. Remaining Clippy lints (DEFERRED)

| Lint | Count | Sites | Reason |
|---|---|---|---|
| `arc_with_non_send_sync` | 6 | `mai-graphics-bridge/src/{backend,lib}.rs`, `mai-audio-bridge/src/pipewire_backend.rs` | The `Arc` values wrap backend handles that are not `Send + Sync` by design. Making them `Send/Sync` would change the threading model and require an unsafe assertion or a backend redesign; both are out of F.12 scope. |
| `large_enum_variant` | 1 | `mai-core/src/lib.rs` `RuntimeCommand::RegisterApp(AppConfig)` | Boxing the variant changes a public enum's layout/API for a warning-only optimization. Deferred to an API-breaking milestone. |

Both are recorded as DEFERRED, not suppressed with `#[allow]`.

## 5. `-D warnings` gate

`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`
exits **101**. The failure is dominated by pre-existing rustc lint debt that
is outside the F.12 edit scope:

| Kind | Count |
|---|---|
| unused variables | 28 |
| never-read fields | 23 (13 single + 8 pairs + 2 triples) |
| unused imports | 3 |
| never-used functions | 2 |
| never-used methods | 1 |
| variable assigned but never used | 1 |
| `arc_with_non_send_sync` | 1 (aggregated) |
| `large_enum_variant` | 1 |

Total: 72 `error:` lines in the deny log (57 rustc lint/deny lines plus
7 `could not compile` summary lines).

These dead-code/unused stubs exist across `mai-android-runtime`,
`mai-graphics-bridge`, `mai-window-bridge`, `mai-audio-bridge`,
`mai-android-platform`, and others; removing them would be a broad
non-F.12 cleanup and risks changing placeholder semantics. They are recorded
as remaining debt in `REMAINING_BLOCKERS.md`.

The plain Clippy gate (`cargo clippy`, warnings allowed) is clean: exit 0.

## 6. Reconciliation

| Requirement | Status |
|---|---|
| Fix correctness-relevant Clippy lints | PASS (22 of 29 instances fixed) |
| No blanket `#[allow]` | PASS |
| No semantics changes only to silence warnings | PASS |
| Remaining lints classified with rationale | PASS (7 deferred) |
| `-D warnings` gate green | FAIL (pre-existing debt + 7 deferred) |
