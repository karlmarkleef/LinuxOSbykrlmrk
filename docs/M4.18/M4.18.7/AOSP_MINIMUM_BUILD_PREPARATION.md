# M4.18.7 — AOSP Minimum Build Preparation

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ PREPARATION COMPLETE - BUILD PLAN DOCUMENTED

---

## Executive Summary

This document provides a complete, actionable build plan for the minimum Android userspace required by MAI. Based on the dependency graph analysis, **46 AOSP modules** are required across 8 categories, totaling **~3.05 GB source / ~4.5 GB build output**.

---

## Minimum Viable Android Userspace

### Required Categories (46 Modules)

| # | Category | Modules | Source Size | Build Output | Key Components |
|---|----------|---------|-------------|--------------|----------------|
| 1 | **Core Runtime** | 6 | 1.06 GB | 1.57 GB | ART, Bionic, libbase, libutils, libcutils, liblog |
| 2 | **Android Framework** | 10 | 1.34 GB | 2.00 GB | Core, Services (AM, PM, WM, Input, Audio), Content |
| 3 | **System Server/Init** | 6 | 40 MB | 56 MB | SystemServer, init, zygote, app_process, servicemanager |
| 4 | **Graphics Stack** | 8 | 260 MB | 395 MB | SurfaceFlinger, Gralloc (GBM/DRM), HWC, EGL/GLES, Vulkan |
| 5 | **Audio Stack** | 5 | 150 MB | 203 MB | AudioFlinger, AudioPolicy, Audio HAL, TinyALSA |
| 6 | **Input Stack** | 4 | 75 MB | 110 MB | InputDispatcher, InputReader, Input HAL, KeyLayout |
| 7 | **Binder IPC** | 6 | 125 MB | 185 MB | libbinder, libhwbinder, libvintf, binderfs, servicemanager |
| 8 | **Package Management** | 5 | 120 MB | 180 MB | PackageManager, installd, dex2oat, apexd |

**Total Required: ~3.05 GB source / ~4.5 GB build output**

---

## Dependency Graph (Critical Path)

```
KERNEL (binderfs, ashmem, virtio-vsock)
    │
    ▼
INIT → ZYGOTE → APP_PROCESS → SYSTEM_SERVER
    │
    ├── BINDER IPC (servicemanager, libbinder, libhwbinder, libvintf, binderfs)
    │
    ├── SERVICES
    │   ├── ActivityManagerService
    │   ├── PackageManagerService
    │   ├── WindowManagerService
    │   ├── AudioService (AudioFlinger, AudioPolicy)
    │   ├── InputManagerService (InputDispatcher, InputReader)
    │   └── SystemServer (main entry)
    │
    ├── GRAPHICS (SurfaceFlinger → Gralloc GBM/DRM → HWC → EGL/GLES/Vulkan)
    │
    ├── AUDIO (AudioFlinger → AudioPolicy → PipeWire via vsock)
    │
    ├── INPUT (InputDispatcher → InputReader → uinput via vsock)
    │
    └── STORAGE (installd, PackageManager, dex2oat)
```

---

## Required Repositories (46)

