<div align="center">

# ◈ CONTRIBUTING TO LEOS

### Help build a more coherent Linux desktop.

**Code · Testing · Documentation · Ideas**

</div>

---

Thank you for your interest in **Mark Linux (LEOS)**! Every useful bug report, test, documentation improvement, and carefully reviewed code change helps the project move forward.

This guide explains how to contribute without compromising the stability of the development environment or the project's existing work.

## 📌 Contents

- [Before you begin](#-before-you-begin)
- [Ways to contribute](#-ways-to-contribute)
- [Development rules](#-development-rules)
- [Testing expectations](#-testing-expectations)
- [Pull request checklist](#-pull-request-checklist)
- [Commit conventions](#-commit-conventions)
- [Security](#-security)

## 🚦 Before you begin

1. Read the [README](README.md) to understand the project.
2. Search existing issues and pull requests.
3. For large changes, open an issue or discussion before starting.
4. Create a dedicated branch for your work.

Suggested branch names:

| Type | Example |
| --- | --- |
| 🐛 Bug fix | `fix/terminal-scroll` |
| ✨ Feature | `feature/new-settings-panel` |
| 🎨 UI | `ui/consistent-titlebars` |
| 📚 Documentation | `docs/installation-guide` |
| ♻️ Refactor | `refactor/shell-components` |

## 🧭 Ways to contribute

### 🐛 Bug reports

A useful report should include:

- Exact LEOS build identifier.
- Hardware or virtual-machine configuration.
- Steps to reproduce the issue.
- Expected behavior and actual behavior.
- Relevant logs, screenshots, or error codes.
- Whether the problem is consistent or intermittent.

Please remove passwords, access tokens, private keys, and personal information from logs.

### ✨ Features and improvements

Before implementing a large feature, explain:

- The problem it solves.
- The proposed behavior.
- Alternatives considered.
- Dependencies and possible side effects.

Keep changes focused. A small, testable improvement is easier to review than a large collection of unrelated modifications.

### 🎨 Desktop and UI

LEOS is intended to have one recognizable visual identity. UI contributions should consider the whole desktop rather than styling an isolated application.

Pay attention to:

- Typography, spacing, colors, and corner treatment.
- Title bars, window controls, focus, and floating-window behavior.
- Keyboard navigation and accessibility.
- Screen scaling and different resolutions.
- Animation performance and reduced-motion behavior.
- Readability and performance on lower-resource hardware.

**Do not change the default keyboard shortcut set without prior discussion and approval.**

### ⚙️ Build and system components

For changes involving packages, build scripts, boot configuration, installer behavior, or system services:

1. Explain the reason for the change.
2. Identify affected files and dependencies.
3. Check generated files and build artifacts.
4. Run the relevant build and validation steps.
5. Test the resulting system in a virtual machine where possible.
6. Document known limitations.

Avoid broad cleanup commits that mix unrelated changes.

## 🛡️ Development rules

These rules are especially important for work on the LEOS development environment.

<details>
<summary><strong>🔴 Host system and storage protection</strong></summary>

- Do not modify, format, repartition, or alter the boot configuration of the host Windows `C:` drive as part of routine development or testing.
- Prefer isolated virtual machines for installation and boot testing.
- Do not perform destructive disk operations on a host machine.
- Keep test environments isolated and verify target disks before any disk-related operation.

</details>

<details>
<summary><strong>📚 Preserve project history</strong></summary>

- MAI M3.7–M3.20 documentation is preserved reference material and must be treated as read-only unless the maintainer explicitly approves a specific change.
- Do not delete or rewrite documentation simply to make the repository smaller.
- Do not remove components before checking references, dependencies, build scripts, and runtime behavior.
- Do not replace major source trees with reduced versions without understanding and documenting the consequences.

</details>

<details>
<summary><strong>🧪 Build does not equal verification</strong></summary>

A successful compilation or ISO build does not prove that a feature works.

Where practical, verify the actual runtime behavior, installation flow, first boot, and regression impact. Clearly distinguish build-tested, VM-tested, and hardware-tested results.

</details>

## 🧪 Testing expectations

Run the checks relevant to your changes:

- 🧹 Formatting, linting, and static analysis.
- 🧪 Unit and integration tests.
- 📦 Package and ISO build checks.
- 🖥️ Installer and first-boot tests in a VM.
- 🔍 Runtime checks for desktop applications and services.
- 🔁 Regression tests for existing workflows.

If a test could not be performed, state that clearly in your pull request.

## 📬 Pull request checklist

Before submitting, make sure your pull request explains:

- [ ] **Summary:** What changed and why?
- [ ] **Scope:** Which components and files are affected?
- [ ] **Testing:** Which commands and environments were used?
- [ ] **Results:** What passed, failed, or remains untested?
- [ ] **Risks:** Could this introduce regressions or migration issues?
- [ ] **Evidence:** Are screenshots, logs, or test output useful?

Keep pull requests focused and reasonably sized. Maintainers may request revisions or additional testing before merging.

## 🏷️ Commit conventions

Clear commit messages make project history easier to understand.

| Prefix | Use |
| --- | --- |
| `feat:` | New functionality |
| `fix:` | Bug fix |
| `ui:` | Visual or interaction changes |
| `docs:` | Documentation |
| `refactor:` | Internal restructuring |
| `test:` | Tests |
| `build:` | Build system |
| `chore:` | Maintenance |

Example:

```text
fix: preserve terminal scroll position while typing
```

## 🔐 Security

Do not publish exploitable vulnerabilities, credentials, private keys, or sensitive system information in public issues.

Use a private contact channel listed by the repository maintainers, if one is available.

## 💬 Questions and design proposals

For major architectural changes, explain the problem, intended result, alternatives, and trade-offs before beginning extensive implementation.

Constructive technical disagreement is welcome. Keep discussions respectful and focused on improving LEOS.

---

<div align="center">

### ◈ THANK YOU FOR CONTRIBUTING

Every tested fix, useful report, and thoughtful improvement moves LEOS forward.

**Mark Linux · LEOS**

<sub>Build carefully. Test honestly. Keep the experience coherent.</sub>

</div>
