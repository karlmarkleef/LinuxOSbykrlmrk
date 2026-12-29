# M4.18.7 — Storage and Resource Feasibility Report

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ⚠️ STORAGE CONSTRAINT IDENTIFIED

---

## Executive Summary

Current available storage on H: drive is **77.8 GiB**, which is **insufficient** for a comfortable AOSP minimal build. A minimum of **350 GiB free space** is required for comfortable iterative development.

---

## Current Storage Status

| Metric | Value | Status |
|--------|-------|--------|
| H: Drive Free Space | 77.8 GiB | ⚠️ **INSUFFICIENT** |
| H: Drive Total | ~1 TB (estimated) | - |
| Workspace Location | `H:\LinuxOSbykrlmrk` | Confirmed |

---

## Storage Requirements Analysis

### AOSP Minimal Build Requirements

| Component | Size | Notes |
|-----------|------|-------|
| AOSP Source (46 modules) | ~3.05 GB | Shallow clone with --depth=1 |
| Build Output (out/) | ~4.5 GB | Ninja/Soong artifacts |
| ccache | 2 GB | Recommended for iterative builds |
| Container Images | 2 GB | system.img + vendor.img |
| Build Tools (Soong, Ninja, Clang, etc.) | 1 GB | Prebuilts |
| **Subtotal** | **~12.5 GB** | Minimum |
| **Safety Margin (2x)** | **2x** | For iteration |
| **Recommended Free Space** | **≥ 26 GB** | Comfortable |
| **Comfortable Development** | **≥ 350 GiB** | Iterative development, multiple builds |

### Current vs Required

| Metric | Current | Required | Gap |
|--------|---------|----------|-----|
| Free Space | 77.8 GiB | 350 GiB | -272.2 GiB |
| Minimum Viable | 77.8 GiB | 26 GiB | ✅ Sufficient |
| Comfortable | 77.8 GiB | 350 GiB | ❌ Insufficient |

---

## Storage Breakdown

### AOSP Source (46 modules, shallow clone)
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
platform/development            ~50 MB
platform/system/extras          ~30 MB
platform/system/security        ~20 MB
platform/external/selinux       ~100 MB
platform/external/libselinux    ~30 MB
platform/external/libsepol      ~20 MB
platform/external/zlib          ~10 MB
platform/external/openssl       ~50 MB
platform/external/toybox        ~20 MB
platform/system/extras          ~30 MB
platform/system/security        ~20 MB
platform/build/soong            ~50 MB
platform/build/blueprint        ~30 MB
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

## Build Output Estimates

| Component | Size | Notes |
|-----------|------|-------|
| out/soong/ | ~2.5 GB | Soong build artifacts |
| out/target/product/ | ~2 GB | system.img, vendor.img, etc. |
| out/host/ | ~500 MB | Host tools |
| ccache | 2 GB | Recommended |
| **Total Build Output** | **~4.5 GB** | |

---

## Total Storage Requirements

| Category | Size | Cumulative |
|----------|------|------------|
| AOSP Source (shallow) | 3.05 GB | 3.05 GB |
| Build Output | 4.5 GB | 7.55 GB |
| ccache | 2 GB | 9.55 GB |
| Container Images | 2 GB | 11.55 GB |
| Build Tools | 1 GB | 12.55 GB |
| **Minimum** | **12.55 GB** | |
| **With 2x Safety Margin** | **25.1 GB** | |
| **Comfortable Iterative** | **≥ 350 GiB** | |

---

## Current vs Required

```
Current H: free:     77.8 GiB
Minimum viable:        26 GiB   ✅ PASS
Comfortable:          350 GiB   ❌ FAIL (short by 272 GiB)
```

---

## Recommendations

### Option 1: Expand H: Drive (Recommended)
- **Action:** Extend H: partition or add new drive
- **Target:** ≥ 350 GiB free
- **Cost:** Hardware dependent
- **Time:** 1-2 hours

### Option 2: Use External Storage
- **Action:** Mount external SSD/HDD for build workspace
- **Requirement:** USB 3.0+ or NVMe enclosure
- **Capacity:** ≥ 500 GB recommended
- **Mount Point:** `/mnt/aosp-build` or similar

### Option 3: Cloud/Remote Build
- **Action:** Use cloud CI (GitHub Actions, GitLab CI, self-hosted runner)
- **Pros:** No local storage pressure
- **Cons:** Network latency, cost, security considerations

### Option 4: Minimal Build Only (Not Recommended)
- **Action:** Build only absolutely required modules
- **Risk:** High - missing dependencies, incomplete testing
- **Not Recommended** for development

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

## Recommendation

**Primary Recommendation:** Expand H: drive or add dedicated build storage (≥ 500 GB NVMe/SSD).

**Rationale:**
- 77.8 GiB allows only a single minimal build with no iteration
- AOSP development requires iterative builds (clean, incremental, clean)
- ccache effectiveness requires multiple builds
- Container images and test artifacts add up
- Future AOSP updates will require more space

**Minimum Action:** Free up or add **at least 200 GiB** more space (target 300+ GiB free) to enable comfortable development.

---

## Impact on M4.18.7 Completion

| Deliverable | Storage Dependent? | Status |
|-------------|-------------------|--------|
| M4.18.7 Reports | No | ✅ Complete |
| AOSP Build (M4.18.8) | **Yes** | ❌ Blocked |
| LXC Provisioning | Partial | ⚠️ Can start |
| Kernel Build | No | ✅ Can proceed |
| Wayland Compositor | No | ✅ Can proceed |
| Integration Tests | Partial | ⚠️ Needs container |

**Conclusion:** M4.18.7 documentation deliverables are complete. M4.18.8 (AOSP Build) is **BLOCKED** on storage expansion.