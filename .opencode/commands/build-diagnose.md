---
name: build-diagnose
description: Diagnose the Mark Linux build pipeline (Cargo workspace, reproducible builds, artifacts).
---

# /build-diagnose

Diagnose the Mark Linux build pipeline.

## What it does

- Runs `cargo check --workspace` and `cargo clippy --workspace`.
- Reviews build scripts.
- Verifies artifact reproducibility concerns.

## Usage

```
/build-diagnose
```

## Output

- Compilation check result (PASS/FAIL with output).
- Clippy result (PASS/FAIL with output).
- Build scripts found.
- Artifact verification notes.
