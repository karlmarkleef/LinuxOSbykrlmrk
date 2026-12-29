# MAI — Teto ARM64-First Performance & Runtime Integration Report

**Date:** 2026-12-28  
**Project:** Mark Linux `0.0.3_dev` (`BUILD_ID=021226_11911`) — MAI (Mark Android Integration)  
**Primary Strategy:** **Teto (`libberberis_arm64.so` v1.0.0, Apache-2.0) as the sole active ARM64 Native Bridge on Android 13**; ARM32 (`armeabi-v7a`) is **unsupported** (detected pre-install and rejected cleanly; no active fallback); `x86_64` strictly native.

---

## 1. Architecture Before vs. After

| Dimension | Before | After (Teto ARM64-First) |
| :--- | :--- | :--- |
| **Default Android 13 Backend (`--backend auto`)** | `libndk` on AMD (`amd_host_prefers_libndk`), `libhoudini` on Intel (`intel_host_prefers_libhoudini`) — both proprietary | **`teto`** (`teto_only_arm64_policy`) on both Intel and AMD `x86_64` hosts; zero proprietary fallback recommendations |
| **ARM32 Policy** | Coupled into primary backend selection | **Unsupported** (`recommend_arm32_fallback()` returns `(None, "arm32_unsupported_policy")`; `HostCpuInfo::recommended_arm32_fallback()` returns `NativeBridgeKind::None`); ARM32-only APKs rejected pre-install with `UnsupportedArchitecture` |
| **x86_64 Native Path** | `x86_64` first in `abilist` | Preserved unchanged (`ro.product.cpu.abilist=x86_64,arm64-v8a,x86`), verified zero regression even after missing/corrupt bridge probes |
| **Mandatory Host ISA Gating** | `ssse3`, `sse4_2`, `popcnt` | `ssse3`, `sse4_1`, `sse4_2`, `popcnt` (plus `movbe` for 32-bit `libndk`); AMD Zen 3+ (`family >= 25`) fast BMI2 detection for Teto |
| **Property & Broker Parity** | `ro.berberis.flags` & `ro.odm.product.cpu.abilist*` missing from broker/Rust | Synchronized across `mark-arm-bridge`, `mark-waydroid-brokerd`, `broker.rs`, and `native_bridge.rs` |
| **Mutual Exclusion & Rollback** | Silent backend replacement; stale `binfmt_misc` entries | Explicit `--replace` / `switch-backend`, kernel `binfmt_misc` unregistration (`-1`), pre-commit staging ELF/linker/binfmt validation, atomic backup swap & `rollback --restart` |

---

## 2. Files Modified

- [os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge](../../os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge) — `recommend_backends_with_reason()` selects `teto` exclusively (`teto_only_arm64_policy`) on Android 13; `recommend_arm32_fallback()` returns `(None, "arm32_unsupported_policy")`; defaults for `install_from_zip` and `eval_backend` are `teto`; includes `rollback --restart`, offline `detect_android_version()`, `binfmt_misc` unregistration, pre-commit staging validation, and `O_NOFOLLOW` ZIP staging.
- [android/mai-waydroid-adapter/src/native_bridge.rs](../../android/mai-waydroid-adapter/src/native_bridge.rs) — Added `HostCpuInfo::has_mandatory_bridge_isa()`, `recommended_arm64_backend()` (`Teto` on Android 13 only), `recommended_arm32_fallback()` (`NativeBridgeKind::None`), strict `Teto` `arm64_ready()` validation (`ro.berberis.flags` containing `android-mmap-noreserve` and absence of `armeabi-v7a`), and `probe_overlay_bridge()` integration.
- [android/mai-waydroid-adapter/src/broker.rs](../../android/mai-waydroid-adapter/src/broker.rs) & [os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd](../../os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd) — Allowlisted `ro.berberis.flags` and `ro.odm.product.cpu.abilist*`.
- [android/mai-core/src/lib.rs](../../android/mai-core/src/lib.rs), [metadata.rs](../../android/mai-core/src/metadata.rs), [app_registry.rs](../../android/mai-core/src/app_registry.rs), [android/mai-package-manager/src/transaction.rs](../../android/mai-package-manager/src/transaction.rs), [waydroid_backend.rs](../../android/mai-package-manager/src/waydroid_backend.rs) — Independent `supports_native_arm32` & `supports_native_x86` metadata tracking.
- [tests/test_mark_arm_bridge.py](../../tests/test_mark_arm_bridge.py) — Added Teto ARM64-first default & independent ARM32 fallback tests, `rollback --restart` tests, ISA/licensing tests.

