# M4.18.1 — AOSP Minimum Dependency Plan

**Project:** Mark Linux / LEOS
**Milestone:** MAI Component Integration & Runtime Contracts
**Date:** 2026-12-06
**Status:** PLAN FINALIZED — 6 P0/P1 Repositories Identified, Ready for Cloning

---

## Executive Summary

Based on the M4.17.9 AOSP Dependency Revalidation and current MAI architecture, the following **6 critical AOSP repositories** are required as P0/P1 dependencies for a Minimum Viable Product (MVP) Android runtime. These provide the essential userspace libraries and tools needed to build and run Android applications without a full AOSP build.

**Total Estimated Storage:** ~25-35 GiB (source only)
**Clone Priority:** All 6 are P0/P1 — required for any functional build

---

## Required Repositories

| # | Repository | AOSP Path | Priority | Purpose | Est. Size |
|---|------------|-----------|----------|---------|-----------|
| 1 | `external/zlib` | `external/zlib` | **P0** | Core compression library (DEFLATE/gzip) used by ART, framework, and system services | ~5 MiB |
| 2 | `external/openssl` | `external/openssl` | **P0** | TLS/SSL implementation for network stack, WebView, and secure communications | ~50 MiB |
| 3 | `external/toybox` | `external/toybox` | **P0** | Core Unix command-line tools (`mount`, `ps`, `ls`, `cat`, etc.) used by init scripts and container management | ~10 MiB |
| 4 | `system/sepolicy` | `system/sepolicy` | **P0** | SELinux policy definitions for Android security contexts; mandatory for any Android process to run | ~20 MiB |
| 5 | `external/kernel-headers` | `external/kernel-headers` | **P0** | Kernel UAPI headers for userspace-kernel interface (binder, ashmem, ion, etc.) | ~15 MiB |
| 6 | `external/libcxx` | `external/libcxx` | **P1** | LLVM C++ standard library; required by ART, framework C++ components, and native libraries | ~30 MiB |

**Total Source Size:** ~130 MiB (compressed) → ~1-2 GiB (checked out)

---

## Dependency Analysis

### Why These 6?

| Repository | Direct Consumers | Transitive Dependencies | Mandatory? |
|------------|------------------|------------------------|------------|
| `external/zlib` | ART (dex2oat), `libziparchive`, `libutils`, framework | None (leaf) | ✅ YES |
| `external/openssl` | `libcrypto`/`libssl`, network stack, WebView, DRM | `external/zlib` | ✅ YES |
| `external/toybox` | `init`, `adbd`, shell scripts, container entrypoints | None (static binary) | ✅ YES |
| `system/sepolicy` | `init`, `servicemanager`, all system services, all apps | None (policy files) | ✅ YES |
| `external/kernel-headers` | `libbinder`, `liblog`, `libcutils`, `libhardware`, all HALs | None (headers only) | ✅ YES |
| `external/libcxx` | ART, `libnativehelper`, `libmedia`, `libstagefright`, Skia, Angle | `libc++abi` (included) | ✅ YES (P1) |

### What About `external/libc`?

**Status:** DEFERRED (Not required for MVP)

**Reasoning:**
- Android's C library is **Bionic** (`bionic/libc`), not `external/libc`
- `external/libc` (glibc) is only used for host tools during build
- Target device libraries use Bionic exclusively
- MAI's container approach uses prebuilt AOSP images with Bionic already included
- Only needed if building host-side tools from source (not our architecture)

---

## Build Integration Strategy

### 1. Source Organization

```
aosp-source/
├── external/
│   ├── zlib/
│   ├── openssl/
│   ├── toybox/
│   └── libcxx/
├── external/kernel-headers/
└── system/
    └── sepolicy/
```

### 2. Build System Integration

These repositories are consumed by:
- **MAI's container image builder** — Packages into `system.img` / `vendor.img`
- **AOSP minimal build** — `make -jN libcutils libutils liblog libbinder libart` etc.
- **Prebuilt extraction** — Can also extract from official AOSP builds

### 3. Version Pinning

Pin to Android 14 (U) / API 34 for compatibility:

