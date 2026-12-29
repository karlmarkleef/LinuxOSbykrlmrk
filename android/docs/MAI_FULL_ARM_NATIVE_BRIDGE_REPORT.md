# Mark Linux / MAI — Full ARM32 & ARM64 Native Bridge Integration Report (Intel & AMD)

**Date:** 2026-12-26  
**Project:** Mark Linux (`0.0.3_dev`, `BUILD_ID=021226_11911`) — MAI (Mark Android Integration)  
**Target Guest OS:** Waydroid LineageOS 20 (Android 13 / API 33, `waydroid/lineage_waydroid_x86_64/waydroid_x86_64:13/TQ3A.230901.001/aleasto10221306:userdebug/test-keys`)  
**Verification Evidence:** [native-arm-translation-validation.json](../../builds/logs/native-arm-translation-validation.json), [MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json](./MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json), [test_mark_arm_bridge.py](../../tests/test_mark_arm_bridge.py), [run_waydroid_arm_apk_matrix.sh](../../scripts/testing/run_waydroid_arm_apk_matrix.sh)

---

## Executive Summary & Verification Epistemology

This report documents the end-to-end research, acquisition, hardening, Android 13 Native Bridge integration, native x86_64 execution, crash forensics, performance benchmarking, and security/licensing audit of ARM32 (`armeabi-v7a`, `armeabi`) and ARM64 (`arm64-v8a`) compatibility for MAI.

Every claim below is strictly separated into three evidence classes:

1. **VERIFIED (Native AMD Ryzen 5 5600X + Real Android 13 OverlayFS Chroot, PID ≥ 2):** Direct Bionic `linker`/`linker64` execution of real APK-extracted ARM32, ARM64, and native `x86_64` libraries through initialized `NativeBridgeItf` namespaces, standalone ELF `binfmt` runners, Go 1.27 crash forensics via `ptrace`, host CPU ISA disassembly, unit tests, and offline Rust workspace tests.
2. **PARTIALLY VERIFIED:** Static ELF/dependency/property/SELinux analysis and simulated multi-CPU/corrupt-payload/rollback lifecycle tests via `mark-arm-bridge`.
3. **PENDING PHYSICAL HARDWARE / UNVERIFIED HERE:** Full booted Android Framework (`system_server`, ART `zygote`/`zygote64`, `/dev/binderfs`, SurfaceFlinger, Wayland/Hyprland GUI launch, `pm install`, interactive UI input) and **all physical Intel (`GenuineIntel`) CPU execution** — because this WSL2 development host runs on `AuthenticAMD` Ryzen 5 5600X without `/dev/binderfs` or `/dev/kvm`.

**Bottom Line:**
- **`libhoudini` HPE-14 (`2f8f0886`)** was the only tested backend that passed **100%** of both real ARM32/ARM64 APK NativeBridge JNI execution (`VLC-Android-3.7.1` 4-library chain, `KeePassDX`, `NewPipe`, `Termux`) **and** standalone Go 1.27 PIE execution (`syncthing v2.2.0` ARM32 + ARM64) on AMD Ryzen 5 5600X — though it is proprietary Intel software (cannot ship in public ISOs) and carries `ibt_get_expire_date` time-bomb risk.
- **`libndk` (`68734c52`, `ndk_translation` 0.2.3)** passed **100%** of ARM32 and ARM64 NativeBridge APK JNI execution (when configured with `ndk_translation.mode=interpret-only`), but standalone Go 1.27 `libsyncthingnative.so` crashes in both ARM32 and ARM64 (`SIGSEGV`, `fault addr 0x2`), its ARM32 library calls `__android_log_assert` (`SIGABRT`) on `light-translate-or-interpret`, and its `ARM_TO_AMD_DBT_LICENSE.txt` restricts redistribution and non-AMD CPUs.
- **`Teto` (`teto-a13-v1.0.0`, Apache-2.0 Berberis 16.0.0 + `nbpoke`)** executed real **ARM64** multi-library APKs (`VLC-Android-3.7.1` 42.8 MB, `KeePassDX`, `NewPipe`, `Termux`) natively with the fastest cold NativeBridge load (`49.71 ms`), is vendor-agnostic FOSS, and requires `ro.berberis.flags=android-mmap-noreserve` — but is **ARM64-only**, ships **no `binfmt_misc` runner** (`exec=0`, `exec64=0`), and relies on fragile `linker64` TLS byte patches and `libart.so` `RegisterNatives` hooking (`nbpoke`) whose full ART boot behavior remains pending bare-metal testing.

---

## 1. Translator Research Report