---

## 3. Teto Runtime Internals & Configuration Verified

- **Bridge Library:** `/system/lib64/libberberis_arm64.so` (`nbpoke` shim, `15,712` B) loading `/system/lib64/libberberis_arm64_real.so` (Teto/Berberis 16.0.0, `2,708,480` B), `libberberis_exec_region.so`, `libcxx.so`, `libvk2.so` (16 Vulkan 1.4 stubs), 21 host proxy libraries, 43 AArch64 guest libraries, and patched A13 `bin/arm64/linker64` + `app_process64`.
- **Mandatory Properties (`TETO_PROPS`):**
  - `ro.dalvik.vm.native.bridge=libberberis_arm64.so`
  - `ro.berberis.flags=android-mmap-noreserve`
  - `ro.enable.native.bridge.exec=0`, `ro.enable.native.bridge.exec64=0` (no `binfmt_misc` runner)
  - `ro.dalvik.vm.isa.arm64=x86_64`
  - `ro.{,system.,vendor.,odm.}product.cpu.abilist=x86_64,arm64-v8a,x86` (`abilist32=x86`, `abilist64=x86_64,arm64-v8a`)
- **Supported Berberis Runtime Knobs (binary-verified in `libberberis_arm64_real.so`):** `ro.berberis.flags` / `BERBERIS_FLAGS` (`android-mmap-noreserve`, `disable-heavy-opts`, `disable-adjacent-regions-translation`, `disable-intrinsic-inlining`, `disable-ir-check`), `berberis.mode` / `BERBERIS_MODE`, `berberis.gearup_min_insns`, `berberis.profiling`, `berberis.tracing`. No Teto binary was modified.

---

## 4. Verification Status Matrix (Honest Classification)

| Area | Status | Evidence / Boundary |
| :--- | :---: | :--- |
| **Teto ARM64 Default Policy (`mark-arm-bridge` + Rust)** | **PASS** | `test_mark_arm_bridge.py` (`30/30`), `mai-waydroid-adapter` (`66/66`), full `android/` `cargo clippy --workspace --all-targets -- -D warnings` PASS (0 warnings) |
| **Teto ARM64 NativeBridge Execution (AMD Ryzen 5 5600X)** | **PASS** | 4/4 ARM64 APKs (`VLC-Android-3.7.1` 42.8 MB `"3.0.23 Vetinari"` `gb0e7b54f24`, `KeePassDX`, `NewPipe`, `Termux`), `49.71 ms` cold load, `20/20` stability |
| **x86_64 Native Non-Regression** | **PASS** | `VLC-Android-3.7.1-x86_64.apk` (`gfab441fd79`) passed baseline and post-missing/corrupt bridge probes |
| **ARM32 Policy (`armeabi-v7a`)** | **UNSUPPORTED (Policy Enforced)** | Active ARM32 fallback removed (`None`); ARM32-only APKs rejected pre-install with `UnsupportedArchitecture` (historical chroot research archived in `MAI_ARM32_FALLBACK_REPORT.md`) |
| **Android Framework (`pm install`, ART `nbpoke` `RegisterNatives`, SurfaceFlinger, 30-min GUI soak)** | **NOT TESTED** | WSL2 kernel lacks `/dev/binderfs` & `/dev/kvm`; execute [run_waydroid_arm_apk_matrix.sh](../../scripts/testing/run_waydroid_arm_apk_matrix.sh) on bare metal |
| **GPU (EGL / OpenGL ES / Vulkan `libvk2.so` live rendering)** | **NOT TESTED** | Static `DT_NEEDED` resolution (`libEGL.so`/`libGLESv2.so`) verified in chroot; live RTX 2060 SUPER GPU rendering pending bare-metal Waydroid |
| **Physical Intel (`GenuineIntel`) CPU** | **NOT TESTED** | Host is `AuthenticAMD` Ryzen 5 5600X; Intel ISA/CPUID policy unit-tested only (`physical_intel_tested=false`) |
| **License & Preservation** | **PASS** | Zero proprietary blobs in Git/ISO; fail-closed ISO anti-leak guards active; partition-fix ISO untouched |
