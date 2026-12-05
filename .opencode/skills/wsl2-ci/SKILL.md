---
name: wsl2-ci
description: WSL2 CI troubleshooting procedures for Mark Linux. Windows + WSL2 + Ubuntu Server CI Runner environment.
---

# WSL2 CI Skill

## Purpose

Actionable procedures for WSL2 CI troubleshooting in Mark Linux.

## When to invoke

Use when the task involves the WSL2 CI environment, Ubuntu Server CI Runner, or Windows+WSL2 build issues.

## Procedures

### 1. Understand the CI environment

Mark Linux builds on Windows 11 + WSL2 + Ubuntu Server CI Runner. The GitHub CI (`rust.yml`) runs on `ubuntu-latest`.

### 2. Inspect CI workflows

Read `.github/workflows/rust.yml` for static-checks, unit-tests, build-recovery-image, and UEFI/BIOS boot tests.

### 3. Diagnose WSL2-specific issues

Confirm WSL2 distribution, kernel version, and filesystem assumptions match the CI environment.

## Constraints

- Do not modify CI pipelines without explicit authorization.
- Do not modify WSL2 distributions or their configurations.
- Do not re-run the full CI pipeline merely to validate configuration.

## Output

Report findings with workflow file paths, environment details, and diagnostic recommendations.
