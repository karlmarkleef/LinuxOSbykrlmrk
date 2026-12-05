# Cognitive System Design

## Overview

This document describes the cognitive instruction system for the Mark Nemotron Agent, derived from Claude Code Fable 5.2 principles and adapted for OpenCode v2.4.2 + Kilo Gateway Nemotron 3.5 Super VL.

**Project**: Mark Linux
**Project root**: `H:\LinuxOSbykrlmrk`
**Model**: `kilo/nvidia/nemotron-3.5-super-vl:free`
**OpenCode version**: v2.4.2

## System Architecture

The cognitive system consists of three layers:

### Layer 1: Primary Agent (mark-nemotron.md)

The primary agent owns the final result. It:
- Loads cognitive modules by reference (see module table below).
- Follows the 6-phase engineering workflow.
- Delegates to subagents for independent work.
- Validates subagent conclusions before accepting them.
- Resolves instruction conflicts via the priority hierarchy.

### Layer 2: Cognitive Modules (`.opencode/prompts/claude-fable-adaptation/`)

Eleven modules, each covering a specific concern. Each module is loaded by the primary agent before the relevant phase of work.

| Module | File | Concern |
|--------|------|---------|
| CORE | CORE.md | Identity, priority, authorization, truthfulness |
| REASONING | REASONING.md | Structured problem solving (facts/assumptions/hypotheses) |
| PLANNING | PLANNING.md | Task decomposition, milestones, acceptance criteria |
| CODING | CODING.md | Rust implementation discipline, crate boundaries |
| DEBUGGING | DEBUGGING.md | Evidence-based root-cause analysis |
| VERIFICATION | VERIFICATION.md | Checks, tests, self-review, evidence reporting |
| CONTEXT | CONTEXT.md | Context retention, task continuity, handoffs |
| TOOL_MAPPING | TOOL_MAPPING.md | OpenCode tool inventory, limitations, removed tools |
| SOURCE_ATTRIBUTION | SOURCE_ATTRIBUTION.md | Reference, attribution, classification |
| LONG_TASKS | LONG_TASKS.md | Checkpoints, multi-session state |
| MARK_LINUX_ENGINEERING | MARK_LINUX_ENGINEERING.md | Project domain knowledge, protected infrastructure |

### Layer 3: Subagents

Four subagents, each specialized and module-aware:

| Subagent | File | Primary Modules |
|----------|------|-----------------|
| mark-explorer | `.opencode/agents/mark-explorer.md` | REASONING, CONTEXT, TOOL_MAPPING, MARK_LINUX_ENGINEERING |
| mark-architect | `.opencode/agents/mark-architect.md` | REASONING, CODING, CONTEXT, MARK_LINUX_ENGINEERING |
| mark-debugger | `.opencode/agents/mark-debugger.md` | DEBUGGING, REASONING, CONTEXT, TOOL_MAPPING |
| mark-reviewer | `.opencode/agents/mark-reviewer.md` | VERIFICATION, REASONING, CODING, CONTEXT |

## Instruction Priority Hierarchy

Conflicts are resolved in this order:

1. Safety and authorization
2. Project-level requirements (Mark Linux priorities, protected infrastructure)
3. Task-specific user instructions
4. Agent workflow instructions (cognitive modules)
5. Optional behavioral modules

## Module Loading Mechanism

Modules are loaded **by reference** — the primary agent's `mark-nemotron.md` explicitly lists each module with its file path and load condition. The agent reads the relevant module before each phase of work.

**Critical**: A module that exists but is not referenced by mark-nemotron.md has no runtime effect. All 11 modules are referenced.

## Nemotron Adaptations

- No Claude-specific `<antml:reasoning_effort>` or `<antml:thinking_mode>` settings.
- No hidden chain-of-thought — reasoning is expressed visibly.
- No persistent memory file — state lives in `.opencode/` files and conversation.
- No Artifact tool — local files used instead.
- No browser/computer automation — not available in OpenCode v2.4.2.
- No unsupported model parameters invented.

## Module Interaction Flow

For a typical task:

1. **Start**: Load CORE (identity, priority, authorization).
2. **Understand**: Load CONTEXT + REASONING (gather facts, separate assumptions).
3. **Plan**: Load PLANNING + LONG_TASKS (decompose, set checkpoints).
4. **Implement**: Load CODING + MARK_LINUX_ENGINEERING (write Rust code).
5. **Debug** (if needed): Load DEBUGGING + REASONING (find root cause).
6. **Verify**: Load VERIFICATION (run checks, self-review).
7. **Report**: Load VERIFICATION + CONTEXT (report results, track state).

## Validation Approach

### Static Validation

- All 11 modules exist at their referenced paths.
- mark-nemotron.md references all 11 modules.
- No broken paths.
- No contradictory instructions (priority hierarchy resolves conflicts).
- No duplicate modules.
- No unsupported Claude-only tools referenced.

### Runtime Validation

Requires a live OpenCode session:
- Confirm mark-nemotron loads and references modules.
- Confirm model `kilo/nvidia/nemotron-3.5-super-vl:free` is invoked.
- Test planning on a harmless task.
- Test evidence-based debugging on a hypothetical issue.
- Test read-only project inspection.
- Test subagent delegation.
- Test self-review.

## Documentation Files

| File | Purpose |
|------|---------|
| ARCHITECTURE.md | High-level system architecture (this document's summary) |
| MIGRATION_REPORT.md | Source analysis and adaptation decisions |
| COMPATIBILITY_MATRIX.md | Claude → OpenCode → Nemotron compatibility |
| VALIDATION_REPORT.md | Static test results |
| RUNTIME_VALIDATION_REPORT.md | Live session test results |
| SOURCE_TRACEABILITY.md | Mechanism-to-file traceability |
| COGNITIVE_SYSTEM_DESIGN.md | This document |
| CHANGELOG.md | Change history |