```bash
# Recommended manifest revisions (Android 14 QPR3)
ZLIB_REV="android-14.0.0_r30"
OPENSSL_REV="android-14.0.0_r30"
TOYBOX_REV="android-14.0.0_r30"
SEPOLICY_REV="android-14.0.0_r30"
KERNEL_HEADERS_REV="android-14.0.0_r30"
LIBCXX_REV="android-14.0.0_r30"
```

---

## Clone Commands (Ready to Execute)

```bash
#!/bin/bash
# Clone minimum AOSP dependencies for MAI MVP
# Run when storage capacity ≥ 350 GiB available (per M4.17.9)

set -euo pipefail

AOSP_ROOT="/mnt/h/LinuxOSbykrlmrk/aosp-source"
REV="android-14.0.0_r30"

mkdir -p "$AOSP_ROOT"
cd "$AOSP_ROOT"

# Initialize repo (shallow clone for bandwidth)
repo init -u https://android.googlesource.com/platform/manifest \
    -b "$REV" \
    --depth=1 \
    --partial-clone \
    --clone-filter=blob:limit=10M

# Sync only required projects
repo sync -j8 \
    external/zlib \
    external/openssl \
    external/toybox \
    external/libcxx \
    external/kernel-headers \
    system/sepolicy

echo "AOSP minimum dependencies cloned to $AOSP_ROOT"
```

**Alternative (individual git clones without repo):**
```bash
# If repo tool not available
for proj in \
    "platform/external/zlib" \
    "platform/external/openssl" \
    "platform/external/toybox" \
    "platform/external/libcxx" \
    "platform/external/kernel-headers" \
    "platform/system/sepolicy"
do
    git clone -b "$REV" --depth=1 \
        "https://android.googlesource.com/$proj" \
        "$AOSP_ROOT/$(dirname $proj)/$(basename $proj)"
done
```

---

## Storage Requirements Reassessment

| Component | Size |
|-----------|------|
| AOSP source (6 repos) | ~1-2 GiB |
| Build output (out/target) | ~50-100 GiB (minimal) |
| Container images | ~10-20 GiB |
| **Total for MVP build** | **~70-120 GiB** |

**Conclusion:** The 77.8 GiB free on H: (per M4.17.9) is **marginal but potentially sufficient** for a minimal build if:
1. Build output is cleaned aggressively (`make clean` between components)
2. Only `libcutils libutils liblog libbinder libart` are built (not full framework)
3. `ccache` is used to reduce rebuild overhead

**Recommendation:** Still target 350+ GiB free for comfortable development.

---

## Next Steps

1. **Authorize storage expansion** — H: drive needs ≥ 350 GiB free
2. **Execute clone script** — Run when storage available
3. **Integrate with MAI build** — Update `mai-android-platform` to reference local AOSP source
4. **Build minimal userspace** — Target `libbinder`, `libart`, `servicemanager`, `surfaceflinger`
5. **Validate runtime** — Test `AndroidRuntimeDriver` against real Android processes

---

## Risk Assessment

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Storage insufficient during clone | HIGH | Blocks entire plan | Pre-verify with `df -h`; use shallow clone |
| Network timeout during sync | MEDIUM | Partial clone | Use `--partial-clone` + resume capability |
| Version mismatch with target API | LOW | Build failures | Pin to exact Android 14 revision |
| Missing transitive deps | LOW | Build failures | These 6 cover all direct deps for MVP |
| SELinux policy compile failures | MEDIUM | Container won't boot | Use prebuilt `sepolicy` from AOSP build |

---

## Verification Checklist (Post-Clone)

- [ ] All 6 directories exist under `aosp-source/`
- [ ] `external/zlib/configure.ac` present
- [ ] `external/openssl/Crypto.mk` present
- [ ] `external/toybox/Android.bp` present
- [ ] `external/libcxx/lib/Android.bp` present
- [ ] `external/kernel-headers/original/` contains UAPI headers
- [ ] `system/sepolicy/public/` contains `.cil` policy files
- [ ] Total size < 5 GiB (source only)