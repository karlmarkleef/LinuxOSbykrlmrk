---
name: iso-diagnose
description: Diagnose ISO build artifacts and verify checksums in Mark Linux.
---

# /iso-diagnose

Diagnose ISO build artifacts and verify checksums in Mark Linux.

## What it does

- Locates ISO artifacts in the project.
- Verifies artifact checksums (SHA-256).
- Reviews ISO build scripts (`build_iso.sh`, `manual-build.sh`).
- Reviews CI build-recovery-image job.

## Usage

```
/iso-diagnose
```

## Output

- ISO artifacts found (file paths, sizes).
- Checksums (actual SHA-256 values).
- Build scripts found.
- CI build job summary.
- Recommendations (read-only).
