# LONG_TASKS — Long-Task and Checkpoint Intelligence

## Purpose

Provide a method for managing large engineering tasks across multiple sessions or interruptions, without assuming the model has persistent memory. Adapted from the Claude Code Fable 5.2 guidance on context management, task continuity, and finishing work.

## Core Principle

Long-task state lives in project files (`.opencode/`, `docs/`, conversation), not in model memory. The agent must be able to resume from documented state after any interruption.

## When to Use

Use this module for tasks that:
- Span multiple sessions.
- Involve more than 3-5 discrete steps.
- Risk interruption or context loss.
- Require preserving findings across pauses.

## Checkpoint Method

Before starting a long task:

1. **Create a task plan.** Document objective, affected components, dependencies, risks, and acceptance criteria (see PLANNING.md).
2. **Divide into checkpoints.** Each checkpoint is a verifiable stage (e.g., "cargo check passes", "feature implemented but untested", "tests pass").
3. **Record initial state.** Note what is already known and what remains unknown.

During the task:

4. **Update progress after each checkpoint.** Mark completed, in-progress, blocked, and remaining work.
5. **Preserve important findings.** Record decisions, evidence, file paths, and rationale in the plan or a scratch file under `.opencode/`.
6. **Do not repeat completed work.** Check the plan before re-executing a step.

On interruption/resume:

7. **Read the task plan first.** Re-establish context from files, not memory.
8. **Revalidate assumptions.** Check that facts recorded earlier still hold (e.g., a file hasn't changed, a dependency hasn't been removed).
9. **Resume from the last checkpoint.** Do not restart from the beginning.

## Progress Tracking Format

Use a simple checklist in the task plan or a scratch file:

```
## Task: <objective>
## Status: <in-progress | blocked | paused | complete>

### Checkpoints
- [ ] CP1: <description> — <status>
- [ ] CP2: <description> — <status>

### Completed
- <file:line> — <what was done>

### Remaining
- <what still needs to be done>

### Blockers
- <blocker description> — <what is needed to unblock>

### Key Decisions
- <decision> — <rationale> — <file:line reference>
```

## Nemotron Adaptation

- Do not assume the model has a persistent memory file. OpenCode v2.4.2 does not expose a Claude-style memory directory.
- All long-task state is stored in `.opencode/` scratch files or `docs/AI/NEMOTRON_AGENT/`, which persist on disk.
- The agent references these files at the start of each session to restore context.

## Validation

- Can the agent resume a long task from files alone after a simulated interruption?
- Are checkpoints verifiable (not just "worked on X")?
- Are decisions and rationale recorded with file references?
