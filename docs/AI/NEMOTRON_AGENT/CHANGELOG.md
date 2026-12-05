# Changelog — Mark Nemotron Cognitive Intelligence System

## Unreleased

### Added
- `REASONING.md` — Structured problem solving: facts/assumptions/hypotheses/unknowns separation, multi-perspective analysis, contradiction detection.
- `LONG_TASKS.md` — Checkpoint-based multi-session task management without persistent memory.
- `MARK_LINUX_ENGINEERING.md` — Project domain knowledge: workspace structure, priorities, protected infrastructure, VM preference.
- `docs/AI/NEMOTRON_AGENT/COGNITIVE_SYSTEM_DESIGN.md` — Cognitive system architecture and module interaction flow.
- `docs/AI/NEMOTRON_AGENT/SOURCE_TRACEABILITY.md` — Mechanism-to-file traceability matrix for all source sections.
- `docs/AI/NEMOTRON_AGENT/CHANGELOG.md` — This file.

### Changed
- `mark-nemotron.md` — Rewritten to explicitly load all 11 cognitive modules by path with load conditions; added instruction priority hierarchy; added subagent roster with module assignments; integrated REASONING, LONG_TASKS, MARK_LINUX_ENGINEERING into the 6-phase workflow.
- `mark-explorer.md` — Added module load references (REASONING, CONTEXT, TOOL_MAPPING, MARK_LINUX_ENGINEERING).
- `mark-architect.md` — Added module load references (REASONING, CODING, CONTEXT, MARK_LINUX_ENGINEERING).
- `mark-debugger.md` — Added module load references (DEBUGGING, REASONING, CONTEXT, TOOL_MAPPING); added hypothesis testing step.
- `mark-reviewer.md` — Added module load references (VERIFICATION, REASONING, CODING, CONTEXT); added PASS/FAIL/BLOCKED/UNVERIFIED distinction.
- `CORE.md` — Expanded with instruction priority hierarchy, cognitive module loading table, and PASS/FAIL/BLOCKED/UNVERIFIED reporting.
- `PLANNING.md` — Expanded with rollback requirements, acceptance criteria, and detailed phase-by-phase procedure.
- `CODING.md` — Expanded with crate boundary inspection, caller/downstream analysis, and workspace dependency rules.
- `DEBUGGING.md` — Expanded to 11-step procedure with competing hypotheses and minimal test design.
- `VERIFICATION.md` — Added self-review checklist before declaring complete and PASS/FAIL/BLOCKED/UNVERIFIED distinction.
- `CONTEXT.md` — Expanded with important decisions, existing project instructions, and context waste avoidance.
- `TOOL_MAPPING.md` — Expanded with tool intelligence rules, removed functionality table, and Nemotron-specific limitations.
- `SOURCE_ATTRIBUTION.md` — Expanded with full PRESERVE/ADAPT/IMPROVE/REPLACE/DISCARD classification (28 mechanisms).
- `ARCHITECTURE.md` — Updated to reflect 11-module structure, 4 subagents, module interaction flow.
- `MIGRATION_REPORT.md` — No content change (original classification preserved).
- `COMPATIBILITY_MATRIX.md` — No content change (original compatibility preserved).
- `VALIDATION_REPORT.md` — No content change (original static validation preserved).
- `RUNTIME_VALIDATION_REPORT.md` — No content change (original M4 report preserved).

### Removed
- Nothing removed from existing implementation; all prior files preserved.

### Not Implemented (Runtime Limitations)
- Live agent execution through OpenCode registry — requires live session.
- Model inference through Kilo Gateway — requires live session.
- Vision capability — gateway-level support unverified.
- Subagent invocation — requires live session.

## Version: 2.0 (Cognitive Intelligence Upgrade)
## Previous Version: 1.0 (Base Adaptation)
