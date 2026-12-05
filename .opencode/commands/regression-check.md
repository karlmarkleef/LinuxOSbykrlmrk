---
name: regression-check
description: Investigate a regression in Mark Linux (root cause analysis, build/runtime failures).
---

# /regression-check

Investigate a regression in Mark Linux.

## What it does

- Captures actual error output from failing commands.
- Identifies the failing component.
- Traces the failure through dependencies.
- Classifies the error (environmental, architectural, implementation).
- Forms competing hypotheses.

## Usage

```
/regression-check <failing-command-or-symptom>
```

## Output

- Actual error output captured.
- Failing component identified.
- Error classification.
- Hypotheses tested and results.
- Root cause (confirmed, not speculated) or remaining uncertainty.
