# MAI — ARM64 Compatibility Matrix (Teto Default)

**Date:** 2026-12-28  
**Default ARM64 Backend:** `teto` (`teto-a13-v1.0.0`, Apache-2.0, `libberberis_arm64.so`)  
**Host Tested:** AMD Ryzen 5 5600X (`AuthenticAMD`) | **Physical Intel:** `NOT TESTED`

---

## 1. Per-APK ARM64 Compatibility Matrix

| APK & Version | SHA-256 (Prefix) | Native ARM64 Libraries (`DT_NEEDED`) | Teto v1.0.0 (Native A13 Chroot) | Houdini HPE-14 (Native A13 Chroot) | libndk-13 `interpret-only` (Native A13 Chroot) | Bare-Metal Waydroid Framework (`pm install` / ART / GUI) |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: |
| **`VLC-Android-3.7.1-arm64-v8a.apk`** (48.0 MB) | `bea9ea0c...` | `libc++_shared.so`, `libvlc.so` (42.8 MB), `libmla.so` (-> `libvlc.so`), `libvlcjni.so` (-> `libvlc.so`) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`, `49.71 ms` cold) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`, `211.93 ms` cold) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`, `169.94 ms` cold) | **NOT TESTED** |
| **`keepassdx.apk`** (16.4 MB) | `a02ebf4d...` | `libaes.so`, `libargon2.so` (`Java_*_nInit`, `nTransformKey`) | **PASS** (`trampoline_ok=True`) | **PASS** (`trampoline_ok=True`) | **PASS** (`trampoline_ok=True`) | **NOT TESTED** |
| **`newpipe.apk`** (17.0 MB) | `0ab2b9b5...` | `libsqliteJni.so`, `libandroidx.graphics.path.so` (`JNI_OnLoad`) | **PASS** (`trampoline_ok=True`) | **PASS** (`trampoline_ok=True`) | **PASS** (`trampoline_ok=True`) | **NOT TESTED** |
| **`termux-arm64.apk`** (35.1 MB) | `72fdb596...` | `libtermux.so`, `libtermux-bootstrap.so` (29.4 MB) | **PARTIAL** (`libtermux.so` JNI PASS; subprocesses need `binfmt_misc` unavailable in Teto) | **PASS** (`libtermux.so` JNI PASS; `binfmt_misc` present) | **PASS** (`libtermux.so` JNI PASS; `binfmt_misc` present) | **NOT TESTED** |
| **`syncthing-arm64.apk`** (19.3 MB) | `8eebab61...` | `libsyncthingnative.so` (36.8 MB Go 1.27.5 PIE), `libandroidx.graphics.path.so` | **UNSUPPORTED** (no `binfmt_misc` runner by design) | **PASS** (`syncthing v2.2.0 go1.27.5 android-arm64`, `20/20`) | **FAIL** (`SIGSEGV fault addr 0x2` across 8/8 modes/flags) | **NOT TESTED** |
| **`VLC-Android-3.7.1-x86_64.apk`** *(native control)* | `4646633e...` | `libc++_shared.so`, `libvlc.so`, `libmla.so`, `libvlcjni.so` | **PASS** (Native `x86_64` bypasses bridge; `"3.0.23 Vetinari"`, `gfab441fd79`) | **PASS** | **PASS** | **NOT TESTED** |

---

## 2. Host CPU Compatibility Matrix (AMD vs. Intel)

| Host Platform | Mandatory ISA (`ssse3`, `sse4_1`, `sse4_2`, `popcnt`) | Teto ARM64 Status | Notes |
| :--- | :---: | :---: | :--- |
| **AMD Ryzen 5 5600X** (`AuthenticAMD`, Zen 3 Family 25) | **PASS** (all present + `avx2`, `bmi2`, `fma`, `sha_ni`) | **PASS (Native A13 Chroot)** | Fast hardware BMI2 enabled (`family >= 25`). Bare-metal Waydroid GUI pending physical boot. |
| **Physical Intel `x86_64`** (`GenuineIntel`) | Checked dynamically at runtime | **NOT TESTED** | Teto is vendor-agnostic Apache-2.0 (`x86_64` + `sse4_1`); physical Intel validation pending Intel hardware. |
| **Legacy `x86_64` lacking `sse4_1`/`popcnt`** | **FAIL** (rejected fail-closed) | **BLOCKED (Safe Fail-Closed)** | `mark-arm-bridge verify` & `HostCpuInfo::recommended_arm64_backend()` fail closed (`None`) to prevent `SIGILL`. |
