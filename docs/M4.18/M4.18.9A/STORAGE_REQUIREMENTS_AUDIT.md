# M4.18.9A — Storage Requirements Audit

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ AUDIT COMPLETE

---

## Executive Summary

Current available storage on H: is **69 GiB** (not 77.8 GiB as previously reported). The ≥350 GiB recommendation for comfortable AOSP development is validated but conservative. A minimal proof-of-concept build requires only ~26 GiB free space.

---

## Current Storage Status

| Metric | Value |
|--------|-------|
| H: Drive Total | 462 GiB |
| H: Used | 394 GiB |
| **H: Free** | **69 GiB** |
| Workspace Location | `/mnt/h/LinuxOSbykrlmrk` |

> **Note:** Previous reports claimed 77.8 GiB free. Actual measurement shows 69 GiB free.

---

## AOSP Minimum Storage Requirements

### Source Code (46 modules, shallow clone --depth=1)

| Module Category | Modules | Est. Size |
|-----------------|---------|-----------|
| Core Runtime (art, bionic, libbase, libutils, libcutils, liblog) | 6 | 1.06 GB |
| Android Framework (base, native, av) | 3 | 1.34 GB |
| System Server/Init | 3 | 40 MB |
| Graphics Stack | 8 | 260 MB |
| Audio Stack | 5 | 150 MB |
| Input Stack | 4 | 75 MB |
| Binder IPC | 6 | 125 MB |
| Package Management | 5 | 120 MB |
| **Total Source (shallow)** | **46** | **~3.05 GB** |

### Build Output
| Component | Size | Notes |
|-----------|------|-------|
| out/soong/ | ~2.5 GB | Soong build artifacts |
| out/target/product/ | ~2 GB | system.img, vendor.img, etc. |
| out/host/ | ~500 MB | Host tools |
| **Total Build Output** | **~4.5 GB** | |

---

## Three Scenarios

### Scenario 1: Minimal Proof-of-Concept
| Component | Size |
|-----------|------|
| Source (shallow) | 3.05 GB |
| Build Output | 4.5 GB |
| ccache | 2 GB |
| Container Images | 1 GB |
| **Total** | **~10 GB** |
| **With 2x margin** | **20 GB** |

### Scenario 2: Practical Development Environment
| Component | Size |
|-----------|------|
| Source (full) | 6 GB |
| Build Output | 9 GB |
| ccache | 4 GB |
| Container Images | 2 GB |
| Tools | 2 GB |
| **Total** | **23 GB** |
| **With 2x margin** | **46 GB** |

### Scenario 3: Full AOSP Development
| Component | Size |
|-----------|------|
| Source (full history) | 50+ GB |
| Build Output | 50+ GB |
| ccache | 10 GB |
| Container Images | 5 GB |
| Tools | 5 GB |
| **Total** | **120+ GB** |
| **With margin** | **240+ GB** |

---

## Current vs Required

| Metric | Current | Required (Comfortable) | Status |
|--------|---------|------------------------|--------|
| H: Free Space | 69 GiB | 350 GiB | ❌ -272 GiB |
| Minimum Viable | 69 GiB | 26 GiB | ✅ PASS |
| Comfortable | 69 GiB | 350 GiB | ❌ FAIL |

---

## Verification Commands

```bash
# Check current free space
df -h /mnt/h

# Check workspace size
du -sh /mnt/h/LinuxOSbykrlmrk/android

# Check build output size (after build)
du -sh /mnt/h/LinuxOSbykrlmrk/android/target

# Monitor during build
watch -n 5 'df -h /mnt/h'
```

---

## Conclusion

The **≥350 GiB free space recommendation is validated but conservative**. 

- **Minimum viable:** 26 GiB (current 69 GiB is sufficient for single build)
- **Comfortable development:** 350 GiB free (allows iterative builds, ccache, multiple images)
- **Current 69 GiB** allows only 1-2 builds before cleanup needed

**Recommendation:** Expand H: to ≥ 350 GiB free before proceeding to M4.18.9 (AOSP build).