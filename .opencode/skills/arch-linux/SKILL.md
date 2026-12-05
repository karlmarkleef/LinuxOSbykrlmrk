---
name: arch-linux
description: Arch Linux base procedures for Mark Linux. Packaging, repositories, system updates, distribution integration.
---

# Arch Linux Skill

## Purpose

Actionable procedures for Arch Linux integration in Mark Linux.

## When to invoke

Use when the task involves Arch Linux packages, repositories, system updates, or distribution integration.

## Procedures

### 1. Identify Arch Linux packages

Search for package references, PKGBUILD files, or pacman-related configuration:

```powershell
grep -rn 'pacman\|PKGBUILD\|archlinux' H:\LinuxOSbykrlmrk --include='*.md' --include='*.sh' --include='*.toml'
```

### 2. Validate distribution integration

Confirm Mark Linux components follow Arch Linux filesystem hierarchy and package naming conventions.

### 3. Review systemd units

Inspect systemd unit files for service management conventions:

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk -Recurse -Include *.service | Select-Object FullName
```

## Constraints

- Do not modify system packages or repositories unless explicitly tasked and authorized.
- Do not modify WSL2 distributions or their configurations.
- Follow Arch Linux packaging and filesystem hierarchy conventions.

## Output

Report findings with package names, file paths, and integration recommendations.
