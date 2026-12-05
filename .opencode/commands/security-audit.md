---
name: security-audit
description: Perform a read-only security audit of Mark Linux (static analysis, dependency audit, secrets scan).
---

# /security-audit

Perform a read-only security audit of Mark Linux.

## What it does

- Runs `cargo clippy --workspace --all-targets`.
- Audits for `unsafe` blocks.
- Audits for `.unwrap()`/`.expect()` in library code.
- Scans for hardcoded secrets (passwords, tokens, API keys).
- Reviews `Cargo.lock` dependencies.

## Usage

```
/security-audit
```

## Output

- Findings ranked most-severe first.
- Evidence (file:line, dependency references).
- Verdict: CONFIRMED or PLAUSIBLE for each finding.
- Read-only; no files modified.
