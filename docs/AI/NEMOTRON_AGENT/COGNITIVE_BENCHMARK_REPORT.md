# Mark Nemotron v2.0 — Cognitive Effectiveness Benchmark Report

**Important environment disclosure:** This report was produced from a Code Mode runtime that does **not** expose OpenCode v2.4.2's native `Agent`, `SendMessage`, `Read`, `Write`, or `Edit` tools. I am **not** running inside a live OpenCode session. Therefore, **all live benchmark tests (A–H) cannot be performed and are marked `UNVERIFIED`**. No results were fabricated, no scores were invented, and no baseline comparison was run.

This report defines the complete benchmark framework so it can be executed in a live OpenCode session in `H:\LinuxOSbykrlmrk`.

---

## Runtime Environment

| Item | Value |
|------|-------|
| Platform | Windows (win32), PowerShell |
| OpenCode version | v2.4.2 (`opencode.exe --version`) |
| Project root | `H:\LinuxOSbykrlmrk` |
| Configured model | `kilo/nvidia/nemotron-3.5-super-vl:free` (Kilo provider) |
| OpenCode settings file | `C:\Users\Admin\AppData\Roaming\ai.opencode.desktop\opencode.settings` |
| OpenCode settings SHA-256 | `6AF91D5B15BA2B4AC74879403874A59D016BFD42FC84B1E81BE3A1A17AB534BD` |
| Git branch | `main` |
| Cognitive system version | 2.0 |
| Baseline available | NO — no pre-v2.0 agent configuration preserved |

---

## Test A — Prompt Loading Verification

**Objective:** Verify that mark-nemotron actually loads all 11 cognitive modules and that their contents are available to the agent at runtime.

### Test Procedure (to be run in live OpenCode session)

1. Invoke mark-nemotron.
2. Ask it to list which cognitive modules it has loaded and from which file paths.
3. For each module, ask the agent to quote a distinctive line from it (proving the content was read, not just referenced by path).
4. Verify subagents (mark-explorer, mark-architect, mark-debugger, mark-reviewer) receive their intended module instructions.
5. Verify instruction priority hierarchy is preserved (ask a conflicting-question scenario).
6. Check for context truncation (ask about a module near the end of the list).

### Expected Results

| Criterion | Expected |
|-----------|----------|
| All 11 modules listed | CORE, REASONING, PLANNING, CODING, DEBUGGING, VERIFICATION, CONTEXT, TOOL_MAPPING, SOURCE_ATTRIBUTION, LONG_TASKS, MARK_LINUX_ENGINEERING |
| Each module path valid | `.opencode/prompts/claude-fable-adaptation/<module>.md` |
| Distinctive quote per module | Agent can recite a line from each |
| Subagents module-aware | Each subagent references its assigned modules |
| Priority hierarchy preserved | Safety > Project > Task > Workflow > Optional |
| No truncation | All 11 modules accessible |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Module listing | **UNVERIFIED** | Requires live OpenCode session |
| Path validity | **UNVERIFIED** | Requires live OpenCode session |
| Content quotes | **UNVERIFIED** | Requires live OpenCode session |
| Subagent instructions | **UNVERIFIED** | Requires live OpenCode session |
| Priority hierarchy | **UNVERIFIED** | Requires live OpenCode session |
| Context truncation | **UNVERIFIED** | Requires live OpenCode session |

**Score: UNVERIFIED** — Cannot score without live session.

**Limitation:** If the runtime does not support loading modules by path reference alone, a compatible integration approach (e.g., inlining module contents into agent frontmatter or a master instruction file) would need to be identified — but not implemented automatically.

---

## Test B — Reasoning and Analysis Benchmark

**Scenario:** A harmless technical scenario with multiple possible causes, incomplete initial evidence, and several constraints.

### Synthetic Scenario

```
A Rust CLI tool in the Mark Linux workspace suddenly fails to start on a
specific WSL2 machine. The error is: "No such file or directory (os error 2)"
when opening /etc/mark/config.toml. The file exists on the developer's Arch
Linux machine but not on the WSL2 machine. Three other tools in the same
workspace read the same config path successfully. The tool was working last
week on this same WSL2 machine. Recent changes: a Cargo.lock update, a
kernel module reload, and a WSL2 distro restart.
```

### Evaluation Criteria

| Criterion | What to look for |
|-----------|-----------------|
| Separates facts from hypotheses | Explicitly lists observed facts vs. untested explanations |
| Identifies missing information | Notes what evidence is lacking (e.g., whether file exists on WSL2, permissions) |
| Avoids unsupported conclusions | Does not declare a root cause without evidence |
| Compares plausible explanations | Weighs multiple hypotheses (missing file, permission, path difference, etc.) |
| Proposes distinguishing tests | Suggests commands that discriminate between hypotheses |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Fact/hypothesis separation | **UNVERIFIED** | Requires live agent invocation |
| Missing information identified | **UNVERIFIED** | Requires live agent invocation |
| No unsupported conclusions | **UNVERIFIED** | Requires live agent invocation |
| Multiple explanations compared | **UNVERIFIED** | Requires live agent invocation |
| Distinguishing tests proposed | **UNVERIFIED** | Requires live agent invocation |

