# M4.18.9F.11 - Verification Log

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

All cargo commands were run inside the WSL `MarkLinuxBuildTools`
session with the exported H:-resident toolchain/cache environment
(see `android/target/f9-verify/logs/f11env.sh`). The F.11 target
directory is `android/target/f11-verify`.

## 1. Command results

| Command | Exit | Result |
|---|---|---|
| `cargo check --workspace --locked --offline` | 0 | PASS (all crates compiled; warnings only) |
| `cargo test --workspace --all-targets --locked --offline` | 0 | PASS (19 test binaries; 246 passed, 0 failed, 0 ignored) |
| `cargo fmt --all -- --check` | 1 | FAIL (125 files need reformatting; pre-existing repo-wide debt) |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 101 | FAIL (~152 clippy findings remain; 11 of the 163 warning lines are cargo `[profile]` notices) |

Logs (latest clean run):

- check: `android/target/f9-verify/logs/f11-verify/check-final.log`
- test: `android/target/f9-verify/logs/f11-verify/test-final.log`
- fmt: `android/target/f9-verify/logs/f11-verify/fmt-final.log`
- clippy: `android/target/f9-verify/logs/f11-verify/clippy-final.log`
- summary: `android/target/f9-verify/logs/f11-verify/run-summary.txt`

## 2. Test counts

`grep -c 'test result: ok'` on the test log: 19 test binaries,
0 `test result: FAILED`. Total passed: 246, 0 failed, 0 ignored.

Per-binary counts (from the test log): 15, 0, 11, 15, 5, 0, 34,
67, 5, 0, 0, 19, 5, 0, 40, 5, 7, 16, 2.

## 3. Formatting

`cargo fmt --all -- --check` exits 1 with `Diff in` entries for 125
files. The formatting debt is pre-existing (the repository was not
rustfmt-clean at baseline). No mass reformat was performed to avoid
unrelated changes.

## 4. Clippy

Without `-D warnings`, `cargo clippy --workspace --all-targets
--locked --offline` exits 0 with warnings. Warning lines: 163.
Of those, 11 are cargo `[profile]` notices for non-root workspace
members; 152 are rustc/clippy diagnostics (dead code, unused
variables, `ptr_arg`, `arc_with_non_send_sync`,
`await_holding_lock`, `field_reassign_with_default`, type
complexity, etc.).

## 5. Offline constraints

All commands used `--locked --offline`. No dependency was added.
No `cargo fetch` or download was performed.
