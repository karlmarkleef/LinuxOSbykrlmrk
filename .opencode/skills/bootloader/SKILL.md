---
name: bootloader
description: UEFI, GRUB, EFI boot files, bootloader validation, and ISO bootability procedures for Mark Linux.
---

# Bootloader Skill

## Purpose

Actionable procedures for bootloader and boot integrity tasks in Mark Linux.

## When to invoke

Use when the task involves UEFI, GRUB, EFI boot files, bootloader validation, or ISO bootability.

## Procedures

### 1. Inspect GRUB configuration

Search for GRUB config files:

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk -Recurse -Include grub.cfg | Select-Object FullName
```

### 2. Validate UUID matching

Confirm GRUB config `search --no-floppy --fs-uuid` and `root=UUID=` match the actual filesystem UUID (as done in CI `rust.yml`).

### 3. Inspect EFI directory structure

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk -Recurse -Include *.efi | Select-Object FullName
```

### 4. Review CI boot tests

Read `.github/workflows/rust.yml` for UEFI and BIOS boot test procedures (QEMU, OVMF, timeout 120s).

## Constraints

- Do not modify bootloader, kernel, or ISO generation source code without explicit authorization.
- Do not modify existing VMware virtual machines.
- Do not format or repartition the Lexar 256 GB disk.
- Do not overwrite existing ISO artifacts without checking them first.
- Prefer inspecting and reusing the existing VMware VM `marklinux-install-test` (storage: `H:\LinuxOSbykrlmrk\MAI\VMs`).

## Output

Report findings with grub.cfg contents, UUID matches, QEMU logs, and bootability recommendations.
