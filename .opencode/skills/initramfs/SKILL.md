---
name: initramfs
description: Initramfs construction, early userspace, root filesystem discovery, and boot diagnostics procedures for Mark Linux.
---

# Initramfs Skill

## Purpose

Actionable procedures for initramfs and early userspace tasks in Mark Linux.

## When to invoke

Use when the task involves initramfs construction, early userspace, root filesystem discovery, or boot diagnostics.

## Procedures

### 1. Inspect initramfs-related source

Search for initramfs, early userspace, and root filesystem discovery code:

```powershell
grep -rn 'initramfs\|initramfs\|rootfs\|root.fs' H:\LinuxOSbykrlmrk --include='*.rs' --include='*.sh' --include='*.md'
```

### 2. Validate initramfs contents

Before relying on an initramfs, validate its contents and root filesystem discovery logic.

### 3. Review boot diagnostics

Search for boot diagnostic scripts and logs:

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk -Recurse -Include *.log -Include *.sh | Select-Object FullName
```

## Constraints

- Do not modify initramfs or root filesystem tooling without explicit authorization.
- Validate initramfs contents before relying on them.
- Do not format or repartition disks.

## Output

Report findings with file paths, initramfs contents, boot logs, and diagnostic recommendations.
