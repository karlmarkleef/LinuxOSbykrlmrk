---
name: security-audit
description: Rust security auditing and dependency auditing procedures for Mark Linux. Read-only.
---

# Security Audit Skill

## Purpose

Actionable read-only procedures for security auditing in Mark Linux.

## When to invoke

Use when the task involves static analysis, dependency auditing, security boundary review, or threat analysis.

## Procedures

### 1. Run clippy for security lints

```powershell
cargo clippy --workspace --all-targets
```

### 2. Audit for unsafe blocks

```powershell
grep -rn 'unsafe' H:\LinuxOSbykrlmrk --include='*.rs'
```

### 3. Audit for panics in library code

```powershell
grep -rn '\.unwrap\(\)\|\.expect()' H:\LinuxOSbykrlmrk --include='*.rs'
```

### 4. Check for hardcoded secrets

```powershell
grep -rn 'password\|secret\|token\|api_key' H:\LinuxOSbykrlmrk --include='*.rs' --include='*.toml' --include='*.env' -i
```

### 5. Review dependency auditing

Check `Cargo.lock` and dependency versions for known vulnerabilities.

## Constraints

- You are read-only. Do not call Write, Edit, or destructive shell commands.
- Never silently disable security checks.
- Never bypass failed verification by weakening tests.
- Flag hardcoded secrets; do not commit them.

## Output

Report findings ranked most-severe first, with file:line references, dependency references, and verdicts (CONFIRMED/PLAUSIBLE).
