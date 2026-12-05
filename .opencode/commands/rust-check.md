---
name: rust-check
description: Run Rust compilation checks across the workspace (cargo check --workspace).
---

# /rust-check

Run Rust compilation checks across the Mark Linux workspace.

## What it does

Executes `cargo check --workspace` and reports the result.

## Usage

```
/rust-check [--package <crate-name>]
```

## Output

- Command executed.
- Exit code and full output.
- PASS/FAIL verdict with actual compiler output.
- Files with errors (file:line) if any.
