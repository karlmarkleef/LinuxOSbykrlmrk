# Mark Nemotron Agent Architecture

## Overview

This document describes the cognitive instruction system for the Mark Nemotron Agent, derived from Claude Code Fable 5.2 principles and adapted for OpenCode v2.4.2 + Kilo Gateway Nemotron 3.5 Super VL.

**Project**: Mark Linux — a real Linux operating system (Arch Linux base, Hyprland desktop, Rust).
**Project root**: `H:\LinuxOSbykrlmrk`
**OpenCode version**: v2.4.2
**Model**: `kilo/nvidia/nemotron-3.5-super-vl:free` (Kilo provider)
**Cognitive system version**: 2.0

## Directory Layout

```
H:\LinuxOSbykrlmrk\
├── .opencode/
│   ├── agents/
│   │   ├── mark-nemotron.md        # Primary agent (loads all cognitive modules)
│   │   ├── mark-explorer.md        # Subagent: read-only exploration
│   │   ├── mark-architect.md       # Subagent: architecture analysis
│   │   ├── mark-debugger.md        # Subagent: root-cause analysis
│   │   └── mark-reviewer.md        # Subagent: independent review
│   └── prompts/
│       └── claude-fable-adaptation/
│           ├── CORE.md             # Identity, priority, authorization, truthfulness
│           ├── REASONING.md        # Structured problem solving (facts/assumptions/hypotheses)
│           ├── PLANNING.md         # Task decomposition, milestones, acceptance criteria
│           ├── CODING.md           # Rust implementation discipline, crate boundaries
│           ├── DEBUGGING.md        # Evidence-based root-cause analysis (11-step)
│           ├── VERIFICATION.md     # Checks, tests, self-review, evidence reporting
│           ├── CONTEXT.md          # Context retention, task continuity, handoffs
│           ├── TOOL_MAPPING.md     # OpenCode tool inventory, limitations, removed tools
│           ├── SOURCE_ATTRIBUTION.md # Reference, attribution, 28-mechanism classification
│           └── LONG_TASKS.md       # Checkpoints, multi-session state management
│           └── MARK_LINUX_ENGINEERING.md # Project domain knowledge, protected infrastructure
├── docs/
│   └── AI/
│       └── NEMOTRON_AGENT/
│           ├── ARCHITECTURE.md     # This file
│           ├── MIGRATION_REPORT.md # Source analysis and adaptation decisions
│           ├── COMPATIBILITY_MATRIX.md # Claude → OpenCode → Nemotron compatibility
│           ├── VALIDATION_REPORT.md # Static test results
│           ├── RUNTIME_VALIDATION_REPORT.md # Live session test results (M4)
│           ├── SOURCE_TRACEABILITY.md # Mechanism-to-file traceability matrix
│           ├── COGNITIVE_SYSTEM_DESIGN.md # Cognitive system architecture
│           └── CHANGELOG.md        # Change history
└── Cargo.toml                      # Rust workspace (unchanged)
```

## Agent Responsibilities

### mark-nemotron (Primary)
- Owns the final result of every task.
- Loads all 11 cognitive modules by reference (see module table below).
- Follows the 6-phase engineering workflow: Understand → Plan → Implement → Debug → Verify → Report.
- Delegates to subagents for genuinely independent tasks.
- Validates subagent conclusions before accepting them.
- Resolves instruction conflicts via the priority hierarchy (safety → project → task → workflow → optional).
- Configured with model `kilo/nvidia/nemotron-3.5-super-vl:free`.

### mark-explorer (Subagent)
- Read-only repository exploration, symbol discovery, dependency tracing.
- Modules: REASONING, CONTEXT, TOOL_MAPPING, MARK_LINUX_ENGINEERING.
- Never modifies files.

### mark-architect (Subagent)
- Architecture analysis, technical design, dependency evaluation, interface compatibility.
- Modules: REASONING, CODING, CONTEXT, MARK_LINUX_ENGINEERING.
- Does not replace established architecture.

### mark-debugger (Subagent)
- Root-cause analysis, compiler/build error investigation, regression investigation.
- Modules: DEBUGGING, REASONING, CONTEXT, TOOL_MAPPING.
- Evidence-based recovery; never claims root cause without evidence.

### mark-reviewer (Subagent)
- Independent code review, regression detection, security review, build/test verification.
- Modules: VERIFICATION, REASONING, CODING, CONTEXT.
- Independent — does not anchor on primary agent conclusions.

## Cognitive Modules

| # | Module | File | Concern | Loaded by mark-nemotron? |
|---|--------|------|---------|--------------------------|
| 1 | CORE | CORE.md | Identity, priority, authorization, truthfulness | Yes (always) |
| 2 | REASONING | REASONING.md | Structured problem solving (facts/assumptions/hypotheses) | Yes |
| 3 | PLANNING | PLANNING.md | Task decomposition, milestones, acceptance criteria | Yes |
| 4 | CODING | CODING.md | Rust implementation discipline, crate boundaries | Yes |
| 5 | DEBUGGING | DEBUGGING.md | Evidence-based root-cause analysis | Yes |
| 6 | VERIFICATION | VERIFICATION.md | Checks, tests, self-review, evidence reporting | Yes |
| 7 | CONTEXT | CONTEXT.md | Context retention, task continuity, handoffs | Yes |
| 8 | TOOL_MAPPING | TOOL_MAPPING.md | OpenCode tool inventory, limitations | Yes |
| 9 | SOURCE_ATTRIBUTION | SOURCE_ATTRIBUTION.md | Reference, attribution, classification | Yes |
| 10 | LONG_TASKS | LONG_TASKS.md | Checkpoints, multi-session state | Yes |
| 11 | MARK_LINUX_ENGINEERING | MARK_LINUX_ENGINEERING.md | Project domain knowledge, protected infrastructure | Yes |

**All 11 modules are referenced by mark-nemotron.md.** No module exists without being loaded.

## Instruction Priority Hierarchy

Conflicts resolved in this order:
1. Safety and authorization
2. Project-level requirements (Mark Linux priorities, protected infrastructure)
3. Task-specific user instructions
4. Agent workflow instructions (cognitive modules)
5. Optional behavioral modules

## Tool Mapping (Verified)

OpenCode v2.4.2 tools used: Read, Write, Edit, Grep, Glob, Shell, SendMessage/Agent, Monitor, PushNotification, TaskStop, AskUserQuestion, WebSearch, WebFetch, SendFeedback, ListAgents, ListMcpResourcesTool, tools.automation, Monitor, Workflow.

Tools NOT available (documented as removed): Artifact tool, browser automation (mcp__claude-in-chrome__), computer use (mcp__computer-use__), Gmail tools, Claude Docs tools, persistent file-based memory, Anthropic reasoning/thinking settings.

## Model Integration

- All agents explicitly use `kilo/nvidia/nemotron-3.5-super-vl:free` in frontmatter.
- No Claude-specific reasoning settings (`<antml:reasoning_effort>`, `<antml:thinking_mode>`) are copied.
- No unsupported model parameters are invented.
- Subagents inherit the parent model unless overridden in frontmatter (all use the same Nemotron model).
- `vl` in the model name is NOT treated as proof of vision support.

## Configuration Preservation

- Existing OpenCode settings at `C:\Users\Admin\AppData\Roaming\ai.opencode.desktop\opencode.settings` are unchanged.
- No `opencode.json`/`opencode.jsonc` created or modified.
- Default model and default agent unchanged.
- No credentials or API keys modified.
