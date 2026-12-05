---
name: architecture-review
description: Review the Mark Linux system architecture: cross-crate dependencies, boundaries, and maintainability.
---

# /architecture-review

Review the Mark Linux system architecture.

## What it does

- Inspects the Cargo workspace structure and cross-crate dependencies.
- Identifies crate boundaries and inter-crate dependencies.
- Reviews architecture documentation (`docs/`, `docs/AI/NEMOTRON_AGENT/`).
- Reports architectural risks and maintainability concerns.

## Usage

```
/architecture-review [crate-name]
```

Optional `crate-name` narrows the review to a specific crate.

## Output

- Crate dependency graph summary.
- Boundary violations or tight couplings identified.
- Missing or outdated documentation.
- Recommendations (read-only; no files modified).
