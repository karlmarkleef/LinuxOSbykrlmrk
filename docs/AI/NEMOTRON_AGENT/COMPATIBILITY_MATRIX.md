# Mark Nemotron Compatibility Matrix

## Claude Code Functionality → OpenCode → Nemotron Compatibility

| Claude Functionality | OpenCode Equivalent | Nemotron Compatibility | Validation Result |
|----------------------|---------------------|------------------------|-------------------|
| Agent identity (system prompt) | `.opencode/agents/mark-nemotron.md` | Supported | PASS — agent file created with model frontmatter |
| Subagent types | `.opencode/agents/*.md` | Supported | PASS — 4 subagents created |
| Model selection | Frontmatter `model:` field | Supported — `kilo/nvidia/nemotron-3.5-super-vl:free` confirmed in Kilo list | PASS — model verified in `opencode.exe models` |
| Read file | Read tool | Supported | PASS — tool available in OpenCode v2.4.2 |
| Write file | Write tool | Supported | PASS — tool available |
| Edit file | Edit tool | Supported | PASS — tool available |
| Search content | Grep tool | Supported | PASS — tool available |
| Search files | Glob tool | Supported | PASS — tool available |
| Shell execution | Shell tool | Supported | PASS — tool available |
| Subagent invocation | SendMessage / Agent | Supported | PASS — tool available |
| Persistent memory | Not available | N/A — replaced with `.opencode/` docs | CONDITIONAL — no memory file; context in docs + conversation |
| Artifact tool (claude.ai) | Not available | N/A — removed | CONDITIONAL — local files used instead |
| Browser automation | Not available | N/A — removed | CONDITIONAL — not in v2.4.2 build |
| Computer use | Not available | N/A — removed | CONDITIONAL — not in v2.4.2 build |
| `<antml:reasoning_effort>` | Not applicable | N/A — removed | CONDITIONAL — not copied to Nemotron config |
| `<antml:thinking_mode>` | Not applicable | N/A — removed | CONDITIONAL — not copied to Nemotron config |
| CLAUDE.md project instructions | `AGENTS.md` + `.opencode/` modules | Supported | PASS — existing files respected |
| Gmail / Claude Docs tools | Not available | N/A — not relevant | CONDITIONAL — removed, not needed for Mark Linux |
| CronCreate/CronList | `tools.automation` | Supported | PASS — automation namespace available |
| Monitor tool | Monitor | Supported | PASS — tool available |
| Workflow tool | Workflow | Supported (requires opt-in) | PASS — available with user opt-in |

## Nemotron-Specific Compatibility Notes

1. **Model ID**: `kilo/nvidia/nemotron-3.5-super-vl:free` — confirmed present in `opencode.exe models` output under the `kilo/` provider.

2. **Vision input**: The model name includes `vl` (vision-language), but vision support through the Kilo Gateway route is UNVERIFIED. Marked as "Verified only if supported" in the validation matrix.

3. **Reasoning settings**: Claude-specific `<antml:reasoning_effort>` and `<antml:thinking_mode>` are NOT copied into Nemotron configuration. No unsupported model parameters are invented.

4. **Tool selection**: Nemotron's ability to reliably select and invoke OpenCode tools through the Kilo Gateway is UNVERIFIED until actual agent execution is tested.

## Actual Validation Results

| Test | Status | Evidence |
|------|--------|----------|
| OpenCode version confirmed | PASS | `opencode v2.4.2` |
| Model `kilo/nvidia/nemotron-3.5-super-vl:free` in Kilo list | PASS | Verified in `opencode.exe models` output |
| No existing `.opencode/` directory | PASS | Confirmed before creation |
| Existing OpenCode settings preserved | PASS | `opencode.settings` unchanged (only `firstLaunchOnboardingComplete`, `windowIds`, `backgroundColor`) |
| Agent files created | PASS | 5 agent files under `.opencode/agents/` |
| Prompt modules created | PASS | 8 modules under `.opencode/prompts/claude-fable-adaptation/` |
| Documentation created | PASS | 4 files under `docs/AI/NEMOTRON_AGENT/` |
| Git status clean (no source changes) | PASS | `git status` showed only untracked build artifacts |
| Agent execution tested | PENDING | Requires actual OpenCode session |
| Subagent execution tested | PENDING | Requires actual OpenCode session |
| Tool execution tested | PENDING | Requires actual OpenCode session |
| Vision input tested | PENDING | UNVERIFIED — depends on Kilo Gateway route |

## Verdict: CONDITIONAL PASS

Implementation files created and configuration preserved. Actual agent/tool/subagent execution and vision support remain UNVERIFIED pending an actual OpenCode session run.
