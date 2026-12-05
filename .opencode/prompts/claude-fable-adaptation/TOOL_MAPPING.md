# TOOL_MAPPING — Claude Code to OpenCode Tool Mapping and Capability Matrix

## Purpose

Map every instruction to tools actually available in OpenCode v2.4.2. Never invent Claude Code tools. Never claim an operation was performed if no actual tool invocation occurred.

## Verified OpenCode Tools (v2.4.2)

The following tools were confirmed available in this OpenCode installation:

| Capability | OpenCode Tool | Verified |
|------------|--------------|----------|
| Read file | Read | Yes |
| Write file | Write | Yes |
| Edit file | Edit | Yes |
| Search content | Grep | Yes |
| Search files | Glob | Yes |
| Execute shell | Shell | Yes |
| Invoke subagent | SendMessage / Agent | Yes |
| Notify user | PushNotification | Yes |
| Stop background task | TaskStop | Yes |
| Ask user question | AskUserQuestion | Yes |
| Search web | WebSearch | Yes |
| Fetch URL | WebFetch | Yes |
| Feedback | SendFeedback | Yes |
| List agents | ListAgents | Yes |
| List MCP resources | ListMcpResourcesTool | Yes |
| Read MCP resource | ReadMcpResourceTool | Yes |
| Read MCP resource dir | ReadMcpResourceDirTool | Yes |
| Automation (cron/scheduling) | tools.automation | Yes |
| Monitor long-running output | Monitor | Yes |
| Workflow orchestration | Workflow | Yes (requires explicit user opt-in) |

## Tool Intelligence Rules

- Use read-only tools (Read, Grep, Glob) before write-capable tools (Write, Edit) when practical.
- For potentially destructive operations, stop and request explicit authorization.
- Never claim an operation was performed if no actual tool invocation occurred.
- Reference code as `file_path:line_number`.
- Independent tool calls can run in parallel in one response.
- A denied tool call means the user declined it — adjust, don't retry verbatim.

## Claude Code to OpenCode Mapping

| Claude Code Concept | OpenCode Equivalent | Notes |
|---------------------|---------------------|-------|
| System prompt / agent definition | `.opencode/agents/*.md` with frontmatter `model` | Project-scoped agent files |
| Subagent types (`.claude/agents/*.md`) | `.opencode/agents/*.md` | Same frontmatter pattern, project-scoped |
| Model selection | Frontmatter `model: kilo/nvidia/nemotron-3.5-super-vl:free` | Per-agent model config |
| Persistent memory (`~/.claude/projects/.../memory/`) | Not available | Use `.opencode/` docs + conversation context |
| CLAUDE.md project instructions | `AGENTS.md` + `.opencode/` prompt modules | Existing project files respected |
| Artifact tool (claude.ai publishing) | Not available | Use local files in `.opencode/` and `docs/` |
| Browser automation (mcp__claude-in-chrome__) | Not available in this build | Removed; document as unsupported |
| Computer use (mcp__computer-use__) | Not available | Removed; document as unsupported |
| Gmail / Claude Docs / remote-trigger tools | Not available | Not relevant; not exposed |
| `<antml:reasoning_effort>` / `<antml:thinking_mode>` | Not applicable | Do not copy Claude-specific settings |

## Removed / Unsupported Functionality

| Removed | Reason |
|---------|--------|
| `<antml:reasoning_effort>` / `<antml:thinking_mode>` | Claude-specific; not supported by Nemotron/Kilo Gateway |
| Artifact tool (claude.ai publishing) | Not part of OpenCode toolset |
| Browser automation (mcp__claude-in-chrome__) | Not available in this OpenCode build |
| Computer use (mcp__computer-use__) | Not available in this OpenCode build |
| Persistent file-based memory | OpenCode does not expose a memory directory |
| Gmail / Claude Docs / remote-trigger tools | Not relevant; not exposed |
| Anthropic API instructions | Removed (third-party, untrusted) |

## Tool Limitations

- Subagents inherit the parent model unless overridden in frontmatter (all subagents use `kilo/nvidia/nemotron-3.5-super-vl:free`).
- Do not assume subagents can access tools the installed runtime does not expose.
- Workflow tool requires explicit user opt-in ("use a workflow").
- Vision input: verify only if supported by the Kilo Gateway route for `nemotron-3.5-super-vl:free`. Do not treat `vl` in the model name as proof of vision support.
- No persistent memory file; use `.opencode/prompts/` modules and `docs/AI/NEMOTRON_AGENT/` for documentation.
