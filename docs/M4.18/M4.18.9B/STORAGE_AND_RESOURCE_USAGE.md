# M4.18.9B — Storage and Resource Usage Report

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ CURRENT USAGE DOCUMENTED

---

## Executive Summary

Current storage status is 85 GiB free on H: drive (462 GiB total). Kernel build complete, AOSP source synced (~12 GiB). Minimum viable build requires ~26 GiB total.

---

## 1. Current Storage Usage (H: Drive)

| Metric | Value |
|--------|-------|
| Total Capacity | 462 GiB |
| Used | 378 GiB (82%) |
| **Free** | **85 GiB (18%)** |

---

## 2. Component Storage Breakdown

| Component | Location | Size | Status |
|-----------|----------|------|--------|
| **LEOS Target Kernel** | `/mnt/h/LinuxOSbykrlmrk/kernel/` | ~3 GiB | ✅ Built |
| Kernel source (linux-gregkh) | `kernel/linux-gregkh/` | ~2.5 GiB | ✅ |
| Kernel source (linux-source-6.12) | `kernel/linux-source-6.12/` | ~1.5 GiB | ✅ |
| Kernel install (modules) | `kernel/install/` | ~500 MiB | ✅ |
| **AOSP Minimal Source** | `/mnt/h/LinuxOSbykrlmrk/aosp-minimal/` | ~12 GiB | ✅ Synced |
| **LXC Container** | `/var/lib/lxc/marklinux-android/` | ~2 GiB | ✅ Running |
| **Weston (host)** | System packages | ~200 MiB | ✅ Installed |
| **LXC (host)** | System packages | ~150 MiB | ✅ Installed |

---

## 3. AOSP Build Storage Estimate

### Source (Already Synced)
| Category | Modules | Size |
|----------|---------|------|
| Core Runtime | 6 | 1.5 GiB |
| System Core | 3 | 1.2 GiB |
| Framework | 3 | 4.5 GiB |
| Graphics | 5 | 1.8 GiB |
| Audio/Binder/Build/Security | 13 | 3 GiB |
| **Total Source** | **35** | **~12 GiB** |

### Build Output (Estimated)
| Component | Estimated Size |
|-----------|----------------|
| `out/soong/` | ~2 GiB |
| `out/target/product/generic_x86_64/` | ~4 GiB |
| `out/host/linux-x86/` | ~1 GiB |
| **Total Build Output** | **~7 GiB** |

### Minimum Viable Total
| Phase | Size |
|-------|------|
| Source | 12 GiB |
| Build Output | 7 GiB |
| Container (Android userspace) | 4 GiB |
| Safety Margin | 3 GiB |
| **Total Required** | **~26 GiB** |

**Current Free: 85 GiB ✅ SUFFICIENT**

---

## 4. System Resources

| Resource | Current | Available | Status |
|----------|---------|-----------|--------|
| **CPU** | 12 cores (AMD Ryzen 5 5600X) | 12 cores | ✅ |
| **RAM** | 15 GiB total | 14 GiB free | ✅ |
| **Swap** | 5 GiB | 5 GiB free | ✅ |
| **Network** | lxcbr0 (10.0.3.1/24) | Active | ✅ |

---

## 5. Storage Projections

### If Building Full AOSP (Not Recommended)
| Phase | Size |
|-------|------|
| Full Source | 50+ GiB |
| Full Build | 50+ GiB |
| **Total** | **100+ GiB** |

**Current 85 GiB: INSUFFICIENT for full build**

### Recommended: Minimal Build Only
| Phase | Size |
|-------|------|
| Minimal Source | 12 GiB (synced) |
| Minimal Build | 7 GiB |
| Android Userspace | 4 GiB |
| **Total** | **23 GiB** |

**Current 85 GiB: ✅ SUFFICIENT with 62 GiB margin**

---

## 6. Cleanup Opportunities

| Item | Size | Safe to Remove |
|------|------|----------------|
| `kernel/linux/` (old shallow clone) | ~2 GiB | ✅ Yes |
| `kernel/linux-source-6.12/` | ~1.5 GiB | ✅ Yes (unused) |
| APT cache | ~1 GiB | ✅ Yes |
| Build temp files | Variable | After build |

**Potential cleanup: ~4.5 GiB**

---

## 7. Recommendations

1. **Proceed with minimal AOSP build** - 85 GiB is sufficient
2. **Clean up old kernel sources** after confirming linux-gregkh works
3. **Monitor storage during build** with `watch -n 30 'df -h /mnt/h'`
4. **Do NOT attempt full AOSP build** - requires 100+ GiB

---

## 8. Next Actions

| Action | Priority |
|--------|----------|
| Copy kernel to LEOS target | CRITICAL |
| Boot LEOS target with new kernel | CRITICAL |
| Start AOSP minimal build | HIGH |
| Monitor storage during build | HIGH |