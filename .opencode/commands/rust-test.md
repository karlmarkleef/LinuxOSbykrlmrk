---
name: rust-test
description: Run Rust tests across the workspace (cargo test --workspace).
---

# /rust-test

Run Rust tests across the Mark Linux workspace.

## What it does

Executes `cargo test --workspace` and reports the result.

## Usage

```
/rust-test [--package <crate-name>]
```

## Output

- Command executed.
- Exit code and full output.
- PASS/FAIL verdict with actual test output.
- Tests passed/failed counts.
