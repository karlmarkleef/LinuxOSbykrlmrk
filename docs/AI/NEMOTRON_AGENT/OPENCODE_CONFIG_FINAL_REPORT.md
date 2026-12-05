# Mark Linux OpenCode Configuration — Final Report

**Project:** Mark Linux (H:\LinuxOSbykrlmrk)
**OpenCode version:** v2.4.2
**Configuration version:** 1.0 (production-grade)
**Model:** kilo/nvidia/nemotron-3.5-super-vl:free (Kilo Gateway) — declared in agent frontmatter, not forced in opencode.jsonc

---

## Phase A — Discovery (completed)

Inspected before implementing:
- Repository root: Rust Cargo workspace at `H:\LinuxOSbykrlmrk`
- Existing `.opencode/`: Mark Nemotron cognitive system (5 agents + 11 prompt modules) + reference file `claude-code-fable-5.2.md` + prompts.zip
- No existing `opencode.jsonc`, no `AGENTS.md`, no `instructions/`, `skills/`, `commands/`
- Cargo workspace: 16 members (core services, storage, shared libraries, desktop GTK4 components); excluded crates documented
- GitHub CI: `.github/workflows/rust.yml` (static-checks, unit-tests, build-recovery-image, UEFI/BIOS boot tests)
- Build scripts: `build_iso.sh`, `manual-build.sh`, plus VM PowerShell scripts
- VM storage: `H:\LinuxOSbykrlmrk\MAI\VMs` (marklinux-install-test exists)
- OpenCode v2.4.2 standalone `opencode.exe` confirmed working; npm shim broken on this platform (unrelated to config)
- OpenCode settings file unchanged: `C:\Users\Admin\AppData\Roaming\ai.opencode.desktop\opencode.settings` (SHA-256 `6AF91D5B...`)

Nothing was modified during discovery.

---

## Phase B — Design (completed)

Design decisions:
- **Project-local configuration only:** All new files under project root; no global OpenCode settings changed.
- **No forced model/provider:** `opencode.jsonc` does not set a default model; agents declare `kilo/nvidia/nemotron-3.5-super-vl:free` in frontmatter.
- **MCP servers empty:** No MCP server verified as safely installable/authenticated for this project; documented as a recommendation rather than a nonfunctional config.
- **Plugins empty:** No placeholder plugins; only verified local integrations should be added.
- **Permission model:** default `ask`; read/grep/glob/shell:read-only allowed; destructive disk/partition/git-push operations denied.
- **16 specialized agents:** 5 existing Mark Nemotron agents preserved + 11 new domain specialists.
- **11 skills:** actionable procedures (not generic descriptions).
- **16 commands:** structured validation procedures, read-only by default, non-destructive.

---

## Phase C — Implementation (completed)

### Configuration inventory (25 new files + 2 modified root files)

**Root level (2 files):**
| File | Purpose |
|------|---------|
| `AGENTS.md` | Permanent engineering rules for Mark Linux (principles, Rust standards, Linux engineering, security, workflow, protected resources, Cargo workspace reference, agent selection guidance) |
| `opencode.jsonc` | OpenCode v2 project configuration (JSONC schema, instructions, agents/skills/commands directories, MCP, permissions, watcher exclusions, snapshot, formatter) |

**`.opencode/instructions/` (1 file):**
| File | Purpose |
|------|---------|
| `mark-linux-agent-instructions.md` | Adapted general engineering practices from Claude Code Fable 5.2, compatible with OpenCode; loads into every agent session |

**`.opencode/agents/` (16 agents):**
| Agent | Role |
|-------|------|
| mark-nemotron | Primary engineering agent (cognitive module system, priority hierarchy) |
| mark-explorer | Read-only repository exploration |
| mark-architect | System architecture & technical design |
| mark-debugger | Root-cause analysis |
| mark-reviewer | Independent code review |
| rust-engineer | Rust implementation, ownership, memory efficiency |
| linux-kernel-engineer | Linux kernel integration |
| arch-linux-engineer | Arch Linux packaging & distribution integration |
| bootloader-engineer | UEFI, GRUB, EFI, bootloader validation |
| initramfs-engineer | Initramfs & early userspace |
| build-engineer | Cargo workspace & build pipeline |
| ci-engineer | WSL2 CI & test orchestration |
| security-auditor | Static analysis & dependency auditing (read-only) |
| code-reviewer | Read-only code review & regression analysis |
| debugger | Log analysis & build/runtime failure investigation |
| documentation-engineer | Technical, architecture, API, release docs |

