---
name: vmware-validation
description: VMware boot validation procedures for Mark Linux. VMware Workstation Pro testing and marklinux-install-test VM reuse.
---

# VMware Validation Skill

## Purpose

Actionable procedures for VMware boot validation in Mark Linux.

## When to invoke

Use when the task involves VMware virtual machines, boot testing, or ISO validation in VMware.

## Procedures

### 1. Locate existing VMs

VM storage path: `H:\LinuxOSbykrlmrk\MAI\VMs`

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk\MAI\VMs -Recurse -Include *.vmx,*.vmdk | Select-Object FullName, Length
```

### 2. Prefer reusing marklinux-install-test

Inspect and reuse the existing VMware VM `marklinux-install-test` rather than creating another VM.

### 3. Validate boot behavior

Check VMware VM configuration (.vmx) for boot order, EFI/BIOS settings, and disk attachments.

## Constraints

- Do not modify existing VMware virtual machines without explicit authorization.
- Do not create unnecessary additional VMs.
- Do not format or repartition the Lexar 256 GB disk.

## Output

Report findings with VM paths, .vmx configuration, and boot validation recommendations.
