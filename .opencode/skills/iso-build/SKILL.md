---
name: iso-build
description: ISO build diagnostics and artifact verification procedures for Mark Linux.
---

# ISO Build Skill

## Purpose

Actionable procedures for ISO build diagnostics and artifact verification in Mark Linux.

## When to invoke

Use when the task involves ISO generation, build artifacts, or artifact verification.

## Procedures

### 1. Inspect ISO build scripts

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk -Recurse -Include build_iso.sh,manual-build.sh | Select-Object FullName
```

### 2. Verify build artifacts

Check for existing ISO artifacts and their checksums:

```powershell
Get-ChildItem -Path H:\LinuxOSbykrlmrk -Recurse -Include *.iso | Select-Object FullName, Length
```

### 3. Verify checksums

Record actual checksums (SHA-256) of build artifacts, not assumed values.

### 4. Review CI build job

Read `.github/workflows/rust.yml` `build-recovery-image` job for build and verification steps (QEMU, fdisk, losetup, mount, GRUB config UUID validation).

## Constraints

- Do not modify build scripts without explicit authorization.
- Do not overwrite existing ISO artifacts without checking them first.
- Verify checksums of downloaded or built artifacts; record actual checksums.

## Output

Report findings with build script paths, artifact checksums, and verification results.
