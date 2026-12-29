# MAI — Teto ARM64 Performance Benchmarks

**Date:** 2026-12-28  
**Host:** AMD Ryzen 5 5600X (6C/12T, Zen 3 Family 25, `avx2`, `bmi2`, `fma`, `sha_ni`), 15 GiB WSL2 RAM  
**Environment:** Real Android 13 (`system.img`/`vendor.img`) OverlayFS Chroot, PID ≥ 2 (`nb_exec_probe64` / `nb_exec_probe32`)  
**Workload:** `VLC-Android-3.7.1` 4-library `DT_NEEDED` chain (`libc++_shared.so` -> `libvlc.so` [42.8 MB ARM64 / 38.4 MB ARM32 / 49.0 MB x86_64] -> `libvlcjni.so` -> `libmla.so`) invoking `libvlc_get_version()` (`"3.0.23 Vetinari"`).  
**Source Data:** [builds/logs/native-arm-translation-validation.json](../../builds/logs/native-arm-translation-validation.json)

> **Important Scope Note:** These numbers measure real native-CPU Bionic + NativeBridge translation overhead on AMD Ryzen 5 5600X. They do **not** replace full Android Framework (`am start -W`, ART, SurfaceFlinger, 30-minute GUI soak) benchmarks, which remain **NOT TESTED** on WSL2 due to missing `/dev/binderfs` and `/dev/kvm`.

---

## 1. Cross-Backend Performance Comparison (10 Cold Runs + 20-Cycle Stability)

| Target | Cold Load+Invoke Median (ms) | Process Wall Median / p95 (ms) | Warm In-Process Call Median (µs) | CPU User + Sys Median (ms) | Peak RSS `VmHWM` Median (KiB / MiB) | 20-Cycle Pass (RSS Delta) |
| :--- | ---: | ---: | ---: | ---: | ---: | :---: |
| **`x86_64` Native Control** | `13.00` | `13.12` / `22.16` | `0.02` | `4.60` + `16.14` | `17,514` (`17.1 MiB`) | `20/20` (`+48 KiB`) |
| **`teto` v1.0.0 ARM64 (Default)** | **`49.71`** | `311.77` / `383.78` | `2.25` | `103.17` + `218.46` | `97,880` (`95.6 MiB`) | `20/20` (`+744 KiB`) |
| **`libndk` (`interpret-only`) ARM64** | `169.94` | `303.56` / `330.27` | `1.17` | `228.63` + `79.36` | `58,642` (`57.3 MiB`) | `20/20` (`-308 KiB`) |
| **`libhoudini` HPE-14 ARM64** | `211.93` | **`218.33`** / `233.16` | **`0.72`** | `182.54` + `36.04` | `71,852` (`70.2 MiB`) | `20/20` (`-284 KiB`) |
| **`libhoudini` HPE-14 ARM32 (Fallback)** | **`316.94`** | **`323.44`** / `339.90` | `2.41` | `277.58` + `48.51` | `62,366` (`60.9 MiB`) | `20/20` (`+632 KiB`) |
| **`libndk` (`interpret-only`) ARM32** | `1,409.86` | `1,816.56` / `1,886.67` | `1.65` | `1,772.84` + `43.95` | `46,152` (`45.1 MiB`) | `20/20` (`+492 KiB`) |

---

## 2. Key Analysis & Sustained Workload Status

- **Teto ARM64 cold library loading (`49.71 ms`)** is **4.3x faster** than `libhoudini` HPE-14 (`211.93 ms`) and **3.4x faster** than `libndk` (`169.94 ms`) once `NativeBridgeItf::initialize()` (`295.7 ms`, amortized once per Zygote/process) completes.
- **Memory footprint:** Teto uses `95.6 MiB` peak RSS (`VmHWM`) with `ro.berberis.flags=android-mmap-noreserve` (essential to avoid multi-GiB virtual reservation OOM on Waydroid). Across 20 consecutive cycles, RSS delta was `+744 KiB` (0 crashes, no unbounded leak observed in short-cycle testing).
- **30-Minute Sustained Multi-App & Memory-Pressure Benchmark:** **NOT TESTED** in WSL2 (requires booted Waydroid LXC + `/dev/binderfs`); use [scripts/testing/run_waydroid_arm_apk_matrix.sh](../../scripts/testing/run_waydroid_arm_apk_matrix.sh) and `mai-arm-test --soak-seconds 1800` on bare-metal AMD & Intel hosts.
