# F.13 Regression Test Results

Milestone: M4.18.9F.13
Baseline HEAD: `9718e29918c74126348dea7b0d939dce3a088e07` (branch `main`, unchanged)
Status: **All gates executed; check/test/doctest/clippy PASS; fmt FAIL (pre-existing); clippy -D warnings FAIL (pre-existing); git diff --check PASS**

---

## 1. Environment and deviation note

The task specified `android/target/f13-verify` as the verification target
directory. That H: target directory hung in an uninterruptible 9p RPC
(`p9_client_rpc`) during the `wayland-protocols` build script (observed for
more than 8 minutes), so the compile/test gates could not complete there.

Fallback used (documented, not silent):

- Target directory: `/var/tmp/f13-verify` (ext4, on the WSL distro root)
  instead of `android/target/f13-verify`.
- All toolchain/cache access remained H:-resident (`H:\MarkLinuxRust`);
  no C: toolchain/cache was used, no dependency was downloaded
  (`--locked --offline`), and no new dependency was added.
- Logs were written under `android/target/f13-logs/` as required.

The H: target directory attempt is recorded in `android/target/f13-logs/`
(history: `check.log` from the first run). The final numbers below come from
the ext4-target run (`summary-final.txt`).

---

## 2. Command matrix

| # | Command | Exit | Result |
|---|---|---|---|
| 1 | `cargo check --workspace --all-targets --locked --offline` | 0 | PASS (no errors) |
| 2 | `cargo test --workspace --all-targets --locked --offline` | 0 | PASS (304 passed, 0 failed, 1 ignored; 20 test binaries) |
| 3 | `cargo test --workspace --doc --locked --offline` | 0 | PASS (8 doctests: 1 normal + 7 compile-fail; 0 failed) |
| 4 | `cargo fmt --all -- --check` | 1 | FAIL (17 pre-existing files need reformatting; none of the F.13-touched files) |
| 5 | `cargo clippy --workspace --all-targets --locked --offline` | 0 | PASS (exit 0; 133 warning lines from pre-existing lint debt) |
| 6 | `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 101 | FAIL (73 error lines; pre-existing lint debt) |
| 7 | `git diff --check` | 0 | PASS |

Command logs: `android/target/f13-logs/check.log`, `test.log`, `doctest.log`,
`fmt.log`, `clippy.log`, `clippy_deny.log`, `git_diff_check.log`.
Summary with per-command exits: `android/target/f13-logs/summary-final.txt`.

---

## 3. Test totals

`cargo test --workspace --all-targets --locked --offline`:

- Test binaries: **20**
- Total passed: **304**
- Total failed: **0**
- Total ignored: **1**

Ignored test: `app_registry::tests::registry_child_writer` (child-process
helper; invoked by `registry_cross_process_writes_merge`, which is a real
two-process test and is not ignored).

Baseline (F.12, without `--all-targets`): 271 passed, 0 failed, 0 ignored,
19 binaries. The F.13 delta includes the new F.13 regression tests plus the
`--all-targets` inclusion of example targets. All 20 binaries reported
`test result: ok` (0 failed).

Doctests (`cargo test --workspace --doc --locked --offline`): 8 total
(1 normal + 7 compile-fail). All 8 passed (compile-fail doctests fail to
compile, which is their pass condition). 0 failed.

---

## 4. Compile-fail doctests (boundary locks)

Seven `compile_fail` doctests exist:

- `ApkInstaller::install_apk` — external call to a `pub(crate)` method
  (`android/mai-package-manager/src/apk_installer.rs:43`).
- `ApkInstaller::update_package` — external call to a `pub(crate)` method
  (`apk_installer.rs:53`).
- `ApkInstaller::remove_package` — external call to a `pub(crate)` method
  (`apk_installer.rs:63`).
- `TransactionAuthorization` tuple constructor — private field
  (`android/mai-package-manager/src/transaction.rs:146`).
- `TransactionAuthorization` struct literal — private fields
  (`transaction.rs:152`).
- `VerifiedSignature` struct literal — private field
  (`android/mai-package-manager/src/types.rs:118`).

These lock in the external-Cargo boundary for install, update, remove, token
minting, and VerifiedSignature construction.

---

## 5. Formatting

`cargo fmt --all -- --check` exits 1. The files that rustfmt flags are all
pre-existing and none is F.13-touched:

- `android/mai-android-runtime/src/lib.rs`
- `android/mai-clipboard-bridge/src/lib.rs`
- `android/mai-graphics-bridge/src/android_listener.rs`
- `android/mai-graphics-bridge/src/drm.rs`
- `android/mai-graphics-bridge/src/egl.rs`
- `android/mai-graphics-bridge/src/gles.rs`
- `android/mai-graphics-bridge/src/lib.rs`
- `android/mai-graphics-bridge/src/surface.rs`
- `android/mai-graphics-bridge/src/virgl.rs`
- `android/mai-graphics-bridge/src/vulkan.rs`
- `android/mai-notification-bridge/src/lib.rs`
- `android/mai-notification-bridge/src/notification_manager.rs`
- `android/mai-window-bridge/src/hyprland_ipc.rs`
- `android/mai-window-bridge/src/lib.rs`
- `android/mai-window-bridge/src/surface_control.rs`
- `android/mai-window-bridge/src/surface_sync.rs`
- `android/mai-window-bridge/src/window_manager.rs`

The seven F.13-touched source files were formatted with
`rustfmt --edition 2024` (the crates declare `edition = "2024"`) and now pass
`rustfmt --edition 2024 --check` individually. Mass-formatting the remaining
files was not performed (out of scope).

---

## 6. Clippy

Without `-D warnings` (command 5): exit 0. 133 warning lines total
(pre-existing lint debt: dead code, unused variables/imports, `Arc` not
`Send`/`Sync`, `large_enum_variant`, etc.).

With `-D warnings` (command 6): exit 101. 73 error lines (the same lint
instances promoted to errors). No new lint was introduced by the F.13
changes; the findings are pre-existing.

---

## 7. Cross-process Registry test

`registry_cross_process_writes_merge` (`android/mai-core/src/app_registry.rs`)
is a real two-process test: the parent spawns the current test executable as
a child (`--ignored --exact app_registry::tests::registry_child_writer` with
`MAI_REGISTRY_CHILD_DIR`), the child registers 10 apps, the parent registers
10 other apps, then reload and asserts all 20 entries are present. It passed
as part of the `cargo test --workspace --all-targets` run. The in-process
mutex is not claimed as cross-process safety.

---

## 8. Regression test inventory (F.13)

Deterministic, sleep-free tests were used for cancellation, timeout, PID
checks and signature/permission boundaries; see the milestone reports
(`PERSISTENCE_CANCELLATION.md`, `PERSISTENCE_ERROR_SEMANTICS.md`,
`LIFECYCLE_CRASH_RECOVERY.md`, `APK_SIGNATURE_TRUST_BOUNDARY.md`).

---

## 9. Verdict

- `cargo check --workspace --all-targets --locked --offline`: **PASS (exit 0)**.
- `cargo test --workspace --all-targets --locked --offline`: **PASS (304 passed, 0 failed, 1 ignored, 20 binaries)**.
- `cargo test --workspace --doc --locked --offline`: **PASS (8 doctests, 0 failed)**.
- `cargo fmt --all -- --check`: **FAIL (exit 1) — pre-existing files only**.
- `cargo clippy --workspace --all-targets --locked --offline`: **PASS (exit 0; pre-existing warnings)**.
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`: **FAIL (exit 101; pre-existing debt)**.
- `git diff --check`: **PASS (exit 0)**.
- Runtime verification: **NOT RUN** (no Android runtime).
- Independent audit: **NOT RUN** (see `INDEPENDENT_AUDIT.md`).
