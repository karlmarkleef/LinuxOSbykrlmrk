---
name: regression-analysis
description: Regression investigation procedures for Mark Linux. Root cause analysis, build failures, runtime failures.
---

# Regression Analysis Skill

## Purpose

Actionable procedures for regression investigation in Mark Linux.

## When to invoke

Use when the task involves identifying when and why a regression was introduced, or investigating build/runtime failures.

## Procedures

### 1. Capture actual error output

Run the failing command and capture full output:

```powershell
cargo check --workspace 2>&1
cargo test --workspace 2>&1
```

### 2. Identify the failing component

Determine which crate, module, or function is failing from compiler output.

### 3. Trace the failure through dependencies

Follow the error back to its origin through the call stack and dependency graph.

### 4. Classify the error

- Environmental: missing toolchain, wrong target, missing system libraries.
- Architectural: design mismatch, interface incompatibility.
- Implementation: bug in code, type error, logic error.

### 5. Form competing hypotheses

Each hypothesis must be testable and identify what evidence would confirm or refute it.

### 6. Run git history to find regressions

```powershell
git log --oneline -20
git diff <old-commit> <new-commit> -- <affected-file>
```

## Constraints

- Never claim a root cause merely because a proposed fix appears plausible.
- Report evidence, not speculation.
- Avoid repeatedly applying ineffective workarounds.

## Output

Report findings with actual error output, file:line references, hypotheses tested, root cause (confirmed), and recommendations.
