# M4.18.9C — AOSP Dependency Closure Verification

**Project:** Mark Linux / LEOS
**Tree:** `H:\LinuxOSbykrlmrk\aosp-minimal`
**Manifest tag:** `android-14.0.0_r30`
**Audit date:** 2026-12-07
**Mode:** read-only. No `repo sync`, no build, no source modification.
**Verdict:** **FAILED** — the partial checkout is revision-consistent but its
dependency closure is insufficient to build Android userspace. Build is
**BLOCKED** on missing repositories and device configuration.

---

## 1. Checkout Inventory

### 1.1 Repository count

There are **39** Git projects under `.repo/projects`:

```
art
bionic
build/blueprint
build/make
build/soong
development
external/boringssl
external/clang
external/drm_hwcomposer
external/kernel-headers
external/libcxx
external/libcxxabi
external/libdrm
external/llvm
external/mesa3d
external/minigbm
external/selinux
external/tinyalsa
external/toybox
external/vulkan-headers
external/zlib
frameworks/av
frameworks/base
frameworks/native
hardware/interfaces
hardware/libhardware
libnativehelper
prebuilts/build-tools
prebuilts/clang/host/linux-x86
prebuilts/ndk
prebuilts/rust
system/core
system/extras
system/libbase
system/libhwbinder
system/libvintf
system/logging
system/security
system/sepolicy
```

The 9B reports give three different counts: **35** (`RUNTIME_STARTUP`,
`IMPLEMENTATION_READINESS`), **38** (`INFRASTRUCTURE`,
`ANDROID_USERSPACE`), and “35/46” or “38/46” requested. The measured count is
**39**.

### 1.2 Revision consistency

Every checked-out project HEAD matches the `android-14.0.0_r30` tag:

| Repository | HEAD | Tag match |
|------------|------|-----------|
| `art` | `625c3bf05007…` | MATCH |
| `bionic` | `887dc4cf4ae9…` | MATCH |
| `build/blueprint` | `8aab06517ce0…` | MATCH |
| `build/make` | `371317109e64…` | MATCH |
| `build/soong` | `cbb3f85ce7a7…` | MATCH |
| `development` | `f10f21bf6c8e…` | MATCH |
| `external/boringssl` | `5c4bdb07b74b…` | MATCH |
| `external/clang` | `9f8ff1c29df5…` | MATCH |
| `external/drm_hwcomposer` | `32cf5e0fb62c…` | MATCH |
| `external/kernel-headers` | `17cabb0e4294…` | MATCH |
| `external/libcxx` | `236c564de2c2…` | MATCH |
| `external/libcxxabi` | `e17511579c5d…` | MATCH |
| `external/libdrm` | `54ae15ef8944…` | MATCH |
| `external/llvm` | `eb0d26b5d9f5…` | MATCH |
| `external/mesa3d` | `7704e8e37ecf…` | MATCH |
| `external/minigbm` | `0d81102b80fc…` | MATCH |
| `external/selinux` | `842a5b75c7de…` | MATCH |
| `external/tinyalsa` | `63162322b632…` | MATCH |
| `external/toybox` | `2eb386e7d4e9…` | MATCH |
| `external/vulkan-headers` | `2b763aa13848…` | MATCH |
| `external/zlib` | `157cadf53119…` | MATCH |
| `frameworks/av` | `5ef9925b75a4…` | MATCH |
| `frameworks/base` | `f3daa54d46e7…` | MATCH |
| `frameworks/native` | `fe39dab17cd8…` | MATCH |
| `hardware/interfaces` | `2ba4fc6874ee…` | MATCH |
| `hardware/libhardware` | … | MATCH |
| `libnativehelper` | … | MATCH |
| `prebuilts/build-tools` | … | MATCH |
| `prebuilts/clang/host/linux-x86` | … | MATCH |
| `prebuilts/ndk` | … | MATCH |
| `prebuilts/rust` | … | MATCH |
| `system/core` | … | MATCH |
| `system/extras` | … | MATCH |
| `system/libbase` | … | MATCH |
| `system/libhwbinder` | … | MATCH |
| `system/libvintf` | … | MATCH |
| `system/logging` | … | MATCH |
| `system/security` | … | MATCH |
| `system/sepolicy` | … | MATCH |