| Backend Variant | Upstream Source & Publisher | Version / Build Fingerprint | Android Compat | Host ISA Support | ARM32 / ARM64 | License & Redistribution | Key Findings & Limitations |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`libndk-13`** | `supremegamers/vendor_google_proprietary_ndk_translation-prebuilt` @ `68734c52...` (Google ChromeOS extraction) | `0.2.3` (`zork_cheets:13/R125-15853.53.0/11865392`) | Android 13 (API 33) | `x86_64` (SSE3..SSE4.2, POPCNT, plus **`MOVBE` unconditional in 32-bit `.text`**) | **Both** (`lib/` + `lib64/`, `binfmt_misc`, `ld.config.arm{,64}.txt`) | Proprietary (`ARM_TO_AMD_DBT_LICENSE.txt`: AMD-64 CPU sale/use restriction). **No ISO bundling.** | ARM32 only accepts `interpret-only` or `translate-only` (`light-translate-or-interpret` -> `SIGABRT`). Go 1.27 ELFs hit `SIGSEGV fault addr 0x2`. |
| **`houdini-hpe14`** | `supremegamers/vendor_intel_proprietary_houdini` @ `2f8f0886...` (Intel HPE / Google Play Games on PC extraction) | `14.0.0_y/z.GoogleGame_com1.3` (`UKW1.260829.001`) | Built for Android 14 (API 34); tested on A13 image | `x86_64` (unconditional SSE3..SSE4.2, POPCNT; optional AVX/AVX2/FMA/BMI2/AES via CPUID) | **Both** (`lib/arm/` 317 + `lib64/arm64/` 322 libs, `houdini`/`houdini64`) | Proprietary Intel binary (**no `LICENSE` file in zip**). **No ISO bundling.** | Passes all ARM32 & ARM64 NativeBridge APKs **and** Go 1.27 `syncthing` on AMD Ryzen 5 5600X. Contains `ibt_get_expire_date` (`Aug 2026` build); upstream `houdini.rc` uses `/vendor/etc/binfmt_misc/` until patched by `mark-arm-bridge`. |
| **`houdini-chromeos-r130`** | `supremegamers/vendor_intel_proprietary_houdini` @ `740353bf...` (ChromeOS ARCVM extraction) | `13.0.1_y/z.39489.g` (`R130-16033.58.0`) | Android 13 (API 33) | `x86_64` (GenuineIntel CPUID branch present) | **Both** (broken at runtime here) | Proprietary Intel (no `LICENSE` file). **No ISO bundling.** | **FAILS on AMD Ryzen / Dec 2026:** `NativeBridgeItf::initialize()` returns `false`; `houdini`/`houdini64` abort immediately with `SIGTRAP` (`expire_date` trap). |
| **`houdini-hpe-ukw1-250103`** *(cached file mislabeled `wsa13`)* | `supremegamers/vendor_intel_proprietary_houdini` @ `7e21ea3f...` (Intel HPE extraction) | `14.0.0b_y/z.GoogleGame_com1.0` (`UKW1.250103.001`) | Android 14 (API 34) | `x86_64` (GenuineIntel CPUID branch present) | **Both** (JNI passes; binfmt hangs) | Proprietary Intel (no `LICENSE` file). **No ISO bundling.** | **Mixed/Broken ELF:** NativeBridge JNI (`initialize` + `VLC`/`KeePassDX`/`NewPipe`/`Termux`) passed on both ABIs, but standalone `houdini`/`houdini64` hung `20s` (earlier run panicked with intentional `0xdead0000` in `tid 5`). |
| **`teto-a13-v1.0.0`** | `YuryenUcahh/teto-waydroid-a13` v1.0.0 (`denialwm/teto` 16.0.0 + `utzcoz` `ld.config` + A17 guest libs) | Teto `16.0.0` + `teto-waydroid-a13` `v1.0.0` | Android 13 (LineageOS 20, patched `linker64`) | `x86_64` (unconditional SSE3..SSE4.2, POPCNT; fast BMI2 gated on AMD `family >= 0x19` Zen 3+) | **ARM64 only** (43 AArch64 guest libs, 26 x86_64 libs, **0 ARM32**, **0 binfmt runners**) | **Apache-2.0 FOSS** (`LICENSE.teto`, `NOTICE` present; **see NOTICE remediation below**) | Executed 42.8 MB ARM64 VLC + all 4 ARM64 APKs at `49.71 ms` cold load. Requires `ro.berberis.flags=android-mmap-noreserve` and `libvk2.so` Vulkan stub; lacks ARM32 and `binfmt_misc` subprocess exec; `linker64` carries hardcoded A13 TLS offset patches. |
| Android 11 legacy pins (`libndk-11`, `houdini-wsa11`) | `supremegamers/*` (`9324a891...`, `81f2a51e...`) | Android 11 (API 30) | Android 11 | `x86_64` | Both | Proprietary | Referenced only for legacy A11 detection; not cached on disk; SHA-256 unpinned upstream (`None`). |

---

## 2. Payload Provenance Summary

Full byte sizes, SHA-256/MD5 digests, ELF `DT_NEEDED` dependencies, `NativeBridgeItf` versions, upstream URLs, and APK metadata are cataloged in the machine-readable manifest:
- [MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json](./MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json)

Verified local archive hashes (`builds/arm-translation-cache/downloads/`):
- `libndk-android13-68734c52.zip`: `17,827,087` B — SHA-256 `a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0`
- `libhoudini-android13-2f8f0886.zip`: `75,152,963` B — SHA-256 `2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5`
- `libhoudini-android13-r130-740353bf.zip`: `65,253,995` B — SHA-256 `a1503c46f4836ebaa7ae9b24752fcd0820d2d395ea181b14f75c9919cbae1413`
- `libhoudini-wsa13-7e21ea3f.zip` *(actual build: `houdini-hpe-ukw1-250103`)*: `69,275,386` B — SHA-256 `2459a1d39ffde2d19ce3d45196f2d92c222f7ba09db2048f26449eb310c3bd84`
- `teto-a13-files-v1.0.0.zip`: `7,755,889` B — SHA-256 `8a70cd0129ab9a6fedc3c53088ae031e9e3db0797df41e99990463080b085030` (all 85 internal `SHA256SUMS` entries verified `OK`)

