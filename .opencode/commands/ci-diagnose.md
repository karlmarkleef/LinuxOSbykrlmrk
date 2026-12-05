---
name: ci-diagnose
description: Diagnose CI configuration and results in Mark Linux (GitHub Actions rust.yml).
---

# /ci-diagnose

Diagnose CI configuration and results in Mark Linux.

## What it does

- Inspects `.github/workflows/rust.yml`.
- Summarizes CI jobs: static-checks, unit-tests, build-recovery-image, boot-test-uefi, boot-test-bios.
- Reports CI environment (ubuntu-latest, Rust stable, QEMU/OVMF).

## Usage

```
/ci-diagnose
```

## Output

- Workflow file path.
- Job summary with names and purposes.
- CI environment details.
- Recommendations (read-only; does not modify CI).