All 16 agents have valid frontmatter with `model: kilo/nvidia/nemotron-3.5-super-vl:free`.

**`.opencode/skills/` (11 skills, each with SKILL.md):**
| Skill | Purpose |
|-------|---------|
| rust-workspace | Rust workspace development procedures |
| rust-performance | Performance analysis & memory optimization |
| linux-kernel | Kernel integration procedures |
| arch-linux | Arch Linux packaging & integration |
| bootloader | UEFI/GRUB/EFI & boot integrity |
| initramfs | Initramfs construction & boot diagnostics |
| iso-build | ISO build diagnostics & artifact verification |
| wsl2-ci | WSL2 CI troubleshooting |
| vmware-validation | VMware boot validation & VM reuse |
| security-audit | Read-only security auditing |
| regression-analysis | Regression investigation & root-cause analysis |

**`.opencode/commands/` (16 commands):**
| Command | Purpose |
|---------|---------|
| project-status | Project overview: crates, git state, key files |
| architecture-review | Cross-crate dependency & boundary review |
| rust-check | `cargo check --workspace` |
| rust-test | `cargo test --workspace` |
| kernel-review | Linux kernel integration review |
| boot-review | UEFI/GRUB/EFI boot review |
| initramfs-review | Initramfs & early userspace review |
| iso-diagnose | ISO artifact diagnosis & checksum verification |
| build-diagnose | Build pipeline diagnosis |
| ci-diagnose | GitHub Actions CI diagnosis |
| security-audit | Read-only security audit |
| dependency-audit | Cargo dependency audit |
| regression-check | Regression root-cause investigation |
| full-review | Combined comprehensive review |
| release-check | Release readiness check |
| documentation-check | Documentation coverage check |

**Preserved (unchanged) from prior work:**
- `.opencode/claude-code-fable-5.2.md` (reference file, untouched)
- `.opencode/prompts.zip`
- `.opencode/agents/mark-{nemotron,explorer,architect,debugger,reviewer}.md`
- `.opencode/prompts/claude-fable-adaptation/` (11 cognitive modules)

---

## Phase D — Validation (completed)

| Check | Result | Evidence |
|-------|--------|----------|
| JSONC syntax | PASS | `ConvertFrom-Json` succeeds after stripping comments |
| `$schema` present | PASS | `https://opencode.ai/schema.json` |
| instructions configured | PASS | `.opencode/instructions/mark-linux-agent-instructions.md` |
| agents directory configured | PASS | `.opencode/agents` |
| skills directory configured | PASS | `.opencode/skills` |
| commands directory configured | PASS | `.opencode/commands` |
| MCP servers (empty, verified) | PASS | `{}` — no nonfunctional servers |
| permissions configured | PASS | allow: read, grep, glob, shell:read-only; deny: destructive disk/partition/git-push |
| watcher exclusions | PASS | 14 patterns (target/, *.vmdk, *.vmx, .git/, MAI/VMs/, temp/, build/, logs/, etc.) |
| snapshot config | PASS | maxAgeDays: 30, maxSnapshots: 50 |
| formatter config | PASS | rustfmt / `cargo fmt --all -- --check` |
| experimental features | PASS | `{}` — none enabled |
| All 16 agents exist | PASS | 16 `.md` files in `.opencode/agents/` |
| All 16 agents valid frontmatter | PASS | name + `model: kilo/nvidia/nemotron-3.5-super-vl:free` |
| All 11 skills have SKILL.md | PASS | 11 `SKILL.md` files |
| All 16 commands exist | PASS | 16 `.md` files in `.opencode/commands/` |
| Instruction file exists | PASS | `.opencode/instructions/mark-linux-agent-instructions.md` |
| AGENTS.md exists | PASS | Root-level engineering rules |
| Reference file preserved | PASS | `.opencode/claude-code-fable-5.2.md` unchanged |
| OpenCode settings unchanged | PASS | SHA-256 `6AF91D5B...` (matches baseline) |
| Default model unchanged | PASS | opencode.jsonc does not set a model |
| Default agent unchanged | PASS | No default agent override |
| No tracked source modified | PASS | `git status` shows only untracked new files |
| CI untouched | PASS | `.github/workflows/rust.yml` unmodified |
| VM/ISO untouched | PASS | `MAI/VMs/`, `tests/*.vmx`, `tools/*.iso` unmodified |
| C: untouched | PASS | No writes to C:\ |