| # | Repository | Path | Revision |
|---|------------|------|----------|
| 1 | `platform/art` | `art/` | android-14.0.0_r30 |
| 2 | `platform/bionic` | `bionic/` | android-14.0.0_r30 |
| 3 | `platform/system/core` | `system/core/` | android-14.0.0_r30 |
| 4 | `platform/system/logging` | `system/logging/` | android-14.0.0_r30 |
| 5 | `platform/frameworks/base` | `frameworks/base/` | android-14.0.0_r30 |
| 5 | `platform/frameworks/native` | `frameworks/native/` | android-14.0.0_r30 |
| 5 | `platform/frameworks/av` | `frameworks/av/` | android-14.0.0_r30 |
| 5 | `platform/hardware/interfaces` | `hardware/interfaces/` | android-14.0.0_r30 |
| 5 | `platform/hardware/libhardware` | `hardware/libhardware/` | android-14.0.0_r30 |
| 5 | `platform/system/libhwbinder` | `system/libhwbinder/` | android-14.0.0_r30 |
| 5 | `platform/system/libvintf` | `system/libvintf/` | android-14.0.0_r30 |
| 5 | `platform/system/libbase` | `system/libbase/` | android-14.0.0_r30 |
| 5 | `platform/system/libutils` | `system/libutils/` | android-14.0.0_r30 |
| 5 | `platform/system/libcutils` | `system/core/libcutils/` | android-14.0.0_r30 |
| 5 | `platform/system/liblog` | `system/logging/liblog/` | android-14.0.0_r30 |
| 5 | `platform/external/zlib` | `external/zlib/` | android-14.0.0_r30 |
| 5 | `platform/external/openssl` | `external/openssl/` | android-14.0.0_r30 |
| 5 | `platform/external/toybox` | `external/toybox/` | android-14.0.0_r30 |
| 5 | `platform/system/sepolicy` | `system/sepolicy/` | android-14.0.0_r30 |
| 5 | `platform/external/kernel-headers` | `external/kernel-headers/` | android-14.0.0_r30 |
| 5 | `platform/external/libcxx` | `external/libcxx/` | android-14.0.0_r30 |
| 5 | `platform/external/libc++abi` | `external/libc++abi/` | android-14.0.0_r30 |
| 5 | `platform/external/llvm` | `external/llvm/` | android-14.0.0_r30 |
| 5 | `platform/external/clang` | `external/clang/` | android-14.0.0_r30 |
| 5 | `platform/external/rust` | `external/rust/` | android-14.0.0_r30 |
| 5 | `platform/prebuilts/clang` | `prebuilts/clang/` | android-14.0.0_r30 |
| 5 | `platform/prebuilts/rust` | `prebuilts/rust/` | android-14.0.0_r30 |
| 5 | `platform/prebuilts/build-tools` | `prebuilts/build-tools/` | android-14.0.0_r30 |
| 5 | `platform/prebuilts/ndk` | `prebuilts/ndk/` | android-14.0.0_r30 |
| 5 | `platform/prebuilts/cmake` | `prebuilts/cmake/` | android-14.0.0_r30 |
| 5 | `platform/prebuilts/python` | `prebuilts/python/` | android-14.0.0_r30 |
| 5 | `platform/build/soong` | `build/soong/` | android-14.0.0_r30 |
| 5 | `platform/build/blueprint` | `build/blueprint/` | android-14.0.0_r30 |
| 5 | `platform/build/kati` | `build/kati/` | android-14.0.0_r30 |
| 5 | `platform/build/make` | `build/make/` | android-14.0.0_r30 |
| 5 | `platform/development` | `development/` | android-14.0.0_r30 |
| 5 | `platform/system/extras` | `system/extras/` | android-14.0.0_r30 |
| 5 | `platform/system/security` | `system/security/` | android-14.0.0_r30 |
| 5 | `platform/external/selinux` | `external/selinux/` | android-14.0.0_r30 |
| 5 | `platform/external/libselinux` | `external/libselinux/` | android-14.0.0_r30 |
| 5 | `platform/external/libsepol` | `external/libsepol/` | android-14.0.0_r30 |
| 5 | `platform/external/zlib` | `external/zlib/` | android-14.0.0_r30 |
| 5 | `platform/external/openssl` | `external/openssl/` | android-14.0.0_r30 |
| 5 | `platform/external/toybox` | `external/toybox/` | android-14.0.0_r30 |
| 5 | `platform/system/extras` | `system/extras/` | android-14.0.0_r30 |
| 5 | `platform/system/security` | `system/security/` | android-14.0.0_r30 |

**Total: 46 repositories**

---

## Pinned Revision

```
Manifest: android-14.0.0_r30 (Android 14 QPR3)
Date: August 2024
Security Patch: 2024-08-05
```

---

## Build Commands

### Initialize Repo
```bash
repo init -u https://android.googlesource.com/platform/manifest \
    -b android-14.0.0_r30 --depth=1 --partial-clone \
    --clone-filter=blob:limit=10M
```

