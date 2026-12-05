---
name: documentation-check
description: Check Mark Linux documentation coverage and consistency.
---

# /documentation-check

Check Mark Linux documentation coverage and consistency.

## What it does

- Inspects `docs/`, `docs/AI/NEMOTRON_AGENT/`, and crate-level `README.md` files.
- Checks for public API doc comments (`///`) in Rust source.
- Identifies missing or outdated documentation.

## Usage

```
/documentation-check [crate-name]
```

## Output

- Documentation files found (file paths).
- Missing doc comments summary.
- Outdated documentation candidates.
- Recommendations (read-only).
