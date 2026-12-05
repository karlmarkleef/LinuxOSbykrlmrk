---
name: release-check
description: Check release readiness for Mark Linux (build, tests, artifacts, checksums, docs).
---

# /release-check

Check release readiness for Mark Linux.

## What it does

- Verifies `cargo check --workspace` passes.
- Verifies `cargo test --workspace` passes.
- Verifies `cargo fmt --all -- --check` passes.
- Verifies `cargo clippy --workspace` passes.
- Checks for ISO/recovery artifacts and checksums.
- Confirms documentation is up to date.

## Usage

```
/release-check
```

## Output

- Per-check PASS/FAIL/UNVERIFIED verdicts.
- Overall release readiness verdict.
- Artifact checksums (actual values).
- Remaining blockers.
