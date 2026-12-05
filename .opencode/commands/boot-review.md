---
name: boot-review
description: Review bootloader configuration (UEFI, GRUB, EFI) and boot integrity in Mark Linux.
---

# /boot-review

Review bootloader configuration and boot integrity in Mark Linux.

## What it does

- Inspects GRUB configuration (`grub.cfg`).
- Validates UUID matching between GRUB config and filesystem.
- Inspects EFI boot files.
- Reviews CI boot test procedures (`.github/workflows/rust.yml`).

## Usage

```
/boot-review
```

## Output

- GRUB config files found (file paths).
- UUID match status.
- EFI files found.
- CI boot test summary (UEFI/BIOS).
- Recommendations (read-only).
