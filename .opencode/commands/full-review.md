---
name: full-review
description: Run a full review of Mark Linux (architecture, Rust checks, tests, security, boot).
---

# /full-review

Run a comprehensive review of Mark Linux.

## What it does

Combines architecture-review, rust-check, rust-test, security-audit, boot-review, and dependency-audit into a single structured report.

## Usage

```
/full-review
```

## Output

- Combined report with sections for each sub-review.
- Overall PASS/FAIL/UNVERIFIED verdict.
- All evidence and file:line references.
