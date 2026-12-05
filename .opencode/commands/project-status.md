---
name: project-status
description: Show the current status of the Mark Linux project: workspace crates, git state, and key files.
---

# /project-status

Show the current status of the Mark Linux project.

## What it does

- Reports the Rust workspace crates from `Cargo.toml`.
- Shows git status (without modifying anything).
- Lists key project files (build scripts, CI workflows, VM storage).
- Confirms the OpenCode configuration files present.

## Usage

```
/project-status
```

## Output

Structured summary:
- Workspace members (core services, storage, shared libraries, desktop components).
- Excluded crates and reasons.
- Git branch and clean/dirty status.
- Key files: `Cargo.toml`, `.github/workflows/rust.yml`, `build_iso.sh`, `manual-build.sh`.
- OpenCode config: `opencode.jsonc`, `AGENTS.md`, `.opencode/agents/`, `.opencode/instructions/`, `.opencode/skills/`, `.opencode/commands/`.