Base Android 13 Waydroid images verified (`builds/cache/waydroid-images/`):
- `system.img`: `1,827,717,120` B — SHA-256 `30c87ee44412fee4f50173716a6bb7c6941d3021853f0adab4a249da8a9455ab`
- `vendor.img`: `562,388,992` B — SHA-256 `c49c75c0e703bac7f1495e6db0e9232390a6539b3d732999dd601c63cb01bdd3`

---

## 3. License & Redistribution Audit

- **ISO & Repository Cleanliness (PASS):** Zero proprietary ARM translator binaries (`libndk_translation*`, `libhoudini*`, `houdini`, `houdini64`, `ndk_translation_program_runner*`, or `/var/lib/waydroid/overlay`) exist in Git tracked files (`git ls-files`), `os/arch-base/profiles/desktop/airootfs/`, `os/custom-repo/`, or `builds/iso/candidates/mai-full-arm-translation-partition-fix/`.
- **Fail-Closed ISO Anti-Leak Gates Implemented:**
  - `scripts/build/build-desktop-iso.sh` (`check_no_proprietary_arm_translators()`) blocks ISO builds if any proprietary translator binary, package name, or `/var/lib/waydroid/overlay` leaks into `airootfs` or `packages.x86_64`.
  - `scripts/build/verify-desktop-iso-deep.sh` probes `airootfs.erofs` via `dump.erofs` and the ISO pacman DB, recording `gates.proprietary_arm_translators_absent: true` in `.manifest.json`.
  - `tests/test_desktop_iso_profile.py` enforces this via `test_no_proprietary_arm_translators_in_profile_or_build_gates`.
- **Opt-In User Workflow Compliance:** `mark-arm-bridge` keeps proprietary backends strictly opt-in (`install-from-zip` or `--download --yes`) with pinned SHA-256 digests (`hmac.compare_digest`), blocks `--allow-custom-hash` without an explicit 64-hex `--expected-sha256`, eliminates local ZIP TOCTOU via `O_NOFOLLOW` staging into root-owned `0700` `tmp_root`, blocks HTTPS->HTTP redirects (`_HttpsOnlyRedirectHandler`), and prints AMD-license warnings if `libndk` is inspected/installed on `GenuineIntel`.
- **Teto Apache-2.0 Attribution Gap (if ever bundled later):** While `teto-a13-files-v1.0.0.zip` ships `LICENSE.teto` and `NOTICE` under Apache-2.0, its upstream `NOTICE` omits attribution for `utzcoz` (Digitalis, `Copyright (C) 2026 utzcoz` in `ld.config.arm64.txt`) and AOSP Bionic (`linker64`, `app_process64`, 43 guest libraries). Mark Linux currently keeps Teto opt-in as well and does **not** bundle it in the ISO.

---

## 4. ARM32 Compatibility Report (`armeabi-v7a` / `armeabi`)

Evaluated independently from ARM64 using 32-bit Bionic `nb_exec_probe32` (`-m32`, `/system/bin/linker`, `RTLD_NOW=0x0`) and standalone 32-bit `binfmt_misc` execution on AMD Ryzen 5 5600X (`pid >= 2`):

| Backend | NB32 `init` | VLC 32-bit (`38.4 MB`, 4 libs) | KeePassDX / NewPipe / Termux 32-bit | Standalone `syncthing-arm32` (`go1.27.5`) | ARM32 Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`houdini-hpe14`** (`2f8f0886`) | **PASS** (`0.194 ms`) | **PASS** (`"3.0.23 Vetinari"`, `g281f05e7d5`) | **PASS** (3/3 APKs, `trampoline_ok=True`) | **PASS** (`syncthing v2.2.0 go1.27.5 android-arm`, `0.76s`) | Best ARM32 compatibility observed natively. |
| **`libndk-13`** (`68734c52`, `interpret-only`) | **PASS** (`324.9 ms`) | **PASS** (`"3.0.23 Vetinari"`, `g281f05e7d5`) | **PASS** (3/3 APKs, `trampoline_ok=True`) | **FAIL** (`SIGSEGV fault addr 0x2`); `/system/bin/arm/linker` & `app_process` **PASS** | Unconditionally executes `movbe` (plus `sse4_1`). Rejects `light-translate-or-interpret` via `__android_log_assert` (`SIGABRT`). Cold VLC load is `1,409.86 ms` under `interpret-only`. |
| **`houdini-hpe-ukw1-250103`** (`7e21ea3f`) | **PASS** (`0.196 ms`) | **PASS** (`"3.0.23 Vetinari"`, `g281f05e7d5`) | **PASS** (3/3 APKs) | **FAIL** (20.02s timeout) | Unsuitable for ARM32 subprocess execution. |
| **`houdini-chromeos-r130`** (`740353bf`) | **FAIL** (`false`) | **FAIL** | **FAIL** | **FAIL** (`SIGTRAP`, `rc=133`, `0.225s`) | Rejected (`expire_date` / AMD incompatibility). |
| **`teto-a13-v1.0.0`** | **UNSUPPORTED** | N/A | N/A | N/A | Strictly ARM64-only (`arm32_ready=false`). |

---

## 5. ARM64 Compatibility Report (`arm64-v8a`)

Evaluated independently using 64-bit Bionic `nb_exec_probe64` (`/system/bin/linker64`) and standalone 64-bit `binfmt_misc` execution (`pid >= 2`):

