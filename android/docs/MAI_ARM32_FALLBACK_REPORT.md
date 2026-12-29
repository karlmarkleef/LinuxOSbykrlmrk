# MAI — ARM32 Historical Research & Unsupported Policy Report

> **HISTORICAL / UNSUPPORTED POLICY NOTICE (2026-12-28):** Under MAI's strict **Teto-only ARM64 architecture**, ARM32 (`armeabi-v7a`, `armeabi`) is **UNSUPPORTED** and all active ARM32 fallback recommendations (`libhoudini`, `libndk`) have been removed from `mark-arm-bridge` (`recommend_arm32_fallback() -> None`) and Rust `mai-waydroid-adapter` (`recommended_arm32_fallback() -> NativeBridgeKind::None`). ARM32-only APKs are detected pre-install and rejected cleanly with `PackageManagerError::UnsupportedArchitecture`. The native execution matrix below is preserved strictly as historical research evidence.

**Date:** 2026-12-28  
**Policy:** `x86_64` = native | `arm64-v8a` = **Teto (sole active Native Bridge)** | `armeabi-v7a` = **unsupported**.

---

## 1. Isolation & Mutual Exclusion Guarantees (VERIFIED)

- **Zero ARM32 routing to Teto:** Under Teto (`TETO_PROPS`), `ro.product.cpu.abilist32=x86`, `ro.enable.native.bridge.exec=0`, `ro.enable.native.bridge.exec64=0`, and `arm32_ready=false` in both `mark-arm-bridge` and Rust `mai-waydroid-adapter` (`NativeBridgeStatus::arm32_ready()`). `WaydroidPackageBackend::verify_runtime_abi_compat()` refuses ARM32-only APKs cleanly with `PackageManagerError::UnsupportedArchitecture` under the strict Teto-only ARM64 policy.
- **No competing bridges simultaneously:** `mark-arm-bridge` keeps read-only detection, `uninstall`, and `rollback` for pre-existing user overlays, purges legacy backend files cleanly, and unregisters stale kernel `/proc/sys/fs/binfmt_misc/{arm_exe,arm_dyn,arm64_exe,arm64_dyn}` handlers (`-1`).
- **Unsupported ARM32 policy API:** `recommend_arm32_fallback()` (`mark-arm-bridge`) returns `(None, "arm32_unsupported_policy")` and `HostCpuInfo::recommended_arm32_fallback()` (`native_bridge.rs`) returns `NativeBridgeKind::None`. Proprietary `libhoudini`/`libndk` fallback recommendations have been removed from active paths.

---

## 2. ARM32 Native Execution Matrix (AMD Ryzen 5 5600X, Android 13 OverlayFS, PID ≥ 2)

| APK (`armeabi-v7a`) | `houdini-hpe14` (`2f8f0886`) | `libndk-13` (`interpret-only`) | `houdini-ukw1` (`7e21ea3f`) | `houdini-r130` (`740353bf`) | `teto-a13-v1.0.0` | Bare-Metal Waydroid |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **`VLC-Android-3.7.1-armeabi-v7a.apk`** (38.4 MB, 4 libs) | **PASS** (`"3.0.23 Vetinari"`, `g281f05e7d5`, `316.94 ms` cold) | **PASS** (`"3.0.23 Vetinari"`, `g281f05e7d5`, `1,409.86 ms` cold) | **PASS** | **FAIL** (`initialize=false`) | N/A (ARM64-only) | **NOT TESTED** |
| **`keepassdx.apk`** (`libaes.so`, `libargon2.so`) | **PASS** | **PASS** | **PASS** | **FAIL** | N/A | **NOT TESTED** |
| **`newpipe.apk`** (`libsqliteJni.so`) | **PASS** | **PASS** | **PASS** | **FAIL** | N/A | **NOT TESTED** |
| **`termux-arm32.apk`** (`libtermux.so`) | **PASS** | **PASS** | **PASS** | **FAIL** | N/A | **NOT TESTED** |
| **`syncthing-arm32.apk`** (35.6 MB Go 1.27.5 PIE) | **PASS** (`syncthing v2.2.0 go1.27.5 android-arm`) | **FAIL** (`SIGSEGV fault addr 0x2`) | **FAIL** (20.02s timeout) | **FAIL** (`SIGTRAP rc=133`) | N/A | **NOT TESTED** |

---

## 3. Switching & Rollback Verification

Verified in `tests/test_mark_arm_bridge.py` (`29/29` PASS) and `builds/logs/native-arm-translation-validation.json` (`lifecycle`):
- `install` without `--replace` over active `teto` -> refused (`rc=1`).
- `switch-backend` `teto` -> `libhoudini` -> `verify` (`rc=0`, `leftover_check`: `teto_present=False`, `libhoudini_present=True`).
- `rollback --yes --restart` -> restores `teto` (`rc=0`), clears stale `installed_variant`, unregisters `binfmt_misc`.
- `uninstall --yes` -> restores native `x86_64,x86` (`backend=none`, `active_backends=[]`).