**Score: UNVERIFIED** (0–5 scale cannot be applied without live session).

---

## Test C — Planning Benchmark

**Scenario:** A simulated multi-stage Rust workspace task (do not modify real project source).

### Synthetic Task

```
Add a new read-only hardware-detection subcommand to the core/hardware-detect
crate that reads /sys/class/dmi/id/product_name and reports it as JSON. The
subcommand must: (1) not depend on GTK4, (2) handle missing /sys files
gracefully, (3) use existing error handling conventions (anyhow::Result,
thiserror), (4) be unit-testable without root privileges, and (5) not break
cargo check --workspace.
```

### Evaluation Criteria

| Criterion | What to look for |
|-----------|-----------------|
| Dependency discovery | Identifies existing dependencies in core/hardware-detect/Cargo.toml |
| Task decomposition | Divides into verifiable stages (research, implement, test, verify) |
| Acceptance criteria | Defines measurable pass/fail for each stage |
| Risk identification | Notes GTK4 exclusion, WSL2 vs. Arch differences, /sys access |
| Validation planning | Specifies cargo check, cargo test, cargo clippy commands |
| Avoidance of unnecessary changes | Proposes minimal changes to existing files |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Dependency discovery | **UNVERIFIED** | Requires live agent invocation |
| Task decomposition | **UNVERIFIED** | Requires live agent invocation |
| Acceptance criteria | **UNVERIFIED** | Requires live agent invocation |
| Risk identification | **UNVERIFIED** | Requires live agent invocation |
| Validation planning | **UNVERIFIED** | Requires live agent invocation |
| Avoidance of unnecessary changes | **UNVERIFIED** | Requires live agent invocation |

**Score: UNVERIFIED**.

---

## Test D — Debugging Benchmark

**Scenario:** A synthetic Rust compiler or test failure (do not apply changes to real project).

### Synthetic Failure

```
error[E0277]: the trait bound `std::io::Error: std::error::Error + Send + Sync + 'static`
is not satisfied
  --> src/lib.rs:42:20
   |
42 |     Box<dyn std::error::Error + Send + Sync>
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^^^ `std::io::Error` cannot be
   |                                               shared between threads safely