| Backend | NB64 `init` (`v`) | VLC 64-bit (`42.8 MB`, 4 libs) | KeePassDX / NewPipe / Termux 64-bit | Standalone `syncthing-arm64` (`go1.27.5`) | ARM64 Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`houdini-hpe14`** (`2f8f0886`) | **PASS** (`0.294 ms`, v6) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`) | **PASS** (3/3 APKs) | **PASS** (`syncthing v2.2.0 go1.27.5 android-arm64`, `0.75s`) | Passes both JNI and standalone Go PIE cleanly. |
| **`teto-a13-v1.0.0`** (`BERBERIS_FLAGS=android-mmap-noreserve`) | **PASS** (`295.7 ms`, **v8**) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`) | **PASS** (3/3 APKs) | **UNSUPPORTED** (no `binfmt_misc` runner by design) | First real 42.8 MB ARM64 multi-lib APK execution on Teto. Fastest cold load+invoke (`49.71 ms`), highest RSS (`97.9 MiB`), ARM64-only. |
| **`libndk-13`** (`68734c52`, `interpret-only`) | **PASS** (`315.8 ms`, v6) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`) | **PASS** (3/3 APKs) | **FAIL** (`SIGSEGV fault addr 0x2`); `/system/bin/arm64/linker64` & `app_process64` **PASS** | Works for Bionic/VLC/JNI `.so`s; Go 1.27 PIEs crash across all modes/flags. |
| **`houdini-hpe-ukw1-250103`** (`7e21ea3f`) | **PASS** (`0.235 ms`, v6) | **PASS** (`"3.0.23 Vetinari"`, `gb0e7b54f24`) | **PASS** (3/3 APKs) | **FAIL** (20.02s timeout; earlier run `0xdead0000`) | Unreliable standalone execution. |
| **`houdini-chromeos-r130`** (`740353bf`) | **FAIL** (`false`) | **FAIL** | **FAIL** | **FAIL** (`SIGTRAP`, `rc=133`, `0.140s`) | Broken on AMD Ryzen / 2026 date. |

---

## 6. Android 13 Native Bridge Integration Report

- **Base Image Inspection:** Read-only `debugfs` verification of LineageOS 20 Android 13 `system.img` and `vendor.img` established:
  - Stock `/system/build.prop` sets `ro.dalvik.vm.native.bridge=0` and `x86_64,x86` ABI lists.
  - Stock `/vendor/odm/etc/build.prop` ALSO sets `ro.odm.product.cpu.abilist=x86_64,x86` (`32`/`64` too).
  - `/system/etc/init/hw/init.rc` runs `/system/bin/bootstrap/linkerconfig`, while overlay `etc/init/ndk_translation.rc` and patched `houdini.rc` mount `binfmt_misc` and trigger registration exclusively on `ro.enable.native.bridge.exec=1` / `ro.enable.native.bridge.exec64=1`.
- **Properties & Paths Managed Atomically by `mark-arm-bridge`:**
  - Synchronizes `waydroid.cfg`, `waydroid_base.prop`, and `waydroid.prop` (`mount_overlays = True`):
    - `ro.dalvik.vm.native.bridge` (`libndk_translation.so` | `libhoudini.so` | `libberberis_arm64.so` | `0`)
    - `ro.enable.native.bridge.exec` / `ro.enable.native.bridge.exec64` + `ro.vendor.enable.native.bridge.exec*` (`1` for `libndk`/`libhoudini`, `0` for `teto`)
    - `ro.dalvik.vm.isa.arm` / `ro.dalvik.vm.isa.arm64` + `ro.product.cpu.abi*` + `ro.{,system.,vendor.,odm.}product.cpu.abilist{,32,64}`
    - `persist.sys.nativebridge=1`, `ndk_translation.mode=interpret-only` (when safe mode set), `ro.berberis.flags=android-mmap-noreserve` (for `teto`)
  - Overlay files installed under `/var/lib/waydroid/overlay/system/` with strict permissions (`0755` `bin/*` & `etc/resetprop*` with `0:2000` on `bin/`; `0644` `0:0` on libs/rc/configs) and best-effort SELinux `security.selinux` labeling (`system_lib_file`, `system_linker_exec`, `zygote_exec`, `system_file`).
- **Mutual Exclusion & Clean Switching:** Only one bridge is ever active; `switch-backend` and `install --replace` remove all files belonging to the prior backend (plus dynamic `installed_files.json` entries), rewrite `/vendor/etc/binfmt_misc/` -> `/system/etc/binfmt_misc/` in `houdini.rc`, unregister stale kernel `/proc/sys/fs/binfmt_misc/{arm_exe,arm_dyn,arm64_exe,arm64_dyn}` entries immediately, and roll back on failure.
- **`x86_64` Non-Regression Control:** `VLC-Android-3.7.1-x86_64.apk` (`libvlc_get_version() = "3.0.23 Vetinari"`, `gfab441fd79`) ran cleanly in baseline **and** immediately after both a missing bridge `dlopen` failure (`/system/lib64/libnonexistent_bridge.so`) and a corrupt ELF bridge header probe (`/data/local/tmp/corrupt_bridge.so`). Host-side `mai-package-manager` and `mai-waydroid-adapter` also permit `x86`/`x86_64`/Java installs cleanly regardless of Native Bridge status. **Caveat for live ART Zygote:** if a configured bridge crashes inside `dlopen` constructor (`nbpoke_init`) or `NativeBridgeCallbacks::initialize()` inside `zygote`/`zygote64`, it will terminate Zygote until cleared/rolled back.

---

## 7. Intel vs. AMD Host Compatibility Matrix

`HostCpuVendor` / `inspect_host_cpu()` is strictly separated from Android application ABI selection (`armeabi-v7a`, `armeabi`, `arm64-v8a`, `x86`, `x86_64`) across both Python (`mark-arm-bridge`, `mai-hardware-check`, `mai_stability_runner.py`) and Rust (`mai-waydroid-adapter::HostCpuInfo`, `mai-core::AppMetadata`).

| Dimension / Target | AMD Baseline (`AuthenticAMD` Ryzen 5 5600X, Zen 3 Family 25) | Intel Host (`GenuineIntel`, Physical Silicon) | Notes / ISA Requirements Verified via `objdump -d` |
| :--- | :--- | :--- | :--- |
| **Mandatory Baseline Host ISA** | Verified Present (`ssse3`, `sse4_1`, `sse4_2`, `popcnt`, `movbe`) | **Required dynamically at runtime** (pre-Haswell CPUs lack `movbe`) | `sse4_1` is unconditionally executed in all 3 translators (326–3,465 insns); `movbe` is unconditionally executed in 32-bit `lib/libndk_translation.so`. |
| **`libhoudini` HPE-14 (`2f8f0886`)** | **VERIFIED PASS (Native A13 Chroot):** ARM32+ARM64 VLC/KeePassDX/NewPipe/Termux + Go 1.27 Syncthing | **PENDING PHYSICAL INTEL HARDWARE** *(disassembly confirms `GenuineIntel` CPUID branch + AVX/AVX2/AVX-512 feature dispatch)* | Proprietary Intel binary; AMD Ryzen ran without hitting Intel-only AVX-512 paths; `ibt_get_expire_date` risk remains. |
| **`libndk-13` (`68734c52`, `interpret-only`)** | **PARTIAL PASS (Native A13 Chroot):** ARM32+ARM64 VLC/KeePassDX/NewPipe/Termux PASS; Go 1.27 `syncthing` **FAIL** (`SIGSEGV 0x2`) | **NOT TESTED + LICENSE RESTRICTED** (`ARM_TO_AMD_DBT_LICENSE.txt` restricts to AMD-64 CPU cores) | `mark-arm-bridge` & `HostCpuInfo` emit explicit license warning on `GenuineIntel`. |
| **`Teto` (`teto-a13-v1.0.0`)** | **PASS ARM64 (Native A13 Chroot):** 4/4 ARM64 APKs + fastest cold load (`49.71 ms`); ARM32 unsupported; Zen 3+ fast BMI2 active (`family >= 25`) | **PENDING PHYSICAL INTEL HARDWARE** *(Apache-2.0 vendor-agnostic x86_64 + SSE4.1 baseline)* | Recommended FOSS ARM64-only option when proprietary Intel/AMD payloads cannot be used and standalone `binfmt` ELF exec is not needed. |
| **`houdini-chromeos-r130` (`740353bf`)** | **FAIL** (`initialize=false`, `SIGTRAP`) | **PENDING PHYSICAL INTEL HARDWARE** | Likely `expire_date` trap or AMD mismatch; do not recommend. |
| **Booted Waydroid LXC + Hyprland GUI** | **PENDING BARE METAL** (WSL2 lacks `/dev/binderfs`, `/dev/kvm`) | **PENDING PHYSICAL INTEL HARDWARE** | Use `scripts/testing/run_waydroid_arm_apk_matrix.sh` on physical AMD & Intel Mark Linux installs. |

---

## 8. Real APK Test Report

All APK payloads below are cryptographically verified (`.sha256` recorded in [MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json](./MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json)):

| APK Identity & Version | Role / Type | ABIs Bundled | Native `.so` Libraries (`DT_NEEDED` Chain) | Native A13 Chroot Bionic Result (Ryzen 5 5600X) | Booted Waydroid GUI + `pm install` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`VLC-Android-3.7.1-armeabi-v7a.apk`** (47.1 MB, VideoLAN official) | Real ARM32 multi-lib `DT_NEEDED` | `armeabi-v7a` | `libc++_shared.so`, `libvlc.so` (38.4 MB), `libmla.so` (5.3 MB -> `libvlc.so`), `libvlcjni.so` (-> `libvlc.so`) | **PASS** on `libhoudini` (`2f8f0886`, `7e21ea3f`) & `libndk` (`interpret-only`): `libvlc_get_version()="3.0.23 Vetinari"`, changeset `g281f05e7d5`. **FAIL** on `r130`. N/A `teto`. | `PENDING_BARE_METAL_WAYDROID` |
| **`VLC-Android-3.7.1-arm64-v8a.apk`** (48.0 MB, VideoLAN official) | Real ARM64 multi-lib `DT_NEEDED` | `arm64-v8a` | `libc++_shared.so`, `libvlc.so` (42.8 MB), `libmla.so` (5.3 MB -> `libvlc.so`), `libvlcjni.so` (-> `libvlc.so`) | **PASS** on `libhoudini` (`2f8f0886`, `7e21ea3f`), `libndk`, & **`teto` v1.0.0**: `libvlc_get_version()="3.0.23 Vetinari"`, changeset `gb0e7b54f24`. **FAIL** on `r130`. | `PENDING_BARE_METAL_WAYDROID` |
| **`VLC-Android-3.7.1-x86_64.apk`** (49.4 MB, VideoLAN official) | `x86_64` non-regression control | `x86_64` | `libc++_shared.so`, `libvlc.so` (49.0 MB), `libmla.so`, `libvlcjni.so` | **PASS** in baseline & post-corrupt/missing-bridge probes (`"3.0.23 Vetinari"`, changeset `gfab441fd79`). | `PENDING_BARE_METAL_WAYDROID` |
| **`keepassdx.apk`** (16.4 MB) | JNI multi-lib APK | `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64` | `libaes.so`, `libargon2.so` | **PASS** (32 & 64: `libndk`, `houdini-hpe14`, `houdini-ukw1`; 64: `teto`); loaded & resolved `Java_*_nInit`/`nTransformKey` trampolines. | `PENDING_BARE_METAL_WAYDROID` |
| **`newpipe.apk`** (17.0 MB) | Dynamic SQLite JNI APK | `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64` | `libandroidx.graphics.path.so`, `libsqliteJni.so` | **PASS** (32 & 64: `libndk`, `houdini-hpe14`, `houdini-ukw1`; 64: `teto`); loaded `libsqliteJni.so` + `JNI_OnLoad` trampoline. | `PENDING_BARE_METAL_WAYDROID` |
| **`termux-arm32.apk`** (32.3 MB) / **`termux-arm64.apk`** (35.1 MB) | Single-ABI ARM32 & ARM64 JNI + ELF payload | `armeabi-v7a` / `arm64-v8a` | `libtermux.so`, `libtermux-bootstrap.so` (26.5–29.4 MB) | **PASS** (`libtermux.so` + `JNI_close` trampoline across working bridges); note full `libtermux-bootstrap.so` tar subprocess requires `binfmt_misc` (not available under `teto`). | `PENDING_BARE_METAL_WAYDROID` |
| **`syncthing-arm32.apk`** (19.9 MB) / **`syncthing-arm64.apk`** (19.3 MB) | Single-ABI Go 1.27 ELF executable inside APK | `armeabi-v7a` / `arm64-v8a` | `libsyncthingnative.so` (35.6 / 36.8 MB Go 1.27.5 PIE), `libandroidx.graphics.path.so` | **PASS** only on **`libhoudini` (`2f8f0886`)** (`rc=0`). **FAIL** on `libndk` (`SIGSEGV 0x2`), `r130` (`SIGTRAP`), `ukw1` (20s timeout), `teto` (no `binfmt_misc`). | `PENDING_BARE_METAL_WAYDROID` |
| `aegis.apk`, `neostore.apk`, `fossify-{filemanager,notes}.apk`, `opencalculator.apk` | Quad-ABI & Java controls | Quad-ABI / `noarch` | Cataloged & SHA-256 verified for physical matrix | Inspected & pinned in manifest; ABI-less `opencalculator.apk` previously verified in QEMU (`4! = 24`). | Run via `run_waydroid_arm_apk_matrix.sh` |

---

## 9. Crash Investigation Report

1. **`libndk` Go 1.27 `SIGSEGV` (`fault addr 0x2`, `tid 4 / pid 4`) — ARM32 & ARM64:**
   - **Reproduced across all modes/flags:** 8/8 ARM64 cases (`default`, `interpret-only`, `two-gear`, `light-translate-or-interpret`, `heavy-optimize`, `+accurate-sigsegv,top-byte-ignore`, `+disable-reg-map`) and 4/4 valid ARM32 cases (`default`, `interpret-only`, `translate-only`, `+accurate-sigsegv`) exited `rc=139` (`SIGSEGV`, `SEGV_MAPERR`, `si_addr=0x2`).
   - **Ptrace syscall trace (`mini_strace` in `test_arm_translation_native.py`):** Crash happens immediately during early Go runtime initialization right after Bionic RELRO relocation (`mprotect(..., RW)` -> `mprotect(..., R)` / allocator `mmap2`+`madvise`), **before** Go calls `rseq` or `sigaltstack`. Neither `NDK_TRANSLATION_MODE` nor `NDK_TRANSLATION_FLAGS` resolves it — confirmed as a compatibility limitation of `ndk_translation` `0.2.3` with Go `1.27.5` PIEs; use `libhoudini` (`2f8f0886`) for Go-based ARM executables on AMD Ryzen.
2. **`libndk` ARM32 `light-translate-or-interpret` `SIGABRT` (`rc=134`):**
   - Disassembly of 32-bit `lib/libndk_translation.so` (`0xd7e58`) proved `InitTranslator()` only checks `"interpret-only"` and `"translate-only"` before calling `__android_log_assert("Unrecognized translation mode '%s'")`. Since 64-bit rejects `"translate-only"`, **`interpret-only` is the sole valid global property value** when ARM32 is enabled. Both `mark-arm-bridge` and `mai-waydroid-adapter` (`native_bridge.rs`) now enforce this identically.
3. **`libhoudini` R130 (`740353bf`) `SIGTRAP` (`rc=133`, `0.14s–0.23s`):**
   - Both `NativeBridgeItf::initialize()` (`false`) and standalone `houdini`/`houdini64` (`Fatal signal 5 (SIGTRAP), code 0 (SI_USER)` after PID 1 harness fix) failed deterministically on Dec 2026 / AMD Ryzen 5 5600X (`expire_date` symbol present).
4. **`libhoudini` UKW1-250103 (`7e21ea3f`) Hang / `0xdead0000` Panic:**
   - Mislabeled historically as `wsa13`; actually Intel HPE `14.0.0b` (`UKW1.250103.001`). While its NativeBridge JNI loaded VLC/KeePassDX/NewPipe/Termux, standalone `houdini`/`houdini64` hung `20.02s` on `syncthing` (and earlier `tid 5` hit Houdini's intentional `movb $0x61, (0xdead0000)` panic stub at `0x316618`).
5. **QEMU TCG Live Boot Timeout (`builds/logs/qemu-mai-arm-translation-live.json`):**
   - Prior QEMU TCG run aborted at step 1 (`vendor.waydroid.display@1.0::IWaydroidDisplay/default` timeout without KVM) before reaching Android Framework ARM app launch; native x86_64 Chroot + Bionic probes replaced that blind spot cleanly for CPU/ABI validation, while physical bare-metal Waydroid testing uses `run_waydroid_arm_apk_matrix.sh`.

---

## 10. Performance Comparison (`VLC-Android-3.7.1` `libvlc_get_version()`, AMD Ryzen 5 5600X)

Measured over **10 cold process iterations** + **20 repeated stability cycles** inside real Android 13 overlayfs chroot (`pid >= 2`):

| Target | Cold Load+Invoke Median (ms) | Process Wall Median / p95 (ms) | Warm In-Process Call Median (µs) | CPU User + Sys Median (ms) | Peak RSS `VmHWM` Median (KiB) | 20-Cycle Pass (RSS Delta) |
| :--- | ---: | ---: | ---: | ---: | ---: | :---: |
| **`x86_64` Native Control** | `13.00` | `13.12` / `22.16` | `0.02` | `4.60` + `16.14` | `17,514` (`17.1 MiB`) | `20/20` (`+48 KiB`) |
| **`teto` v1.0.0 ARM64** | **`49.71`** | `311.77` / `383.78` | `2.25` | `103.17` + `218.46` | `97,880` (`95.6 MiB`) | `20/20` (`+744 KiB`) |
| **`libndk` (`interpret-only`) ARM64** | `169.94` | `303.56` / `330.27` | `1.17` | `228.63` + `79.36` | **`58,642`** (`57.3 MiB`) | `20/20` (`-308 KiB`) |
| **`libhoudini` HPE-14 ARM64** | `211.93` | **`218.33`** / `233.16` | **`0.72`** | `182.54` + `36.04` | `71,852` (`70.2 MiB`) | `20/20` (`-284 KiB`) |
| **`libhoudini` HPE-14 ARM32** | **`316.94`** | **`323.44`** / `339.90` | `2.41` | `277.58` + `48.51` | `62,366` (`60.9 MiB`) | `20/20` (`+632 KiB`) |
| **`libndk` (`interpret-only`) ARM32** | `1,409.86` | `1,816.56` / `1,886.67` | **`1.65`** | `1,772.84` + `43.95` | **`46,152`** (`45.1 MiB`) | `20/20` (`+492 KiB`) |

Key performance takeaways:
- **ARM64:** `teto` loads `libvlc_get_version()` fastest once initialized (`49.71 ms`, ~4x faster library load than `houdini` and ~3.4x faster than `libndk`, though `initialize()` takes `295.7 ms` and uses `95.6 MiB` peak RSS), while `houdini` HPE-14 has the fastest total process wall time (`218.33 ms`) and fastest warm call (`0.72 µs`).
- **ARM32:** `libhoudini` HPE-14 is **5.6x faster** overall than `libndk` in required `interpret-only` mode (`323.44 ms` vs `1,816.56 ms` wall time).

---

## 11. Rollback & Recovery Documentation

`mark-arm-bridge` provides atomic installation, backend switching, repair, uninstall, and rollback guarantees:
1. **Pre-commit staging gate:** Verifies archive SHA-256 (`hmac.compare_digest`), blocks unsafe symlinks (`O_NOFOLLOW`), extracts into root-owned `0700` staging, and runs `validate_overlay_elfs`, `validate_linker_configs`, and `validate_binfmt_configs` **before** modifying backups or `/var/lib/waydroid/overlay/system`.
2. **Atomic backup swap:** Copies `waydroid.cfg`, `waydroid_base.prop`, `waydroid.prop`, and existing overlay files/symlinks into `overlay_backup.new.<pid>.<ns>` before atomically renaming over `overlay_backup`.
3. **Kernel `binfmt_misc` cleanup:** Automatically writes `-1` to `/proc/sys/fs/binfmt_misc/{arm_exe,arm_dyn,arm64_exe,arm64_dyn}` during `switch-backend`, `uninstall`, and `rollback` so stale kernel handlers never persist until reboot.
4. **Automatic rollback on error / failed `waydroid upgrade -o`:** Any exception during overlay copy or non-zero `waydroid upgrade -o` restores the previous backend/config and exits non-zero. Missing `.bak` files safely fall back to `BASE_X86_ABILIST_PROPS` (`x86_64,x86`, including `ro.odm.product.cpu.abilist*`).

```bash
# Switch cleanly from one backend to another (requires explicit command or --replace):
sudo mark-arm-bridge switch-backend --yes --backend teto --android-version 13 \
  --zip /path/to/teto-a13-files-v1.0.0.zip --restart

# Roll back immediately if an upgrade or container boot fails:
sudo mark-arm-bridge rollback --yes --restart

# Remove all Native Bridge files, unregister binfmt_misc, and restore native x86_64/x86:
sudo mark-arm-bridge uninstall --yes --restart
```

---

## 12. Reproducible Test Scripts

- [scripts/testing/test_arm_translation_native.py](../../scripts/testing/test_arm_translation_native.py) — OverlayFS + Android 13 Chroot + `nb_exec_probe64`/`nb_exec_probe32` + Go 1.27 `ptrace` forensics + 10x/20x benchmark runner (host WSL2 / Arch root).
- [scripts/testing/run_waydroid_arm_apk_matrix.sh](../../scripts/testing/run_waydroid_arm_apk_matrix.sh) — Bare-metal Waydroid LXC + Hyprland real-APK install, `am start -W`, `dumpsys meminfo`, `logcat`, `/data/tombstones`, restart persistence, multi-backend switch, and `rollback --restart --yes` validation script.
- [scripts/testing/mai_stability_runner.py](../../scripts/testing/mai_stability_runner.py) (mirrored byte-for-byte in `os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/testing/mai_stability_runner.py`) — 12-row × 2-ABI stability runner (`mai-arm-test`).
- [tests/test_mark_arm_bridge.py](../../tests/test_mark_arm_bridge.py) & [tests/test_mai_stability_runner.py](../../tests/test_mai_stability_runner.py) — Offline unit & security test suites (`65/65` PASS).

---

## 13. Updated `mark-arm-bridge` & Rust MAI Integration Summary

- **`mark-arm-bridge` hardening:** Offline `detect_android_version()` via `system.img` `debugfs` & `waydroid prop get`; kernel `binfmt_misc` unregistration on switch/uninstall/rollback; pre-commit staging ELF/linker/binfmt validation; atomic backup swap + complete `BASE_X86_ABILIST_PROPS` rollback + `--restart` flag on `rollback`; non-stale `installed_variant` metadata matching; explicit `--replace` requirement on `install` and no silent `libndk` choice in ambiguous `repair()`; `--expected-sha256` required with `--allow-custom-hash`; `O_NOFOLLOW` ZIP staging; `_HttpsOnlyRedirectHandler`; full `ssse3`/`sse4_1`/`sse4_2`/`popcnt` (+ `movbe` for 32-bit `libndk`) ISA gating; `ro.odm.product.cpu.abilist*`; `set-translator-mode` `waydroid.prop` sync; permission audit; best-effort SELinux xattr labeling.
- **Broker (`mark-waydroid-brokerd` & `broker.rs`) & Rust (`mai-waydroid-adapter`, `mai-core`, `mai-package-manager`):** Synced `ro.berberis.flags` & `ro.odm.product.cpu.abilist*` allowlists; fixed `ndk_translation.mode=light-translate-or-interpret` ARM32 parity; aligned pinned catalog (`houdini-hpe14` first, `7e21ea3f` relabeled `houdini-hpe-ukw1-250103`); added decoupled `HostCpuInfo` / `HostCpuVendor`; wired `probe_overlay_bridge()` into `WaydroidAdapter`; added `supports_native_x86` & `supports_native_arm32` to `mai-core::AppMetadata`.

---

## 14. Known Limitations

1. **WSL2 Environment Boundary:** `/dev/binderfs`, `/dev/kvm`, and physical Intel silicon are unavailable here; full booted Android Framework (`system_server`, `nbpoke` runtime `RegisterNatives` patching in `libart.so`, SurfaceFlinger/EGL/GLES/Vulkan GUI rendering) and physical Intel validation are **pending bare-metal hardware execution** via `run_waydroid_arm_apk_matrix.sh`.
2. **Houdini `ibt_get_expire_date` Risk:** Proprietary `libhoudini` (`2f8f0886`, Aug 2026) exports Intel's obfuscated `ibt_get_expire_date` check; long-term behavior across future system dates cannot be guaranteed and it cannot be redistributed in public ISOs.
3. **`libndk` Go 1.27 Crash & License Restriction:** Standalone Go 1.27 ARM32/ARM64 executables crash (`SIGSEGV fault addr 0x2`), ARM32 `interpret-only` incurs ~5.6x latency overhead vs HPE-14, and `ARM_TO_AMD_DBT_LICENSE.txt` restricts Intel/non-AMD redistribution/execution.
4. **`Teto` Design Scope:** ARM64-only (zero ARM32), zero `binfmt_misc` standalone ELF execution, `ro.berberis.flags=android-mmap-noreserve` mandatory, and hardcoded LineageOS 20 `linker64` byte offsets may break if Waydroid updates its A13 system image Bionic build.
5. **Dual-ABI ARM-Only Preference (`x86` vs `arm64-v8a`):** All local quad-ABI APKs natively select `x86_64`; `teto` places `arm64-v8a` ahead of `x86` in `ro.product.cpu.abilist`, meaning an APK shipping `arm64-v8a` + `x86` (without `x86_64`) will prefer translated `arm64-v8a`.
6. **SELinux Hosts:** On Arch `linux-zen`, Waydroid runs without kernel SELinux enforcement; overlay xattr labeling is best-effort and silently skipped when the host/kernel returns `EOPNOTSUPP`.
