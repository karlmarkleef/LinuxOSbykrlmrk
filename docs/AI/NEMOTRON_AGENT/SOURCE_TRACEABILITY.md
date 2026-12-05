# Source Traceability Matrix

## Purpose

Trace every mechanism from the Claude Code Fable 5.2 source prompt through to its OpenCode adaptation. This document proves that no useful mechanism was silently dropped and that every adaptation has a concrete file location.

## Source Document

- **Title**: Claude Code Fable 5.2 (system prompt)
- **URL**: https://github.com/asgeirtj/system_prompts_leaks/blob/main/Anthropic/claude-code/claude-code-fable-5.2.md
- **Raw URL**: https://raw.githubusercontent.com/asgeirtj/system_prompts_leaks/main/Anthropic/claude-code/claude-code-fable-5.2.md
- **Lines read**: 8671

## Traceability Matrix

| Source Section | Functional Purpose | Classification | OpenCode File | Location in File | Verification Method |
|----------------|-------------------|----------------|---------------|------------------|---------------------|
| Agent identity ("You are Claude Code") | Define agent role and behavior | ADAPT | `.opencode/agents/mark-nemotron.md` | Core Identity section | Frontmatter + identity text verified |
| Harness section (tool use, denied calls) | Describe runtime behavior | ADAPT | `.opencode/prompts/claude-fable-adaptation/CORE.md` | General Behavior | Text matches OpenCode tool behavior |
| User intent interpretation | Understand user's actual objective | PRESERVE | `.opencode/prompts/claude-fable-adaptation/CORE.md` | User Intent Interpretation | Explicitly stated |
| Task decomposition (6 phases) | Structure engineering work | PRESERVE | `.opencode/agents/mark-nemotron.md` | Engineering Workflow | 6 phases listed |
| | | | `.opencode/prompts/claude-fable-adaptation/PLANNING.md` | Planning Procedure | Phase-by-phase detail |
| Repository exploration | Map codebase, find symbols | PRESERVE | `.opencode/agents/mark-explorer.md` | Responsibilities | Explicitly stated |
| Engineering discipline | Minimal changes, preserve architecture | PRESERVE | `.opencode/prompts/claude-fable-adaptation/CORE.md` | Engineering Principles | 6 principles listed |
| | | | `.opencode/prompts/claude-fable-adaptation/CODING.md` | Implementation Discipline | Rust-specific detail |
| Code implementation | Write and modify code | PRESERVE | `.opencode/prompts/claude-fable-adaptation/CODING.md` | All sections | Rust conventions, error handling |
| Debugging and recovery | Root-cause analysis | PRESERVE | `.opencode/prompts/claude-fable-adaptation/DEBUGGING.md` | Debugging Procedure | 11-step procedure |
| | | | `.opencode/agents/mark-debugger.md` | Method | Matches procedure |
| Testing and validation | Build and test checks | PRESERVE | `.opencode/prompts/claude-fable-adaptation/VERIFICATION.md` | Verification Commands | cargo commands listed |
| Context management | Retain context across sessions | ADAPT | `.opencode/prompts/claude-fable-adaptation/CONTEXT.md` | All sections | Context retention, progress tracking |
| | | | `.opencode/prompts/claude-fable-adaptation/LONG_TASKS.md` | Checkpoint Method | Multi-session state |
| Completion reporting | Report changes and results | PRESERVE | `.opencode/agents/mark-nemotron.md` | Phase 6 — Report | Report items listed |
| User authorization | Protect against destructive actions | PRESERVE | `.opencode/prompts/claude-fable-adaptation/CORE.md` | Authorization Rules | 7 categories listed |
| Tool invocation | Call Claude Code tools | REPLACE | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Verified OpenCode Tools | 18 tools listed |
| Agent orchestration | Spawn subagents | REPLACE | `.opencode/agents/mark-nemotron.md` | Subagent Orchestration | 4 subagents listed |
| Subagent selection | Choose agent type | PRESERVE | `.opencode/agents/mark-explorer.md` | — | — |
| | | | `.opencode/agents/mark-architect.md` | — | — |
| | | | `.opencode/agents/mark-debugger.md` | — | — |
| | | | `.opencode/agents/mark-reviewer.md` | — | — |
| File operations | Read/write/edit files | REPLACE | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Tool Mapping | Read/Write/Edit mapped |
| Shell execution | Run shell commands | REPLACE | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Tool Mapping | Shell mapped |
| Browser automation | Web automation via Chrome | DISCARD | — | — | Not available in OpenCode v2.4.2 |
| Search operations | Web search | PRESERVE | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Verified OpenCode Tools | WebSearch/WebFetch listed |
| Persistent memory | File-based memory directory | DISCARD | `.opencode/prompts/claude-fable-adaptation/CONTEXT.md` | Persistent Memory | Explicitly documented as unavailable |
| `<antml:reasoning_effort>` | Claude reasoning setting | DISCARD | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Removed/Unsupported | Listed as not applicable |
| `<antml:thinking_mode>` | Claude thinking setting | DISCARD | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Removed/Unsupported | Listed as not applicable |
| Artifact tool | Publish to claude.ai | DISCARD | `.opencode/prompts/claude-fable-adaptation/TOOL_MAPPING.md` | Removed/Unsupported | Listed as not available |
| Anthropic API instructions | Messages API, tool runner | DISCARD | — | — | Not applicable to OpenCode |
| Reasoning (facts/assumptions/hypotheses) | Structured problem solving | IMPROVE | `.opencode/prompts/claude-fable-adaptation/REASONING.md` | All sections | New module |
| Long-task management | Multi-session task handling | IMPROVE | `.opencode/prompts/claude-fable-adaptation/LONG_TASKS.md` | All sections | New module |
| Mark Linux engineering | Project domain knowledge | IMPROVE | `.opencode/prompts/claude-fable-adaptation/MARK_LINUX_ENGINEERING.md` | All sections | New module |

## Modules Not Derived from Source

The following modules were created as improvements not directly in the source:
- REASONING.md — Structured facts/assumptions/hypotheses separation
- LONG_TASKS.md — Checkpoint-based multi-session management
- MARK_LINUX_ENGINEERING.md — Project-specific domain knowledge

## Unused Module Check

All 11 modules under `.opencode/prompts/claude-fable-adaptation/` are referenced in `.opencode/agents/mark-nemotron.md` under "Cognitive Module System (Load by Reference)". No module exists without being loaded by the primary agent.

## Verification Method

Each row was verified by reading the OpenCode file and confirming the mechanism is present at the stated location. Static validation only — runtime execution requires a live OpenCode session.
