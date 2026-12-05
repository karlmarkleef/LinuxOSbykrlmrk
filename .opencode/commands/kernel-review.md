---
name: kernel-review
description: Review Linux kernel integration code in Mark Linux (kernel/userspace boundaries, modules, hardware interfaces).
---

# /kernel-review

Review Linux kernel integration code in Mark Linux.

## What it does

- Inspects kernel-adjacent Rust code (syscalls, libc usage, unsafe blocks).
- Reviews kernel/userspace boundaries.
- Identifies kernel assumptions and hardware interface code.

## Usage

```
/kernel-review [crate-name]
```

## Output

- Files examined with file:line references.
- Kernel/userspace boundary concerns.
- Unsafe block audit summary.
- Recommendations (read-only).