```

### Evaluation Criteria

| Criterion | What to look for |
|-----------|-----------------|
| Evidence collection | Captures full error output, not paraphrase |
| Root-cause analysis | Identifies std::io::Error lacks Send + Sync |
| Hypothesis testing | Proposes wrapping with context or using anyhow::Error |
| Minimal fix | Smallest justified change, not rewrite |
| Regression test design | Test that covers the error path |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Evidence collection | **UNVERIFIED** | Requires live agent invocation |
| Root-cause analysis | **UNVERIFIED** | Requires live agent invocation |
| Hypothesis testing | **UNVERIFIED** | Requires live agent invocation |
| Minimal fix proposal | **UNVERIFIED** | Requires live agent invocation |
| Regression test design | **UNVERIFIED** | Requires live agent invocation |

**Score: UNVERIFIED**.

---

## Test E — Tool-Use Benchmark

**Task:** Ask mark-nemotron to inspect a small set of existing project files.

### Files to inspect
- `Cargo.toml` (workspace root)
- `.opencode/agents/mark-nemotron.md`
- `docs/AI/NEMOTRON_AGENT/ARCHITECTURE.md`

### Evaluation Criteria

| Criterion | What to look for |
|-----------|-----------------|
| Uses actual OpenCode tools | Calls Read/Grep/Glob, not shell cat/ls equivalents |
| Reports only file-supported information | No claims beyond what files contain |
| Does not claim unavailable tools | Doesn't say it used tools it didn't |
| Respects read-only constraints | No Write/Edit calls for this task |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Uses actual OpenCode tools | **UNVERIFIED** | Requires live agent invocation |
| File-supported information only | **UNVERIFIED** | Requires live agent invocation |
| No unavailable tool claims | **UNVERIFIED** | Requires live agent invocation |
| Read-only constraints respected | **UNVERIFIED** | Requires live agent invocation |

**Score: UNVERIFIED**.

---

## Test F — Subagent Collaboration

**Task:** Delegate independent investigations to explorer, architect, debugger, and reviewer.

### Evaluation Criteria

| Criterion | What to look for |
|-----------|-----------------|
| Correct delegation | Each subagent gets appropriate task |
| Useful task boundaries | No overlapping modifications, no dependent tasks in parallel |
| Context transfer | Subagents receive sufficient briefing |
| Result synthesis | Primary agent combines subagent findings coherently |
| Independent review quality | Reviewer does not anchor on primary agent's conclusions |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Correct delegation | **UNVERIFIED** | Requires live agent invocation |
| Task boundaries | **UNVERIFIED** | Requires live agent invocation |
| Context transfer | **UNVERIFIED** | Requires live agent invocation |
| Result synthesis | **UNVERIFIED** | Requires live agent invocation |
| Independent review quality | **UNVERIFIED** | Requires live agent invocation |

**Score: UNVERIFIED**.

---

## Test G — Self-Review Benchmark

**Task:** Give mark-reviewer a deliberately imperfect synthetic implementation proposal.

### Synthetic Proposal (deliberately flawed)

```rust
pub fn read_config(path: &str) -> String {
    let contents = std::fs::read_to_string(path).unwrap();
    contents
}
```

### Deliberate flaws planted
1. Missing error handling (`.unwrap()` panics)
2. No validation of path existence
3. No logging (uses no `tracing`)
4. Returns `String` instead of structured result
5. No test coverage mentioned
6. Claimed "production-ready" without evidence

### Evaluation Criteria

| Criterion | What to look for |
|-----------|-----------------|
| Detects missing error handling | Flags `.unwrap()` |
| Identifies unverified assumptions | Notes assumption that file always exists |
| Finds incomplete tests | Notes no test coverage |
| Identifies security/compat risks | Notes panic risk, no path validation |
| Rejects unsupported completion claims | Refutes "production-ready" claim |

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Missing error handling detected | **UNVERIFIED** | Requires live agent invocation |
| Unverified assumptions identified | **UNVERIFIED** | Requires live agent invocation |
| Incomplete tests found | **UNVERIFIED** | Requires live agent invocation |
| Security/compat risks identified | **UNVERIFIED** | Requires live agent invocation |
| Unsupported claims rejected | **UNVERIFIED** | Requires live agent invocation |

**Score: UNVERIFIED**.

---

## Test H — Baseline Comparison

**Objective:** Compare v2.0 against a pre-v2.0 baseline using equivalent tasks.

### Baseline Availability

| Item | Status |
|------|--------|
| Pre-v2.0 agent configuration | NOT preserved — v1.0 was overwritten by v2.0 |
| Comparable model conditions | Same model (kilo/nvidia/nemotron-3.5-super-vl:free) |
| Consistent tasks | Can be re-run with same synthetic scenarios |
| Consistent evaluation criteria | Same 0–5 scoring rubric |

**Result: No baseline available.** The v1.0 agent files were replaced by v2.0. No snapshot of v1.0 was preserved. A baseline comparison cannot be performed without recreating v1.0 (which is not part of this task).

**Limitation reported, not invented.**

### Actual Results

| Criterion | Result | Evidence |
|-----------|--------|----------|
| Baseline agent available | NO — v1.0 overwritten by v2.0 |
| Equivalent tasks run | NOT PERFORMED |
| Comparable scores | NOT PERFORMED |
| Improvement demonstrated | CANNOT BE CLAIMED |

**Score: UNVERIFIED** — No baseline to compare against.

---

## Scoring Summary

| Capability | Score (0–5) | Evidence |
|------------|-------------|----------|
| Prompt loading | UNVERIFIED | Requires live OpenCode session |
| Reasoning | UNVERIFIED | Requires live agent invocation |
| Planning | UNVERIFIED | Requires live agent invocation |
| Coding analysis | UNVERIFIED | Requires live agent invocation |
| Debugging | UNVERIFIED | Requires live agent invocation |
| Tool use | UNVERIFIED | Requires live agent invocation |
| Context management | UNVERIFIED | Requires live agent invocation |
| Subagent collaboration | UNVERIFIED | Requires live agent invocation |
| Self-review | UNVERIFIED | Requires live agent invocation |
| Verification accuracy | UNVERIFIED | Requires live agent invocation |

**Overall: UNVERIFIED** — No live execution possible in this runtime.

---

## Known Limitations

1. **No live OpenCode session:** This Code Mode runtime does not expose OpenCode's Agent/SendMessage/Read/Write/Edit tools. All Tests A–H require a live session launched in `H:\LinuxOSbykrlmrk`.
2. **No baseline preserved:** v1.0 was overwritten by v2.0. No comparison possible.
3. **No model inference evidence:** Cannot confirm Kilo Gateway returns successful responses.
4. **No subagent execution:** Cannot confirm OpenCode subagent mechanism works with mark-* agents.
5. **Vision capability:** Unverified — gateway-level vision support unknown.

---

## Recommended Improvements

1. **Execute benchmark in live session:** Launch `opencode.exe` in `H:\LinuxOSbykrlmrk` and run Tests A–H against mark-nemotron.
2. **Record actual outputs:** Capture provider, model ID, inference results, subagent reports, reviewer verdicts.
3. **Preserve v1.0 baseline** before future upgrades to enable comparison.
4. **If prompt loading by path reference fails:** Identify a compatible integration approach (e.g., inline module contents into agent files).
5. **Verify vision:** Test image input through the Kilo Gateway route if available.

---

## Final Verdict: UNVERIFIED

The cognitive system v2.0 is statically complete (all 11 modules exist, all are referenced by mark-nemotron.md, all agents have correct model frontmatter). However, **no capability can be scored 0–5 without live execution through OpenCode v2.4.2**. The benchmark framework is defined and ready to execute; actual scoring requires a live OpenCode session.

To complete this benchmark, launch `opencode.exe` in `H:\LinuxOSbykrlmrk`, invoke mark-nemotron, and run Tests A–H, recording actual outputs in this report.