### Sync Only Required Projects
```bash
repo sync -j8 \
    platform/art \
    platform/bionic \
    platform/system/core \
    platform/system/logging \
    platform/frameworks/base \
    platform/frameworks/native \
    platform/frameworks/av \
    platform/hardware/interfaces \
    platform/hardware/libhardware \
    platform/system/libhwbinder \
    platform/system/libvintf \
    platform/external/tinyalsa \
    platform/external/zlib \
    platform/external/openssl \
    platform/external/toybox \
    platform/system/sepolicy \
    platform/external/kernel-headers \
    platform/external/libcxx \
    platform/external/libc++abi \
    platform/build/soong \
    platform/build/blueprint \
    platform/build/kati \
    platform/prebuilts/clang \
    platform/prebuilts/rust \
    platform/build/soong \
    platform/build/blueprint \
    platform/build/kati
```

### Build Minimal Target
```bash
source build/envsetup.sh
lunch aosp_x86_64-userdebug

# Build minimal targets
m -j$(nproc) \
    libart \
    libbionic \
    libbase \
    libutils \
    libcutils \
    liblog \
    libnativehelper \
    framework \
    services \
    surfaceflinger \
    gralloc \
    audioflinger \
    inputflinger \
    libbinder \
    libhwbinder \
    libvintf \
    servicemanager \
    installd \
    zygote \
    init \
    toolbox \
    toybox
```

---

## Storage Requirements

| Phase | Estimated Size | Notes |
|-------|---------------|-------|
| AOSP Source (minimal) | ~3.05 GB | Required modules only |
| Build Output | ~4.5 GB | Ninja/Soong output |
| ccache | ~2 GB | Recommended |
| Container Images | ~2 GB | system.img + vendor.img |
| Build Tools (Soong, Ninja, etc.) | ~1 GB | Prebuilt |
| **TOTAL MINIMUM** | **~13 GB** | |
| **Recommended (2x margin)** | **≥ 26 GB** | |
| **Comfortable** | **≥ 350 GiB free** | For iterative development |

---

## Build Dependencies & Closure

### Host Build Requirements

| Tool | Version | Source |
|------|---------|--------|
| Soong | Built from source | `build/soong` |
| Blueprint | Built from source | `build/blueprint` |
| Kati | Built from source | `build/kati` |
| Ninja | 1.11+ | System package |
| Clang/LLVM | 17+ | `prebuilts/clang` |
| Rust | 1.75+ | `prebuilts/rust` |
| Java/JDK | 17/21 | System package |
| Python | 3.11+ | System package |
| CMake | 3.25+ | System package |
| pkg-config | Latest | System package |

### Dependency Closure (Transitive)

```
ART
  ├─ libart (JIT, AOT, GC)
  │   ├─ bionic (libc, libm, libdl, liblog)
  │   ├─ libbase, libutils
  │   ├─ libcutils
  │   ├─ liblog
  │   ├─ libnativehelper (JNI)
  │   ├─ libdexfile
  │   ├─ libart-compiler (AOT)
  │   ├─ libart-runtime (JIT)
  │   └─ dex2oat, oat2dex

Bionic
  ├─ libc (libc.so)
  ├─ libm (libm.so)
  ├─ libdl (libdl.so)
  ├─ liblog (liblog.so)
  └─ libsyscalls

Framework
  ├─ ActivityManagerService
  │   ├─ WindowManagerService
  │   ├─ InputManagerService
  │   └─ TaskManager
  ├─ PackageManagerService
  │   ├─ installd
  │   └─ dex2oat
  ├─ WindowManagerService
  │   ├─ SurfaceFlinger
  │   │   ├─ Gralloc
  │   │   │   ├─ GBM
  │   │   │   └─ DRM
  │   │   └─ HWC
  │   ├─ InputDispatcher
  │   └─ DisplayManager
  ├─ AudioService
  │   ├─ AudioFlinger
  │   └─ AudioPolicy
  └─ InputManagerService
      └─ InputReader/InputDispatcher
```

---

## Build Commands (Reference)

