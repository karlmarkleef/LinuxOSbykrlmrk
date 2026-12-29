# M4.18.9F.12 - Verification Log

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Environment

All commands ran inside WSL distribution `MarkLinuxBuildTools` with the
H:-resident offline toolchain/cache:

```text
CARGO_HOME=/mnt/h/MarkLinuxRust/cargo-home
RUSTC=/mnt/h/MarkLinuxRust/toolchain/bin/rustc
RUSTDOC=/mnt/h/MarkLinuxRust/toolchain/bin/rustdoc
CARGO_NET_OFFLINE=true
LIBSECCOMP_LIB_PATH=/mnt/h/MarkLinuxRust/system-libs
CARGO_TARGET_DIR=/mnt/h/LinuxOSbykrlmrk/android/target/f12-verify
TMPDIR=/tmp
```

Toolchain:

```text
rustc 1.89.0 (29483883c 2025-08-04)
cargo 1.89.0 (c24d10642 2025-06-04)
rustfmt 1.8.0-stable (29483883ee 2025-08-04)
```

Every Cargo command used `--locked --offline`. No `cargo fetch`, download,
`rustup`, C: toolchain, or network-backed operation occurred. Verification
driver: `android/target/f9-verify/logs/f12-verify.sh`. Formatting of the
F.12-touched files was done with
`android/target/f9-verify/logs/f12-format-touched.sh`.

## 2. Check

```text
cargo check --workspace --all-targets --locked --offline
```

Exit: **0 (PASS)**. Log: `android/target/f12-logs/check-f12.log`.

## 3. Tests

```text
cargo test --workspace --all-targets --locked --offline
```

Exit: **0 (PASS)**.

- 19 test binaries
- 271 passed
- 0 failed
- 0 ignored

Delta vs F.11: 246 -> 271 (+25 library tests):
9 registry + 10 permission + 6 lifecycle.

Log: `android/target/f12-logs/test-f12.log`.

## 4. Doctests

```text
cargo test --workspace --doc --locked --offline
```

Exit: **0 (PASS)**.

- 5 doctests passed: 1 ordinary + 4 compile-fail
  - 2 compile-fail on `ApkInstaller` (inherent `pub(crate)` boundary:
    `install_apk`, `update_package`)
  - 1 ordinary on `TransactionAuthorization` (public type path)
  - 2 compile-fail on `TransactionAuthorization` (crate-private `new()`
    constructor; private tuple field)
- 0 failed, 0 ignored

Log: `android/target/f12-logs/doctest-f12.log`.

## 5. Formatting

### Android workspace

```text
cd android
cargo fmt --all -- --check
```

Exit: **1 (FAIL)** - pre-existing debt outside the F.12 edit scope.

- 17 unique files
- 45 diff entries
- **none** of the 16 F.12-touched files appears in the diff

The 17 files are in `mai-android-runtime`, `mai-clipboard-bridge`,
`mai-graphics-bridge`, `mai-notification-bridge`, and `mai-window-bridge`.

### Root workspace

```text
cd H:\LinuxOSbykrlmrk
cargo fmt --all -- --check
```

Exit: **0 (PASS)**. Log:
`android/target/f12-logs/fmt-check-root-f12.log`.

F.12 formatted only its own touched files with
`rustfmt --edition 2024` (script:
`android/target/f9-verify/logs/f12-format-touched.sh`).

## 6. Clippy

### Plain gate

```text
cargo clippy --workspace --all-targets --locked --offline
```

Exit: **0**. 132 `^warning:` lines; 7 Clippy-lint instances remain
(6 `arc_with_non_send_sync`, 1 `large_enum_variant`, both DEFERRED).
Before/after: 161 -> 132 warning lines; 29 -> 7 Clippy-lint instances.
Log: `android/target/f12-logs/clippy-f12-final.log`.

### Deny-warnings gate

```text
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
```

Exit: **101 (FAIL)**. Pre-existing rustc dead-code/unused warnings are
promoted to errors across non-F.12 crates; the 7 deferred Clippy lints are
also denied. Log: `android/target/f12-logs/clippy-deny-f12.log`.

This gate is reported as FAIL, not waived or silenced.

## 7. Git

```text
git rev-parse HEAD            -> 9718e29918c74126348dea7b0d939dce3a088e07
git branch --show-current     -> main
git status --porcelain | wc -l -> 226
git diff --check              -> exit 0
```

Status composition: 81 modified, 144 untracked, 1 deleted (same as baseline).
`git diff --check` emits only a pre-existing CRLF notice for
`android/mai-security-manager/src/seccomp.rs`; exit 0.
Logs: `android/target/f12-logs/{head-f12.txt,git-status-f12.txt,git-diff-check-f12.log}`.

No reset, clean, stash, checkout/restore, commit, or push was run.

## 8. Result matrix

| Gate | Result |
|---|---|
| `cargo check` | PASS |
| `cargo test` | PASS (271/271) |
| `cargo test --doc` | PASS (5/5) |
| Android `cargo fmt --check` | FAIL (17 pre-existing files; none F.12-touched) |
| Root `cargo fmt --check` | PASS |
| `cargo clippy` | PASS (exit 0; 7 deferred lints) |
| `cargo clippy -D warnings` | FAIL (pre-existing debt + 7 deferred) |
| `git diff --check` | PASS |