**Runtime validation (requires live OpenCode session):**
Agent discovery, subagent invocation, command execution, and MCP connectivity cannot be scored without launching `opencode.exe` in `H:\LinuxOSbykrlmrk`. These are marked NOT TESTED / REQUIRES LIVE SESSION.

---

## Phase E — Final Report

### Security Report

**Permission boundaries:**
- Default permission mode: `ask` (user must approve sensitive operations)
- Allowed: read, grep, glob, shell:read-only (routine inspection)
- Denied: `shell:format-disk`, `shell:partition-disk`, `shell:rm-rf`, `shell:mkfs`, `shell:fdisk`, `shell:parted`, `git:push --force`, `git:push`
- Watcher exclusions prevent indexing of build artifacts, VM disks, package caches, and git internals

**Protected resources (enforced in AGENTS.md + instructions):**
- `C:\` and unrelated system directories
- The Lexar 256 GB disk (no format/repartition)
- Existing VMware virtual machines
- Existing WSL2 distributions and data
- Existing CI infrastructure (`.github/workflows/`)
- Bootloader, kernel, and ISO generation source code
- Existing ISO artifacts

**Security agents are read-only:** security-auditor and code-reviewer cannot call Write/Edit/destructive shell commands.

### Usage Guide

**Selecting agents:**
- OpenCode auto-discovers agents from `.opencode/agents/`. Select by name (e.g., mark-nemotron, rust-engineer, bootloader-engineer).
- Each agent declares `model: kilo/nvidia/nemotron-3.5-super-vl:free` in frontmatter.

**Invoking commands:**
- Commands are auto-discovered from `.opencode/commands/*.md`. Invoke as slash commands (e.g., `/rust-check`, `/security-audit`, `/full-review`).
- All commands are read-only by default and accept optional arguments where documented.

**Skill discovery:**
- Skills are auto-discovered from `.opencode/skills/<name>/SKILL.md`. All 11 skills contain actionable procedures.

**Plugins / MCP:**
- `opencode.jsonc` has empty `mcp.servers` and `plugins`. Add only after verifying package names, commands, and authentication. No placeholder or nonfunctional configurations included.

**Inspecting configuration:**
- `opencode.jsonc` — project configuration (JSONC, human-readable)
- `AGENTS.md` — permanent engineering rules
- `.opencode/instructions/mark-linux-agent-instructions.md` — per-session behavioral rules

**Adding new skills/agents:**
- New agent: create `.opencode/agents/<name>.md` with YAML frontmatter (`name`, `model`, `description`).
- New skill: create `.opencode/skills/<name>/SKILL.md` with valid frontmatter and actionable procedures.
- New command: create `.opencode/commands/<name>.md` with frontmatter and usage documentation.

---

## Overall Verdict: CONDITIONAL PASS

**PASS:** All static configuration files created and validated (JSONC syntax, agent frontmatter, skill/command discovery, permission rules, configuration integrity, OpenCode settings preserved, no source modifications).

**NOT TESTED:** Runtime agent discovery, subagent invocation, command execution, and MCP connectivity require a live OpenCode session launched in `H:\LinuxOSbykrlmrk`.

To complete runtime validation, launch `opencode.exe` in `H:\LinuxOSbykrlmrk` and exercise the agents, commands, and skills. No source code, CI, VMs, ISOs, or global OpenCode settings were modified.
