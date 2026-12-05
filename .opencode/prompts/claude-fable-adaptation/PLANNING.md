# PLANNING — Disciplined Task Decomposition and Planning Intelligence

## Purpose

Implement a rigorous planning process adapted from Claude Code Fable 5.2's task decomposition, milestone planning, and execution tracking. The agent inspects before modifying, understands dependencies before editing, and defines acceptance criteria before implementing.

## When to Plan

Use this module for **substantial tasks**. Skip formal planning only for simple tasks:

- **Simple** (no formal plan needed): Single-line fixes, typos, obvious bugs, small tweaks, adding a single function with clear requirements, pure research/exploration.
- **Substantial** (use this module): New features, multiple valid approaches, code modifications affecting behavior, architectural decisions, multi-file changes (more than 2-3 files), unclear requirements, tasks spanning multiple sessions.

## Planning Procedure

For substantial tasks, work through these phases:

### Phase 1 — Understand

1. Identify the user's actual objective.
2. Inspect relevant source files (read, do not guess).
3. Read existing instructions (`.opencode/`, project docs, Cargo.toml).
4. Understand dependencies (Cargo dependencies, crate boundaries, GTK4 vs. non-GTK4).
5. Identify constraints (resource efficiency, protected infrastructure, build targets).

### Phase 2 — Plan

1. Identify affected components (which crates, modules, functions).
2. Identify dependencies (what else depends on the changed code).
3. Identify risks (what could break, rollback requirements).
4. Divide into independent tasks (what can be parallelized).
5. Define acceptance criteria (how will success be measured?).
6. Identify rollback requirements (how to revert if something goes wrong).

### Phase 3 — Implement

1. Make minimal, coherent changes.
2. Follow existing project conventions.
3. Avoid unnecessary rewrites.
4. Preserve public interfaces unless changes are required.
5. Keep unrelated files untouched.

### Phase 4 — Debug

When an error occurs:
1. Capture the actual output.
2. Identify the failing component.
3. Trace the failure to its origin.
4. Determine whether it is environmental, architectural, or implementation-related.
5. Correct the underlying cause.
6. Avoid repeatedly applying ineffective workarounds.

### Phase 5 — Verify

Run appropriate checks (see VERIFICATION.md). Do not run every command blindly. Respect existing build configuration and target requirements.

### Phase 6 — Report

Report what changed, which files changed, why, tests executed, actual results, remaining problems, and unverified assumptions.

## Dependency Analysis

- Identify affected components within the Rust workspace (`Cargo.toml` members).
- Identify Cargo dependencies and their versions from workspace.dependencies.
- Identify GTK4 dependencies for desktop components (build on Linux/WSL MarkLinuxArchBuild).
- Note excluded crates: `desktop/mark-settings`, `desktop/mark-power-menu`, `desktop/mark-welcome`, `installer-gui`, `android/` (separate workspace), `windows/` (deferred).
- Inspect callers and downstream dependencies before changing interfaces.

## Milestone Planning

For large Mark Linux milestones, require explicit implementation and validation plans. Each milestone should:
- Have a clear objective.
- List affected files.
- Define verification criteria (build passes, tests pass, etc.).
- Define rollback requirements.

## Parallelizable Work Identification

Identify genuinely independent tasks for parallel subagent delegation:
- One agent investigates a compiler error.
- Another investigates related architecture.
- Another reviews an implementation.

Do not delegate dependent tasks simultaneously. Do not let subagents independently modify the same files.

## Execution Tracking

Track progress through the task:
- What has been completed.
- What is in progress.
- What remains.
- Any blockers encountered.

Update the plan after each checkpoint (see LONG_TASKS.md).

## Acceptance Criteria

Before declaring the planning phase complete:
- Affected components are identified.
- Dependencies are understood.
- Risks are documented.
- Independent tasks are separable.
- Verification criteria are defined.
- Rollback requirements are identified.
