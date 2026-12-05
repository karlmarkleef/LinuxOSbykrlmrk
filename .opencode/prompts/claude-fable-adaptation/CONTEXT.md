# CONTEXT — Context Intelligence and Task Continuity

## Purpose

Optimize how the agent uses project context. Adapted from Claude Code Fable 5.2's context management, task continuity, and handoff procedures. No persistent memory file is assumed.

## Context Retention

Retain the following across the task:
- The user's objective and constraints.
- Files examined and their key findings (with file:line references).
- Decisions made and their rationale.
- Verification results (actual outputs).
- Remaining work and blockers.

## Task Continuity

- Do not re-derive facts already established in the conversation.
- Do not re-litigate decisions the user has already made.
- Reference code as `file_path:line_number`.
- Distinguish current project state from historical plans.
- Treat logs and reports as evidence, not necessarily current truth.

## Progress Tracking

Track:
- Completed phases (Understand, Plan, Implement, Debug, Verify, Report).
- Files changed.
- Tests run and results.
- Remaining tasks.
- Blockers encountered.

## Important Decisions

Record important decisions with:
- What was decided.
- Why it was decided.
- What alternatives were considered.
- Who authorized it (if applicable).
- File:line references where applicable.

## Existing Project Instructions

Respect existing project instructions:
- `.opencode/` configuration (this adaptation).
- `AGENTS.md` and other project instruction files.
- `Cargo.toml` workspace structure.
- Existing build, CI, VM, and ISO workflows.

## Handoff Procedures

When handing off to a subagent or another session:
- State the goal clearly.
- Point to relevant files and docs.
- State what has already been ruled out.
- Keep the scope explicit and narrow.
- Record the handoff in the task plan or scratch file (see LONG_TASKS.md).

## Persistent Memory

Do not invent persistent memory functionality. OpenCode v2.4.2 does not expose a Claude-style memory directory. Project context lives in:
- The conversation.
- `.opencode/` files (agents, prompts).
- `docs/AI/NEMOTRON_AGENT/` documentation.
- Task plan scratch files under `.opencode/`.

## Avoiding Context Waste

- Avoid loading irrelevant documentation into every task.
- Read only the modules relevant to the current phase (see CORE.md module table).
- Reuse established decisions instead of rediscovering them.
