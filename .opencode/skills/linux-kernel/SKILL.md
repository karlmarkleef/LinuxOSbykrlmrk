---
name: linux-kernel
description: Linux kernel integration procedures for Mark Linux. Kernel configuration, modules, hardware interfaces.
---

# Linux Kernel Skill

## Purpose

Actionable procedures for Linux kernel integration tasks in Mark Linux.

## When to invoke

Use when the task involves kernel configuration, kernel modules, hardware interfaces, or kernel/userspace boundaries.

## Procedures

### 1. Understand kernel/userspace boundaries

Identify which components run in kernel space vs. userspace. Do not leak kernel concerns into userspace APIs.

### 2. Inspect kernel-related source

Search for kernel interfaces, syscalls, and module code:

```powershell
grep -rn 'unsafe' H:\LinuxOSbykrlmrk\shared\system-backend\src
grep -rn 'libc::' H:\LinuxOSbykrlmrk\shared\system-backend\src
```

### 3. Validate kernel assumptions

Before changing kernel-adjacent code, confirm:
- The target kernel version and configuration.
- Module dependencies and loading order.
- Syscall availability on the target architecture.

### 4. Coordinate with bootloader and initramfs

Kernel boot-time integration involves GRUB/UEFI (bootloader-engineer) and initramfs (initramfs-engineer).

## Constraints

- Do not modify the Linux kernel source unless explicitly tasked and authorized.
- Respect kernel/userspace boundaries.
- Follow Linux conventions for file layout and syscall usage.

## Output

Report findings with file:line references, kernel assumptions, and recommended changes.