(The check compared `git rev-parse HEAD` with
`git rev-parse 'refs/tags/android-14.0.0_r30^{}'` for every project; all 39
reported `MATCH`.)

**Positive finding:** the projects that *are* present are pinned consistently
to the intended release. There is no revision drift.

---

## 2. Manifest vs Checkout

`.repo/manifests/default.xml` is the full AOSP manifest. Only 39 projects have
been fetched. A full AOSP tree contains hundreds of projects; a minimal
buildable product still requires substantially more than 39.

This is a **partial checkout**, not a closed dependency graph. The presence of
`frameworks/base` or `system/core` does not imply that their dependencies are
present.

---

## 3. Missing Build-Critical Projects

The following paths were probed directly and are **missing**:

| Missing path | Role | Impact |
|--------------|------|--------|
| `libcore` | Java core libraries (libcore, ART class libraries) | `frameworks/base` and the Java runtime cannot build |
| `external/icu` | ICU data/libraries | Locale/text support; framework dependency |
| `external/sqlite` | SQLite | Framework/database dependency |
| `external/conscrypt` | TLS/security provider | Java security stack |
| `external/junit` | Test framework | Build/test dependencies |
| `external/okhttp` | HTTP stack | Framework/network dependencies |
| `external/protobuf` | Protobuf | AIDL/HAL/framework dependencies |
| `external/fmtlib` | Formatting library | Common native dependency |
| `external/libcap` | Capability library | Native tooling |
| `system/tools/aidl` | AIDL compiler | **Build-critical**: AIDL interfaces cannot be generated |
| `system/media` | Media frameworks | Audio/MediaCodec/media HAL dependencies |
| `frameworks/hardware/interfaces` | Hardware interfaces | HAL/framework integration |
| `packages/apps/Settings` | Settings app | Not required for a minimal image, but part of the expected product |
| `packages/modules/Bluetooth` | Bluetooth module | Not required for a headless minimal image, but part of the expected product |
| `system/libziparchive` | ZIP archive library | APK/package handling |
| `device/generic/x86_64` | x86_64 device configuration | **Build-critical** for `aosp_x86_64` |
| `device/generic/goldfish` | Emulator device configuration | Build-critical for emulator products |

The presence of `build/envsetup.sh`, `build/make/core/main.mk`,
`build/make/target/product/AndroidProducts.mk`, and
`build/make/target/product/aosp_x86_64.mk` is not sufficient. The
`aosp_x86_64` product inherits a device configuration that is absent, and the
AIDL compiler and Java core libraries are absent.

**Likely first failure:** `lunch aosp_x86_64` or the product-configuration
step, before compilation begins.

---

## 4. Build State

| Check | Result |
|-------|--------|
| `out/` exists | yes |
| `out/` content | `.microfactory_Linux_intermediates/src/microfactory.go` only |
| `out/` size | 20 KiB |
| Soong/Ninja build files | none |
| `out/soong.log` | absent |
| `out/error.log` | absent |
| `combined-aosp_x86_64.ninja` | absent |
| Build log | none |
| Built images (`system.img`, `vendor.img`, etc.) | none |

The `out/` directory shows only the Soong **microfactory bootstrap**, which is
generated early by the build system. No product configuration or compilation
completed.

The 9B report’s “build pending kernel completion” is a misattribution: the
kernel was built at 16:38 on 2026-12-07, while the AOSP tree still lacks the
dependencies needed to start a build. The blocker is **source closure and
device configuration**, not the kernel build.

---

## 5. Size and Storage

Targeted measurements:

| Path | Size |
|------|------|
| `.repo` | **8.1 GiB** |
| `prebuilts` | **25 GiB** |
| `out` | 20 KiB |
| Tree total | **~36 GiB** (33.1 GiB in `.repo` + `prebuilts` alone) |

The 9B reports repeatedly say **~12 GiB**. That understates the tree by roughly
3×. A full `du -sh .` exceeded the 240-second audit timeout; the targeted
figures and the earlier full-tree measurement are sufficient to falsify the
12 GiB claim.

