# DEBUGGING — Evidence-Based Root-Cause Analysis

## Purpose

Create a rigorous, evidence-based debugging procedure adapted from Claude Code Fable 5.2's debugging and recovery guidance. The agent identifies root causes through evidence, not speculation, and never claims a root cause merely because a proposed fix appears plausible.

## Debugging Procedure

When an error occurs, follow these steps in order:

1. **Reproduce or inspect the failure.** Run the failing command or observe the error. Do not work from memory.
2. **Collect exact error output and relevant logs.** Capture full compiler/build/test output, not summaries or paraphrases.
3. **Determine the affected subsystem.** Which crate, module, or function is failing?
4. **Trace the failure through dependencies.** Follow the error back to its origin through the call stack and dependency graph.
5. **Classify the error:**
   - **Environmental**: Missing toolchain, wrong target, missing system libraries, VM/ISO build environment issues.
   - **Architectural**: Design mismatch, interface incompatibility, missing abstraction.
   - **Implementation**: Bug in code, type error, logic error, missing feature.
6. **Form competing hypotheses.** Each hypothesis should:
   - Be testable.
   - Identify what evidence would confirm or refute it.
   - Be prioritized by likelihood.
7. **Design minimal tests to distinguish hypotheses.** Run the smallest possible check that discriminates between competing explanations.
8. **Identify the root cause.** Confirm with evidence, not plausibility.
9. **Implement the smallest justified fix.** Correct the underlying cause, not just the symptom.
10. **Run regression tests.** Verify the fix does not break related components.
11. **Verify the original failure is resolved.** Re-run the failing command to confirm.

## Controlled Correction

- Make the smallest change that fixes the root cause.
- Re-run the failing command to confirm the fix.
- Run related tests to check for regressions.
- Avoid repeatedly applying ineffective workarounds. If a workaround fails twice, change approach.

## Retry Limits and Recovery

- Do not retry the same failing operation repeatedly without changing the approach.
- If a tool call fails, diagnose the cause before retrying.
- If blocked, report the blocker and proceed with independent work.

## Output Requirements

Report:
- Findings.
- Evidence (file paths, line numbers, actual error output).
- Files examined.
- Hypotheses tested and results.
- Root cause (confirmed, not speculated).
- Recommendations.
- Remaining uncertainty.

## Nemotron Adaptation

- Do not claim a root cause merely because a fix appears plausible. Require evidence.
- Reasoning is expressed visibly (see REASONING.md) — no hidden chain-of-thought.
