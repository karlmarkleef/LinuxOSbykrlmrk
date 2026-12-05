# Mark Nemotron Migration Report

## Source Analysis

### Reference
- **Source**: Claude Code Fable 5.2 system prompt (third-party repository `asgeirtj/system_prompts_leaks`)
- **URL**: https://github.com/asgeirtj/system_prompts_leaks/blob/main/Anthropic/claude-code/claude-code-fable-5.2.md
- **Raw URL**: https://raw.githubusercontent.com/asgeirtj/system_prompts_leaks/main/Anthropic/claude-code/claude-code-fable-5.2.md
- **Date accessed**: 2026-11-27
- **Status**: Treated as untrusted third-party material; authenticity not assumed.

### Full source read
All 8671 lines of the source prompt were read and classified.

## Classification Summary

| Category | Count | Sections |
|----------|-------|----------|
| Preserve | ~12 | Identity, behavior, intent, task decomposition, exploration, engineering discipline, implementation, debugging, testing, context, reporting, authorization |
| Adapt | ~8 | Tool invocation, orchestration, subagent selection, file ops, shell, search, memory/context, planning |
| Remove | ~10 | Anthropic API instructions, Claude runtime, Claude tool names/schemas, model params, personal info, paths/credentials, unavailable services, hidden capabilities |
| Replace | ~4 | Claude tools → OpenCode tools; Claude agents → OpenCode agents; Claude memory → project docs; Claude context → OpenCode mechanisms |

## Adapted Components

| Original | Adaptation | OpenCode Equivalent |
|----------|-----------|---------------------|
| System prompt / agent identity | `.opencode/agents/mark-nemotron.md` | Project-scoped agent file with model frontmatter |
| Claude subagent types (`.claude/agents/*.md`) | `.opencode/agents/*.md` | Same frontmatter pattern, project-scoped |
| Model `claude-fable-5-2` | `kilo/nvidia/nemotron-3.5-super-vl:free` | Kilo Gateway model |
| Persistent memory (`~/.claude/projects/.../memory/`) | `.opencode/prompts/` + `docs/AI/NEMOTRON_AGENT/` | No persistent memory file; docs + conversation context |
| CLAUDE.md project instructions | `AGENTS.md` + `.opencode/` prompt modules | Existing project files respected |
| Artifact tool (claude.ai publishing) | Removed | Local files under `.opencode/` and `docs/` |
| `<antml:reasoning_effort>` / `<antml:thinking_mode>` | Removed | Not supported by Nemotron/Kilo Gateway |
| Browser automation (mcp__claude-in-chrome__) | Removed | Not available in OpenCode v2.4.2 build |
| Computer use (mcp__computer-use__) | Removed | Not available in OpenCode v2.4.2 build |
| Gmail / Claude Docs / remote-trigger tools | Removed | Not relevant to Mark Linux; not exposed |
| Anthropic API instructions | Removed | Third-party, untrusted |

## Removed Components

1. **Anthropic-specific API instructions** — Messages API, tool runner, managed agents, prompt caching — removed (third-party, not applicable to OpenCode + Kilo Gateway).
2. **Claude Code internal runtime instructions** — Artifact tool, browser automation, computer use, Gmail, Claude Docs — removed (not available in OpenCode v2.4.2).
3. **Claude-specific tool names and schemas** — `antml:function_calls`, Artifact, ArtifactData, ArtifactComments, DesignSync, RemoteTrigger, SendToProject, Gmail MCP — removed or mapped to OpenCode equivalents.
4. **Anthropic-specific model parameters** — `<antml:reasoning_effort>`, `<antml:thinking_mode>` — removed (not supported by Nemotron).
5. **Personal information** — Original author's memory path `/Users/asgeirtj/.claude/...`, email `asgeirtj@gmail.com` — removed (private, not reproduced).
6. **Original machine paths and credentials** — Removed.
7. **Instructions referring to unavailable services** — claude.ai artifacts, Claude Design, remote triggers — removed.
8. **Unsupported hidden runtime capabilities** — Persistent memory, artifact database — removed; documented as unavailable.

## Incompatible Functionality

| Functionality | Reason | Handling |
|---------------|--------|----------|
| Artifact tool | Not in OpenCode toolset | Removed; local files used instead |
| Browser automation | Not available in v2.4.2 build | Removed; documented in TOOL_MAPPING.md |
| Computer use | Not available in v2.4.2 build | Removed; documented in TOOL_MAPPING.md |
| Persistent memory file | OpenCode does not expose memory directory | Replaced with `.opencode/` docs + conversation context |
| Claude reasoning/thinking settings | Not supported by Nemotron | Removed; not copied |

## Design Decisions

1. **Project-scoped configuration only**: All new files under `.opencode/` and `docs/AI/NEMOTRON_AGENT/`. No changes to global OpenCode settings.
2. **No default model/agent change**: Existing default model and agent preserved.
3. **All agents use Nemotron**: Each agent frontmatter specifies `kilo/nvidia/nemotron-3.5-super-vl:free` explicitly.
4. **Modular prompt system**: 11 modules under `.opencode/prompts/claude-fable-adaptation/` (8 base + 3 cognitive: REASONING, LONG_TASKS, MARK_LINUX_ENGINEERING).
5. **No persistent memory**: Explicitly documented as unavailable; context lives in conversation and `.opencode/` files.
6. **No source code changes**: Existing Mark Linux source files are untouched.
7. **All modules loaded by reference**: mark-nemotron.md explicitly references all 11 modules by path. No module exists without being loaded.

## Cognitive Intelligence Upgrade (v2.0)

The base adaptation (v1.0) was upgraded with a cognitive instruction system:

- **REASONING.md** — Structured problem solving: separates facts/assumptions/hypotheses/unknowns, multi-perspective analysis, contradiction detection.
- **LONG_TASKS.md** — Checkpoint-based multi-session task management without persistent memory.
- **MARK_LINUX_ENGINEERING.md** — Project domain knowledge: workspace structure, priorities, protected infrastructure, VM preference.
- **CORE.md** — Expanded with instruction priority hierarchy and cognitive module loading table.
- **PLANNING.md** — Expanded with rollback requirements and acceptance criteria.
- **CODING.md** — Expanded with crate boundary inspection and caller/downstream analysis.
- **DEBUGGING.md** — Expanded to 11-step procedure with competing hypotheses.
- **VERIFICATION.md** — Added self-review checklist and PASS/FAIL/BLOCKED/UNVERIFIED distinction.
- **CONTEXT.md** — Expanded with important decisions and context waste avoidance.
- **TOOL_MAPPING.md** — Expanded with tool intelligence rules and removed functionality table.
- **All agents** — Updated to reference relevant cognitive modules by path.

See `docs/AI/NEMOTRON_AGENT/COGNITIVE_SYSTEM_DESIGN.md` for full architecture and `docs/AI/NEMOTRON_AGENT/CHANGELOG.md` for change history.

## Verification Method

Each adaptation decision is verified against:
- OpenCode v2.4.2 actual toolset (verified via `opencode.exe --help` and model list).
- Kilo provider model list (verified `kilo/nvidia/nemotron-3.5-super-vl:free` exists).
- Existing project structure (Cargo.toml workspace, no existing `.opencode/` directory).
