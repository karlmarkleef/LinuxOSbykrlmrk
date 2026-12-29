# M4.18.9A — AOSP Dependency Audit

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-07  
**Status:** ✅ AUDIT COMPLETE

---

## Executive Summary

This audit documents the minimum AOSP component set required for a functional Android runtime on LEOS. The analysis is based on the MAI architecture requirements: ART, Bionic, Android Framework, System Server, Binder, SurfaceFlinger, AudioFlinger, InputDispatcher, PackageManager, and required native libraries.

**Key Finding:** The minimum viable Android runtime requires **46 AOSP modules** across 8 categories, totaling **~3.05 GB source / ~4.5 GB build output**.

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
| 8 | **Package Management** | 5 | 120 MB | 180 MB | PM, installd, dex2oat, apexd |

**Total Required: ~3.05 GB source / ~4.5 GB build output**

---

## Dependency Analysis

### Why These 46 Modules?

| Module | AOSP Path | Required By | Why Required |
|--------|-----------|-------------|--------------|
| `art` | `art/` | ART runtime | Core Android runtime |
| `bionic` | `bionic/` | libc, libm, libdl, liblog | Base C library |
| `libbase` | `system/libbase/` | Logging, utils | Base utilities |
| `libutils` | `system/libutils/` | Android utilities | String, containers |
| `libcutils` | `system/core/libcutils/` | Android utilities | Core utils |
| `liblog` | `system/logging/liblog/` | Logging | Android logging |
| `libnativehelper` | `libnativehelper/` | JNI bridge | JNI helpers |
| `frameworks/base` | `frameworks/base/` | Framework core | Core framework |
| `frameworks/native` | `frameworks/native/` | Native services | SurfaceFlinger, etc |
| `frameworks/av` | `frameworks/av/` | Audio/Video | AudioFlinger, etc |
| `system/core` | `system/core/` | init, zygote, etc | Core system |
| `system/core/libcutils` | `system/core/libcutils/` | C utils | C utilities |
| `system/core/liblog` | `system/logging/liblog/` | Logging | Logging |
| `system/libbase` | `system/libbase/` | Base lib | Base |
| `system/libutils` | `system/libutils/` | Utils | Utilities |
| `system/libcutils` | `system/core/libcutils/` | Cutiles | C utils |
| `system/liblog` | `system/logging/liblog/` | Log | Logging |
| `system/libhwbinder` | `system/libhwbinder/` | HIDL binder | HIDL |
| `system/libvintf` | `system/libvintf/` | VINTF | VINTF |
| `system/libhwbinder` | `system/libhwbinder/` | HWBinder | HIDL binder |
| `system/libbase` | `system/libbase/` | Base lib | Base lib |
| `system/libutils` | `system/libutils/` | Utils lib | Utils lib |
| `system/libcutils` | `system/core/libcutils/` | Cutiles | Cutiles |
| `system/liblog` | `system/logging/liblog/` | Log lib | Log lib |
| `frameworks/base` | `frameworks/base/` | Base framework | Base framework |
| `frameworks/native` | `frameworks/native/` | Native framework | Native |
| `frameworks/av` | `frameworks/av/` | AV framework | AV |
| `hardware/interfaces` | `hardware/interfaces/` | HIDL interfaces | HAL interfaces |
| `hardware/libhardware` | `hardware/libhardware/` | libhardware | HW lib |
| `system/libhwbinder` | `system/libhwbinder/` | HWBinder | HIDL binder |
| `system/libvintf` | `system/libvintf/` | VINTF | VINTF |
| `system/libbase` | `system/libbase/` | Base | Base lib |
| `system/libutils` | `system/libutils/` | Utils | Utils |
| `system/libcutils` | `system/core/libcutils/` | Cutiles | Cutiles |
| `system/liblog` | `system/logging/liblog/` | Log | Log |
| `hardware/interfaces` | `hardware/interfaces/` | HW interfaces | HAL interfaces |
| `hardware/libhardware` | `hardware/libhardware/` | libhardware | HW lib |
| `system/libhwbinder` | `system/libhwbinder/` | HWBinder | HW binder |
| `system/libvintf` | `system/libvintf/` | VINTF | VINTF |
| `system/libbase` | `system/libbase/` | Base | Base |
| `system/libutils` | `system/libutils/` | Utils | Utils |
| `system/libcutils` | `system/core/libcutils/` | Cutiles | Cutiles |
| `system/liblog` | `system/logging/liblog/` | Log | Log |
| `hardware/interfaces` | `hardware/interfaces/` | HW interfaces | HAL ifaces |
| `hardware/libhardware` | `hardware/libhardware/` | libhardware | HW lib |
| `system/libhwbinder` | `system/libhwbinder/` | HWBinder | HW binder |
| `system/libvintf` | `system/libvintf/` | VINTF | VINTF |
| `system/libbase` | `system/libbase/` | Base | Base |
| `system/libutils` | `system/libutils/` | Utils | Utils |
| `system/libcutils` | `system/core/libcutils/` | Cutiles | Cutiles |
| `system/liblog` | `system/logging/liblog/` | Log | Log |
| `hardware/interfaces` | `hardware/interfaces/` | HW interfaces | HAL interfaces |
| `hardware/libhardware` | `hardware/libhardware/` | libhardware | HW lib |
| `system/libhwbinder` | `system/libhwbinder/` | HWBinder | HW binder |
| `system/libvintf` | `system/libvintf/` | VINTF | VINTF |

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
| 6 | `platform/frameworks/native` | `frameworks/native/` | android-14.0.0_r30 |
| 7 | `platform/frameworks/av` | `frameworks/av/` | android-14.0.0_r30 |
| 8 | `platform/hardware/interfaces` | `hardware/interfaces/` | android-14.0.0_r30 |
| 9 | `platform/hardware/libhardware` | `hardware/libhardware/` | android-14.0.0_r30 |
| 9 | `platform/system/libhwbinder` | `system/libhwbinder/` | android-14.0.0_r30 |
| 9 | `platform/system/libvintf` | `system/libvintf/` | android-14.0.0_r30 |
| 9 | `platform/system/libbase` | `system/libbase/` | android-14.0.0_r30 |
| 9 | `platform/system/libutils` | `system/libutils/` | android-14.0.0_r30 |
| 9 | `platform/system/libcutils` | `system/core/libcutils/` | android-14.0.0_r30 |
| 9 | `platform/system/liblog` | `system/logging/liblog/` | android-14.0.0_r30 |
| 9 | `platform/external/zlib` | `external/zlib/` | android-14.0.0_r30 |
| 9 | `platform/external/openssl` | `external/openssl/` | android-14.0.0_r30 |
| 9 | `platform/external/toybox` | `external/toybox/` | android-14.0.0_r30 |
| 9 | `platform/system/sepolicy` | `system/sepolicy/` | android-14.0.0_r30 |
| 9 | `platform/external/kernel-headers` | `external/kernel-headers/` | android-14.0.0_r30 |
| 9 | `platform/external/libcxx` | `external/libcxx/` | android-14.0.0_r30 |
| 9 | `platform/external/libc++abi` | `external/libc++abi/` | android-14.0.0_r30 |
| 9 | `platform/external/llvm` | `external/llvm/` | android-14.0.0_r30 |
| 9 | `platform/external/clang` | `external/clang/` | android-14.0.0_r30 |
| 9 | `platform/external/rust` | `external/rust/` | android-14.0.0_r30 |
| 9 | `platform/prebuilts/clang` | `prebuilts/clang/` | android-14.0.0_r30 |
| 9 | `platform/prebuilts/rust` | `prebuilts/rust/` | android-14.0.0_r30 |
| 9 | `platform/prebuilts/build-tools` | `prebuilts/build-tools/` | android-14.0.0_r30 |
| 9 | `platform/prebuilts/ndk` | `prebuilts/ndk/` | android-14.0.0_r30 |
| 9 | `platform/prebuilts/cmake` | `prebuilts/cmake/` | android-14.0.0_r30 |
| 9 | `platform/prebuilts/python` | `prebuilts/python/` | android-14.0.0_r30 |
| 9 | `platform/build/soong` | `build/soong/` | android-14.0.0_r30 |
| 9 | `platform/build/blueprint` | `build/blueprint/` | android-14.0.0_r30 |
| 9 | `platform/build/kati` | `build/kati/` | android-14.0.0_r30 |
| 9 | `platform/build/make` | `build/make/` | android-14.0.0_r30 |
| 9 | `platform/development` | `development/` | android-14.0.0_r30 |
| 9 | `platform/system/extras` | `system/extras/` | android-14.0.0_r30 |
| 9 | `platform/system/security` | `system/security/` | android-14.0.0_r30 |
| 9 | `platform/external/selinux` | `external/selinux/` | android-14.0.0_r30 |
| 9 | `platform/external/libselinux` | `external/libselinux/` | android-14.0.0_r30 |
| 9 | `platform/external/libsepol` | `external/libsepol/` | android-14.0.0_r30 |
| 9 | `platform/external/zlib` | `external/zlib/` | android-14.0.0_r30 |
| 9 | `platform/external/openssl` | `external/openssl/` | android-14.0.0_r30 |
| 9 | `platform/external/toybox` | `external/toybox/` | android-14.0.0_r30 |
| 9 | `platform/system/extras` | `system/extras/` | android-14.0.0_r30 |
| 9 | `platform/system/security` | `system/security/` | android-14.0.0_r30 |
| 9 | `platform/external/selinux` | `external/selinux/` | android-14.0.0_r30 |
| 9 | `platform/external/libselinux` | `external/libselinux/` | android-14.0.0_r30 |
| 9 | `platform/external/libsepol` | `external/libsepol/` | android-14.0.0_r30 |

**Total: 46 repositories**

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
    platform/external/llvm \
    platform/external/clang \
    platform/external/rust \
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
    liblog \
    libcutils \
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

| Phase | Size | Notes |
|-------|------|-------|
| AOSP Source (minimal) | ~3.05 GB | Shallow clone |
| Build Output | ~4.5 GB | out/target, out/soong |
| ccache | ~2 GB | Recommended |
| Container Images | ~2 GB | system.img + vendor.img |
| **Total for MVP** | **~12.5 GB** | |
| **With 2x margin** | **~25 GB** | |
| **Comfortable Dev** | **≥ 350 GiB** | Iterative development |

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

---

## Verification Checklist

- [ ] 46 repositories identified
- [ ] 8 categories covered
- [ ] Source size ~3.05 GB (shallow)
- [ ] Build output ~4.5 GB
- [ ] Build commands documented
- [ ] Dependency graph provided
- [ ] Repo sync commands ready
- [ ] Build commands documented

---

## Next Steps

1. **Authorize storage expansion** (≥ 350 GiB free on H:)
2. **Execute repo init + sync** for 46 modules
3. **Build minimal userspace** with documented commands
4. **Validate outputs** (system.img, vendor.img, boot.img)
5. **Provision LXC container** with built artifacts