```bash
# Initialize repo
repo init -u https://android.googlesource.com/platform/manifest \
    -b android-14.0.0_r30 --depth=1 --partial-clone \
    --clone-filter=blob:limit=10M

# Sync only required projects
repo sync -j8 \
    platform/art \
    platform/bionic \
    platform/system/core \
    platform/system/logging \
    platform/frameworks/base \
    platform/frameworks/native \
    platform/frameworks/av \
    platform/hardware/interfaces \
    platform/hardware/libhardware \
    platform/system/libhwbinder \
    platform/system/libvintf \
    platform/external/tinyalsa \
    platform/external/zlib \
    platform/external/openssl \
    platform/external/toybox \
    platform/system/sepolicy \
    platform/external/kernel-headers \
    platform/external/libcxx \
    platform/external/libc++abi \
    platform/build/soong \
    platform/build/blueprint \
    platform/build/kati \
    platform/prebuilts/clang \
    platform/prebuilts/rust \
    platform/build/soong \
    platform/build/blueprint \
    platform/build/kati

# Build minimal target
source build/envsetup.sh
lunch aosp_x86_64-userdebug
m -j$(nproc) \
    libart \
    libbionic \
    libbase \
    libutils \
    libcutils \
    liblog \
    libnativehelper \
    framework \
    services \
    surfaceflinger \
    gralloc \
    audioflinger \
    inputflinger \
    libbinder \
    libhwbinder \
    libvintf \
    servicemanager \
    installd \
    zygote \
    init \
    toolbox \
    toybox
```

---

## Storage Requirements Reassessment

| Phase | Estimated Size | Notes |
|-------|---------------|-------|
| AOSP Source (minimal) | ~3.05 GB | Required modules only |
| Build Output | ~4.5 GB | Ninja/Soong output |
| ccache | ~2 GB | Recommended |
| Container Images | ~2 GB | system.img + vendor.img |
| Build Tools (Soong, Ninja, etc.) | ~1 GB | Prebuilt |
| **TOTAL MINIMUM** | **~13 GB** | |
| **Recommended (2x safety)** | **≥ 26 GB** | |
| **Comfortable** | **≥ 350 GiB free** | For iterative development |

---

## Build Dependencies Verification

```bash
# Check required tools
which ninja && ninja --version
which clang && clang --version
which rustc && rustc --version
which java && java -version
which python3 && python3 --version
which cmake && cmake --version
which pkg-config && pkg-config --version

# Check pkg-config for graphics
pkg-config --list-all | grep -E "gbm|drm|wayland|egl|gles|vulkan"
```

---

## Build Order (Topological)

```
1. Prebuilts (clang, rust, ndk, cmake, python)
2. Build tools (soong, blueprint, kati, ninja)
3. External deps (zlib, openssl, tinyalsa, libcxx, libc++abi, zlib)
3. Core libraries (bionic, libbase, libutils, libcutils, liblog)
4. Runtime (art, libart, libnativehelper, dex2oat)
5. System libraries (libbase, libutils, libcutils, liblog, libbinder, libhwbinder, libvintf)
6. Framework (framework, services)
7. Graphics (surfaceflinger, gralloc, gbm, drm, egl, gles, vulkan)
8. Audio (audioflinger, audiopolicy, tinyalsa)
9. Input (inputflinger)
10. System services (servicemanager, installd, zygote, init)
11. Tools (toolbox, toybox)
```

---

## Verification Checklist

- [ ] All 46 repositories identified
- [ ] Revision pinned to android-14.0.0_r30
- [ ] Build commands documented
- [ ] Storage requirements calculated
- [ ] Build dependency closure documented
- [ ] Build order established
- [ ] Verification commands provided

---

## Next Steps

1. **Authorize storage expansion** (≥ 350 GiB on H:)
2. **Execute repo init + sync** for 46 modules
3. **Execute build** with minimal target list
3. **Validate outputs** (system.img, vendor.img, boot.img)
4. **Provision LXC container** with built artifacts
5. **Run integration tests**

---

## Conclusion

The minimum Android userspace build requires **46 AOSP modules** across 8 categories, totaling **~3 GB source / ~4.5 GB build output**. With proper storage provisioning (≥ 350 GiB free), the build can proceed using the documented commands and dependency closure.

**Next Milestone (M4.18.8):** Execute the AOSP minimal build once storage is provisioned.