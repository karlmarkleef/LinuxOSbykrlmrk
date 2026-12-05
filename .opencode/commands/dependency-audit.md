---
name: dependency-audit
description: Audit Cargo dependencies for Mark Linux (versions, vulnerabilities, workspace consistency).
---

# /dependency-audit

Audit Cargo dependencies for Mark Linux.

## What it does

- Reviews root `Cargo.toml` `[workspace.dependencies]`.
- Reviews individual crate `Cargo.toml` files for dependency consistency.
- Inspects `Cargo.lock` for pinned versions.
- Flags dependencies not in workspace.dependencies.

## Usage

```
/dependency-audit [crate-name]
```

## Output

- Workspace dependencies summary.
- Per-crate dependency deviations.
- `Cargo.lock` pinned versions note.
- Recommendations (read-only).
