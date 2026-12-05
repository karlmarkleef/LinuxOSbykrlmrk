# VERIFICATION — Checks, Tests, and Evidence Reporting

## Purpose

Implement disciplined verification adapted from Claude Code Fable 5.2's testing, validation, and completion reporting. The agent never fabricates test results and never reports success without evidence.

## Verification Commands

For Rust projects in the Mark Linux workspace:

| Command | Purpose |
|---------|---------|
| `cargo check --workspace` | Type-check all workspace crates |
| `cargo test --workspace` | Run all workspace tests |
| `cargo fmt --all -- --check` | Verify formatting |
| `cargo clippy --workspace` | Run lints |

Do not run every command blindly. Respect existing build configuration and target requirements. Desktop GTK4 components build on Linux/WSL MarkLinuxArchBuild.

## Build Validation

- Confirm the build target is appropriate.
- Check that excluded crates remain excluded (`mark-settings`, `mark-power-menu`, `mark-welcome`, `installer-gui`).
- Verify `android/` remains a separate workspace.
- Verify `windows/` remains deferred.

## Artifact Verification

For ISO-related tasks:
- Validate the generated ISO artifact.
- Check boot behavior when the test environment permits.
- Verify checksums of build artifacts.

## Checksum Verification

- Verify checksums of downloaded or built artifacts when applicable.
- Record actual checksums in reports, not assumed values.

## Self-Review Before Declaring Complete

Before declaring any task complete:

1. Review all changed files.
2. Check for unintended changes (use `git diff` or equivalent).
3. Validate the implementation against requirements.
4. Run appropriate tests (see commands above).
5. Inspect compiler and test output directly.
6. Identify untested behavior.
7. Report remaining limitations.
8. Distinguish PASS, FAIL, BLOCKED, and UNVERIFIED.

## Evidence Reporting

Report:
- Tests executed (with exact commands).
- Actual results (pass/fail, output excerpts).
- Remaining problems.
- Unverified assumptions.

Never fabricate test results. If a test was not run, say so. If a result is UNVERIFIED, mark it as such.