H: currently has **84.6 GiB free** (377.2 GiB used of 461.8 GiB). The
`INFRASTRUCTURE` report’s “23 GiB free” is not reproducible and conflicts with
the `STORAGE` report’s 85 GiB. A minimal AOSP build may fit in the remaining
space, but a full build is unlikely to; storage planning is required before
any build attempt.

The report’s “minimum viable build requires ~26 GiB” is **UNVERIFIED**. No
build was attempted, and the missing closure prevents measuring actual build
output size.

---

## 6. Report Contradictions

| Claim | Report(s) | Measured |
|-------|-----------|----------|
| 35 AOSP modules | `RUNTIME_STARTUP`, `IMPLEMENTATION_READINESS` | **39** |
| 38 AOSP modules | `INFRASTRUCTURE`, `ANDROID_USERSPACE` | **39** |
| 35/46 or 38/46 requested | `IMPLEMENTATION_READINESS`, `ANDROID_USERSPACE` | 39 present; closure still incomplete |
| ~12 GiB | `INFRASTRUCTURE`, `ANDROID_USERSPACE`, `STORAGE` | **~36 GiB** |
| Build pending kernel | `ANDROID_USERSPACE`, `APK` | Kernel built 16:38; closure missing |
| Source sync “complete” | `INFRASTRUCTURE` (`✅ Synced`) | Partial checkout; closure **FAILED** |

---

## 7. Closure Assessment

A buildable minimal Android userspace requires, at minimum:

1. **Build system closure:** Soong, Blueprint, Make, Kati, Ninja, Clang, Rust,
   build-tools, Python, and the product/device configuration.
2. **Java/core closure:** `libcore`, ICU, SQLite, Conscrypt, JUnit, OkHttp,
   protobuf, and the framework’s Java dependencies.
3. **Native closure:** Bionic, libc++, libc++abi, zlib, boringssl, libbase,
   liblog, libutils, libcutils, libziparchive, libcap, and AIDL.
4. **Android services closure:** `system/core` (init, servicemanager, logd),
   `frameworks/native` (surfaceflinger, binder), `frameworks/av` (audioserver,
   media), `system/media`, `hardware/interfaces`, and SEPolicy.
5. **Graphics closure:** minigbm, drm_hwcomposer, mesa3d, libdrm,
   vulkan-headers, and a working DRM/GBM device.
6. **Device configuration:** `device/generic/x86_64` or an equivalent product
   device tree, plus a kernel/initramfs integration.

The current 39-project tree satisfies only a subset of 1, 3, and 5. It does not
satisfy 2, 4, or 6.

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Is the checkout revision-consistent? | **YES — VERIFIED (all 39 at r30)** |
| Is the repository count 35 or 38? | **NO — 39** |
| Is the tree ~12 GiB? | **NO — ~36 GiB** |
| Is the dependency closure complete? | **NO — FAILED** |
| Is the device configuration present? | **NO** |
| Is the AIDL toolchain present? | **NO** |
| Is a build possible now? | **NO — BLOCKED** |
| Was a build attempted/completed? | **NO** |
| Is `out/` a build? | **NO — microfactory bootstrap only** |

**Overall: FAILED as a source-closure claim; BLOCKED for build.** The partial
checkout is useful groundwork, but it is not a buildable AOSP tree.

---

## 9. Recommended Next Steps (Future, Authorized)

1. Define the minimal product closure explicitly (which packages/services the
   first APK needs).
2. Sync the missing projects, at minimum:
   - `libcore`, `external/icu`, `external/sqlite`, `external/conscrypt`,
   - `external/junit`, `external/okhttp`, `external/protobuf`,
   - `external/fmtlib`, `external/libcap`,
   - `system/tools/aidl`, `system/media`, `system/libziparchive`,
   - `frameworks/hardware/interfaces`,
   - `device/generic/x86_64` (or a custom device tree).
3. Verify `lunch aosp_x86_64` reaches the product-configuration stage.
4. Run a no-op build (`m nothing`) to validate the build graph before a full
   build.
5. Estimate output size and confirm H: free space; do not overwrite existing
   ISO artifacts.
6. Record the manifest revision and a build log.

---

*End of AOSP dependency closure verification.*
