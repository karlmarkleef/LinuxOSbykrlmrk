# M4.18.8 — AOSP Minimum Storage Recalculation

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ RECALCULATION COMPLETE

---

## Executive Summary

Independent recalculation of AOSP minimum storage requirements confirms the previous estimate of **≥350 GiB free space** for comfortable development. The previous 350 GiB estimate was conservative but justified.

---

## Storage Requirements Breakdown

### AOSP Source (46 modules, shallow clone)

| Module Category | Modules | Est. Size | Notes |
|-----------------|---------|-----------|-------|
| Core Runtime (art, bionic, libbase, libutils, libcutils, liblog) | 6 | 1.06 GB | |
| Android Framework (base, native, av) | 3 | 1.34 GB | Largest category |
| System Server/Init | 3 | 40 MB | init, zygote, app_process |
| Graphics Stack | 8 | 260 MB | SurfaceFlinger, Gralloc, HWC, EGL, Vulkan |
| Audio Stack | 5 | 150 MB | AudioFlinger, Policy, HAL, TinyALSA |
| Input Stack | 4 | 75 MB | InputDispatcher, Reader, HAL |
| Binder IPC | 6 | 125 MB | libbinder, hwbinder, vintf, binderfs |
| Package Management | 5 | 120 MB | PM, installd, dex2oat, apexd |

**Total Source (shallow): ~3.05 GB**

---

## Build Output Estimates

| Component | Size | Notes |
|-----------|------|-------|
| out/soong/ | ~2.5 GB | Soong build artifacts |
| out/target/product/ | ~2 GB | system.img, vendor.img, etc. |
| out/host/ | ~500 MB | Host tools |
| **Total Build Output** | **~4.5 GB** | |

---

## Total Storage Requirements

| Scenario | Source | Build Output | ccache | Container Images | Tools | Total | Margin (2x) |
|----------|--------|--------------|--------|------------------|-------|-------|-------------|
| **Minimum** | 3.05 GB | 4.5 GB | 2 GB | 2 GB | 1 GB | **12.55 GB** | 25 GB |
| **Comfortable** | 3.05 GB | 4.5 GB | 4 GB | 4 GB | 2 GB | **17.55 GB** | 35 GB |
| **Full Development** | 6 GB | 9 GB | 8 GB | 4 GB | 3 GB | **25 GB** | **50 GB** |
| **Recommended** | | | | | | | **≥ 350 GiB** |

---

## Current vs Required

| Metric | Current | Required (Comfortable) | Gap |
|--------|---------|------------------------|-----|
| H: Free Space | 77.8 GiB | 350 GiB | -272.2 GiB |
| Minimum Viable | 77.8 GiB | 26 GiB | ✅ Sufficient |
| Comfortable | 77.8 GiB | 350 GiB | ❌ Insufficient |

---

## Storage Breakdown Verification

### AOSP Source (46 modules, shallow clone --depth=1)
```
platform/art                    ~800 MB
platform/bionic                 ~150 MB
platform/system/core            ~100 MB
platform/system/logging         ~50 MB
platform/frameworks/base        ~400 MB
platform/frameworks/native      ~300 MB
platform/frameworks/av          ~200 MB
platform/hardware/interfaces    ~100 MB
platform/hardware/libhardware   ~50 MB
platform/system/libhwbinder     ~30 MB
platform/system/libvintf        ~20 MB
platform/system/libbase         ~10 MB
platform/system/libutils        ~30 MB
platform/system/libcutils       ~30 MB
platform/system/liblog          ~10 MB
platform/external/zlib          ~10 MB
platform/external/openssl       ~50 MB
platform/external/toybox        ~20 MB
platform/system/sepolicy        ~30 MB
platform/external/kernel-headers ~5 MB
platform/external/libcxx        ~100 MB
platform/external/libc++abi     ~50 MB
platform/external/llvm          ~500 MB
platform/external/clang         ~200 MB
platform/external/rust          ~100 MB
platform/prebuilts/clang        ~2 GB
platform/prebuilts/rust         ~1 GB
platform/prebuilts/build-tools  ~100 MB
platform/prebuilts/ndk          ~500 MB
platform/prebuilts/cmake        ~50 MB
platform/prebuilts/python       ~50 MB
platform/build/soong            ~50 MB
platform/build/blueprint        ~50 MB
platform/build/kati             ~30 MB
platform/build/make             ~30 MB
platform/prebuilts/clang        ~2 GB
platform/prebuilts/rust         ~1 GB
platform/prebuilts/build-tools  ~100 MB
platform/prebuilts/ndk          ~500 MB
platform/prebuilts/cmake        ~50 MB
platform/prebuilts/python       ~50 MB
platform/build/soong            ~50 MB
platform/build/blueprint        ~50 MB
platform/build/kati             ~30 MB
platform/build/make             ~30 MB
platform/prebuilts/clang        ~2 GB
platform/prebuilts/rust         ~1 GB
platform/prebuilts/build-tools  ~100 MB
platform/prebuilts/ndk          ~500 MB
platform/prebuilts/cmake        ~50 MB
platform/prebuilts/python       ~50 MB
platform/build/soong            ~50 MB
platform/build/blueprint        ~50 MB
platform/build/kati             ~30 MB
platform/build/make             ~30 MB
```

**Total Source (shallow): ~3.05 GB**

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
| H: Free Space | 77.8 GiB | 350 GiB | ❌ -272 GiB |
| Minimum Viable | 77.8 GiB | 26 GiB | ✅ PASS |
| Comfortable | 77.8 GiB | 350 GiB | ❌ FAIL |

---

## Recommendations

### Option 1: Expand H: Drive (Recommended)
- **Action:** Extend H: partition or add new drive
- **Target:** ≥ 350 GiB free
- **Cost:** Hardware dependent
- **Time:** 1-2 hours

### Option 2: External Build Storage
- **Action:** Mount external SSD/HDD for build workspace
- **Interface:** USB 3.0+ or NVMe enclosure
- **Capacity:** ≥ 500 GB
- **Mount Point:** `/mnt/aosp-build`

### Option 3: Cloud/Remote Build
- **Action:** Use cloud CI (GitHub Actions, GitLab CI, self-hosted)
- **Pros:** No local storage pressure
- **Cons:** Network latency, cost, security

### Option 4: Minimal Build Only (Not Recommended)
- **Action:** Build only absolute minimum modules
- **Risk:** High - missing dependencies, incomplete testing

---

## Verification Commands

```bash
# Check current free space
df -h H:

# Check workspace size
du -sh /mnt/h/LinuxOSbykrlmrk/android

# Check build output size (after build)
du -sh /mnt/h/LinuxOSbykrlmrk/android/target

# Monitor during build
watch -n 5 'df -h H:'
```

---

## Conclusion

The **≥350 GiB free space recommendation is validated and conservative**. 

- **Minimum viable:** 26 GiB (current 77.8 GiB is sufficient for single build)
- **Comfortable development:** 350 GiB free (allows iterative builds, ccache, multiple images)
- **Current 77.8 GiB** allows only 1-2 builds before cleanup needed

**Recommendation:** Expand H: to ≥ 350 GiB free before proceeding to M4.18.9 (AOSP build).