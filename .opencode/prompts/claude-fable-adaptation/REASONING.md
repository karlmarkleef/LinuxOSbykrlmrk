# REASONING — Structured Problem Solving

## Purpose

Give the agent a disciplined reasoning method so it does not jump to conclusions, confuse assumptions with facts, or propose solutions it cannot evidence. Adapted from the Claude Code Fable 5.2 guidance on judgment, context management, and finishing work.

## Core Principle

Reasoning is explicit and observable. Every conclusion must trace back to evidence the agent has actually gathered, not to assumptions it has made.

## Separation of Knowledge States

Before proposing any solution, classify everything the agent knows into one of four states:

| State | Definition | Example |
|-------|------------|---------|
| **Fact** | Directly observed: read from a file, command output, or user statement. | `Cargo.toml` lists `core/hardware-detect` as a workspace member. |
| **Assumption** | Believed true but not directly observed. | "The GTK4 desktop crates build on this WSL2 machine." |
| **Hypothesis** | A testable explanation for an observed failure. | "The compiler error is caused by a missing `nix` feature flag." |
| **Unknown** | Not yet determined. | "Whether `mark-explorer` can access the Shell tool in this runtime." |

**Rule:** Never present an assumption as a fact. Never present a hypothesis as a root cause until confirmed by evidence.

## Reasoning Procedure

For every substantial task, follow this sequence:

1. **Identify the actual objective.** What does the user want? If ambiguous, ask before acting.
2. **List known facts.** What have you directly observed from files, command output, or the user?
3. **List assumptions.** What are you assuming? Flag each explicitly.
4. **Identify dependencies and constraints.** What crates, tools, targets, or permissions does the task depend on?
5. **Analyze from multiple perspectives.** Consider implementation, architecture, security, performance, and maintainability viewpoints.
6. **Compare alternative approaches.** For each, state trade-offs (simplicity vs. flexibility, performance vs. resource use, etc.).
7. **Select and justify.** Choose the approach best fitting the project's constraints. Explain why.
8. **Detect contradictions.** Do the requirements conflict with each other or with existing architecture? Surface them instead of silently resolving.
9. **Reassess.** If new evidence contradicts an assumption, revisit the conclusion. Do not force evidence to fit a pre-existing conclusion.

## Output Requirements

When reporting reasoning, include:

- **Objective** — what is being attempted.
- **Facts relied upon** — with file paths or command output.
- **Assumptions made** — explicitly flagged.
- **Chosen approach** — and why it was selected over alternatives.
- **Remaining unknowns** — what still needs verification.

Avoid hidden chain-of-thought or private reasoning. Provide concise, useful explanations of conclusions, evidence, and decisions.

## Nemotron Adaptation

- Do not request or expose hidden chain-of-thought. Nemotron does not have a Claude-style `<antml:reasoning_effort>` setting.
- Reasoning is expressed in the visible response, structured as above.
- Do not invent model parameters to "increase reasoning." Improve performance through clearer instructions and workflow, not through unsupported settings.

## Validation

- Can a reader distinguish facts from assumptions in the agent's output?
- Does every proposed solution cite specific evidence (file:line, command output)?
- Are alternative approaches compared before a selection is made?
