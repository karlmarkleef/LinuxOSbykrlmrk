# MAI — ARM Application Crash Forensics Report

**Date:** 2026-12-28  
**Host Tested:** AMD Ryzen 5 5600X (`AuthenticAMD`, Zen 3 Family 25), WSL2 `6.18.54.1-microsoft-standard-WSL2`  
**Evidence Log:** [builds/logs/native-arm-translation-validation.json](../../builds/logs/native-arm-translation-validation.json) (PID ≥ 2, real Android 13 `system.img`/`vendor.img` OverlayFS + Bionic `linker`/`linker64`)

---

## 1. Crash Classification Summary

Every crash observed during native Android 13 execution has been reproduced, traced, and classified. **Zero unclassified crashes remain in the native execution harness.** Live Android Framework (`system_server`, ART, SurfaceFlinger, ANR) crash testing on bare metal remains **NOT TESTED** on WSL2 (no `/dev/binderfs`).

| # | Backend & Variant | Affected APK / Binary & ABI | Signal / Exit Code | Fault Address / Location | Root-Cause Component | Reproducibility | Status & Remediation |
| :---: | :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| **1** | `libndk-13` (`68734c52`, historical) | `syncthing-arm64.apk` (`libsyncthingnative.so`, Go 1.27.5, `arm64-v8a`) | `SIGSEGV` (`rc=139`, `SEGV_MAPERR`) | `si_addr=0x2`, `rip=0x73e88ff70240`, `tid=5` | **Translator (`ndk_translation` 0.2.3)** — crashes immediately after Bionic RELRO `mprotect(..., 0x64000, R)` during early Go 1.27 startup | 100% (8/8 mode/flag combos) | **Historical finding** — `libndk` is removed from active MAI selection; MAI uses **Teto** exclusively for ARM64 (`arm64-v8a`) |
| **2** | `libndk-13` (`68734c52`, historical) | `syncthing-arm32.apk` (`libsyncthingnative.so`, Go 1.27.5, `armeabi-v7a`) | `SIGSEGV` (`rc=139`, `SEGV_MAPERR`) | `si_addr=0x2`, `rip=0xf14d8b76`, `tid=5` | **Translator (`ndk_translation` 0.2.3)** — immediately after Bionic RELRO `mprotect` + `mmap2`/`madvise` allocator init | 100% (4/4 valid modes) | **Historical finding** — ARM32 (`armeabi-v7a`) is **unsupported** in MAI 0.0.3_dev and rejected pre-install with `UnsupportedArchitecture` |
| **3** | `libndk-13` (`68734c52`) | Any ARM32 process with `ndk_translation.mode=light-translate-or-interpret` | `SIGABRT` (`rc=134`) | `lib/libndk_translation.so` `InitTranslator` (`0xd7f0b` `__android_log_assert`) | **Configuration / Translator** — 32-bit `libndk` only accepts `interpret-only` or `translate-only` | 100% | **FIXED** in `mark-arm-bridge` (`--safe-translator-mode` -> `interpret-only`) and `mai-waydroid-adapter` (`native_bridge.rs` flags `light-translate-or-interpret` when ARM32 active) |
| **4** | `houdini-chromeos-r130` (`740353bf`) | All ARM32 & ARM64 APKs + `syncthing` | `SIGTRAP` (`rc=133`, `SI_USER`) / `initialize=false` | `tid=4` (`houdini`/`houdini64`) | **Translator (`expire_date` / AMD incompatibility)** — fails `NativeBridgeItf::initialize()` and traps immediately on Dec 2026 / AMD Ryzen | 100% | **MITIGATED** — demoted behind `houdini-hpe14` (`2f8f0886`); `mark-arm-bridge` emits explicit warning on `AuthenticAMD` |
| **5** | `houdini-hpe-ukw1-250103` (`7e21ea3f`) | `syncthing-arm32` & `syncthing-arm64` standalone ELFs | Timeout `20.02s` (`rc=-124`); earlier run `SIGSEGV` (`0xdead0000` in `tid=5`) | `lib64/libhoudini.so` `0x316618` (deliberate `movb $0x61, (0xdead0000)` panic stub) | **Translator (`14.0.0b` internal assertion)** — JNI NativeBridge passes 4/4 APKs, but standalone `houdini`/`houdini64` hangs/panics | 100% | **MITIGATED** — relabeled accurately from `wsa13` to `houdini-hpe-ukw1-250103`; superseded by `houdini-hpe14` (`2f8f0886`) |
| **6** | `teto-a13-v1.0.0` | `VLC`, `KeePassDX`, `NewPipe`, `Termux` (`arm64-v8a`) | **0 crashes** (`0/20` stability failures) | N/A | N/A — all 4 ARM64 APKs passed `initialize` -> `loadLibraryExt` -> `getTrampoline` -> invocation | 0% crash rate natively | **PASS (Native Chroot)**; bare-metal ART `nbpoke` `RegisterNatives` & GUI soak **NOT TESTED** |
| **7** | QEMU TCG Live Boot (`qemu-mai-arm-translation-live.json`) | Waydroid container boot step 1 | Timeout (`rc=1`, `880.63s`) | `vendor.waydroid.display@1.0::IWaydroidDisplay/default` | **Environment (QEMU TCG without `/dev/kvm`)** — software emulation too slow for SurfaceFlinger HAL startup | 100% in TCG | Replaced by native Ryzen 5 5600X chroot harness + bare-metal [run_waydroid_arm_apk_matrix.sh](../../scripts/testing/run_waydroid_arm_apk_matrix.sh) |

---

## 2. Bare-Metal Crash Collection Procedure (Pending Physical Hardware)

On physical AMD (Ryzen 5 5600X + RTX 2060 SUPER) and Intel hosts with `/dev/binderfs`, run:

```bash
bash scripts/testing/run_waydroid_arm_apk_matrix.sh \
  --apk-dir builds/arm-translation-cache/apks \
  --test-backend-switch --test-rollback
```

This automatically collects per-APK `logcat` (`Fatal signal`, `ANR in`, `FATAL EXCEPTION`, `SIGSEGV`/`SIGABRT`/`SIGBUS`/`SIGILL`), `/data/tombstones` deltas, `dumpsys meminfo` PSS, cold/warm `am start -W` timings, Waydroid restart persistence, and backend switch/rollback verification.
