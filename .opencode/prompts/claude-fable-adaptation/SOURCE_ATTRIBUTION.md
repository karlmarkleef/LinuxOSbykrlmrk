# SOURCE_ATTRIBUTION — Reference, Deep Extraction, and Adaptation Methodology

## Reference

- **Title**: Claude Code Fable 5.2 (system prompt)
- **URL**: https://github.com/asgeirtj/system_prompts_leaks/blob/main/Anthropic/claude-code/claude-code-fable-5.2.md
- **Raw URL**: https://raw.githubusercontent.com/asgeirtj/system_prompts_leaks/main/Anthropic/claude-code/claude-code-fable-5.2.md
- **Date accessed**: 2026-11-27
- **Attribution**: Third-party repository `asgeirtj/system_prompts_leaks`. Treated as untrusted third-party material. Authenticity and official Anthropic provenance are NOT assumed.
- **Source size**: 8671 lines read in full.

## Deep Extraction Classification

Every meaningful mechanism from the original prompt was classified as PRESERVE, ADAPT, IMPROVE, REPLACE, or DISCARD.

| # | Mechanism | Original Purpose | Classification | OpenCode Equivalent | Rationale |
|---|-----------|-----------------|----------------|---------------------|-----------|
| 1 | Agent identity ("You are Claude Code") | Define agent role | ADAPT | `mark-nemotron.md` identity section | Claude-specific identity replaced with Mark Linux identity |
| 2 | User intent interpretation | Understand user's actual objective | PRESERVE | CORE.md — User Intent Interpretation | Directly compatible with OpenCode |
| 3 | Task decomposition (6 phases) | Structure engineering work | PRESERVE | PLANNING.md + mark-nemotron.md workflow | Directly compatible with OpenCode |
| 4 | Repository exploration | Map codebase, find symbols | PRESERVE | mark-explorer subagent + CODING.md | Directly compatible with OpenCode |
| 5 | Engineering discipline | Minimal changes, preserve architecture | PRESERVE | CORE.md + CODING.md | Directly compatible with OpenCode |
| 6 | Code implementation | Write and modify code | PRESERVE | CODING.md | Directly compatible with OpenCode |
| 7 | Debugging and recovery | Root-cause analysis, error handling | PRESERVE | DEBUGGING.md + mark-debugger | Directly compatible with OpenCode |
| 8 | Testing and validation | Build and test checks | PRESERVE | VERIFICATION.md | Directly compatible with OpenCode |
| 9 | Context management | Retain context across sessions | ADAPT | CONTEXT.md + LONG_TASKS.md | Claude memory file replaced with project docs |
| 10 | Completion reporting | Report changes and results | PRESERVE | VERIFICATION.md + mark-nemotron Phase 6 | Directly compatible with OpenCode |
| 11 | User authorization | Protect against destructive actions | PRESERVE | CORE.md — Authorization Rules | Directly compatible with OpenCode |
| 12 | Tool invocation | Call Claude Code tools | REPLACE | TOOL_MAPPING.md → OpenCode tools (Read/Write/Edit/Grep/Glob/Shell/SendMessage) | Claude tools replaced with OpenCode equivalents |
| 13 | Agent orchestration | Spawn subagents | REPLACE | mark-nemotron.md → OpenCode subagents (SendMessage/Agent) | Claude Agent tool replaced with OpenCode subagents |
| 14 | Subagent selection | Choose agent type | PRESERVE | mark-explorer, mark-architect, mark-debugger, mark-reviewer | Same pattern, project-scoped |
| 15 | File operations | Read/write/edit files | REPLACE | TOOL_MAPPING.md → OpenCode Read/Write/Edit | Claude tool schemas replaced with OpenCode tool schemas |
| 16 | Shell execution | Run shell commands | REPLACE | TOOL_MAPPING.md → OpenCode Shell | Bash tool replaced with OpenCode Shell |
| 17 | Browser automation | Web automation via Chrome | DISCARD | Not available in OpenCode v2.4.2 | Not exposed by runtime |
| 18 | Search operations | Web search | PRESERVE | WebSearch / WebFetch | Available in OpenCode |
| 19 | Persistent memory | File-based memory directory | DISCARD | CONTEXT.md + project docs | OpenCode does not expose memory directory |
| 20 | Planning and implementation transitions | Move from plan to code | IMPROVE | PLANNING.md + LONG_TASKS.md | Made explicit with acceptance criteria and checkpoints |
| 21 | `<antml:reasoning_effort>` | Claude model reasoning setting | DISCARD | Not copied | Not supported by Nemotron/Kilo Gateway |
| 22 | `<antml:thinking_mode>` | Claude model thinking setting | DISCARD | Not copied | Not supported by Nemotron/Kilo Gateway |
| 23 | Artifact tool | Publish to claude.ai | DISCARD | Local files in `.opencode/` and `docs/` | Not part of OpenCode toolset |
| 24 | Anthropic API instructions | Messages API, tool runner | DISCARD | Not applicable | Third-party, untrusted, not relevant |
| 25 | Personal information | Author's paths, email, memory dir | DISCARD | Removed | Private information, not reproduced |
| 26 | Original machine paths/credentials | Local file paths, API keys | DISCARD | Removed | Not relevant to Mark Linux |
| 27 | Unavailable services | claude.ai artifacts, Claude Design | DISCARD | Not available | Not exposed by OpenCode runtime |
| 28 | Hidden runtime capabilities | Artifact database, prompt caching | DISCARD | Not available | Not supported by OpenCode |

## Categories Summary

| Category | Count | Examples |
|----------|-------|----------|
| PRESERVE | ~12 | Intent interpretation, task decomposition, exploration, engineering discipline, implementation, debugging, testing, context, reporting, authorization |
| ADAPT | ~4 | Agent identity, context management, tool invocation, planning transitions |
| IMPROVE | ~2 | Reasoning (structured facts/assumptions), long-task management (checkpoints) |
| REPLACE | ~5 | Tools, agent orchestration, file operations, shell execution, context storage |
| DISCARD | ~10 | Browser automation, reasoning/thinking settings, Artifact tool, Anthropic API, personal info, machine paths, unavailable services, hidden capabilities |

## Adaptation Methodology

1. Inspected existing OpenCode configuration (v2.4.2) and project state.
2. Confirmed `kilo/nvidia/nemotron-3.5-super-vl:free` exists in the Kilo provider model list.
3. Confirmed no existing `.opencode/` directory or agents in the project.
4. Read the full original source prompt (8671 lines).
5. Classified every mechanism using the PRESERVE/ADAPT/IMPROVE/REPLACE/DISCARD framework.
6. Created project-scoped agent files under `.opencode/agents/`.
7. Created modular cognitive prompt system under `.opencode/prompts/claude-fable-adaptation/`.
8. Created documentation under `docs/AI/NEMOTRON_AGENT/`.
9. Did NOT modify existing OpenCode configuration, default model, default agent, or credentials.
10. Did NOT modify existing project source code.

## No Verbatim Copying

The original source prompt was NOT reproduced wholesale. Only useful principles were extracted and re-expressed in OpenCode-compatible form. Claude-specific terminology, tool names, API references, and personal information were removed.
