# MAI 0.0.3_dev — Post-Implementation Audit & Runtime Readiness Report

**Date:** 2026-12-28  
**Repository:** `/mnt/h/LinuxOSbykrlmrk` (branch `main`, HEAD `9718e29918c74126348dea7b0d939dce3a088e07`)  
**Execution Environment:** WSL2 Linux `6.18.54.1-microsoft-standard-WSL2` (`x86_64`, AMD Ryzen 5 5600X), `BINDERFS=NO`, `KVM=NO`, `WAYDROID=NO`.  
**ISO Build:** **NOT BUILT** (existing ISO candidates & manifests preserved untouched).

---

## 1. Source-Level Audit Findings & Fixes

### Finding 1 (P0) — `mark-waydroid-resize-daemon` Invoked Global `wm_size_set` for Per-App Windows
- **Source Files:** [mark-waydroid-resize-daemon](../../os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-resize-daemon)
- **Root Cause:** The initial resize daemon queried only the first matching `Waydroid` / `waydroid.*` window and unconditionally sent `wm_size_set` (which changes the global Android Display `wm size WxH`). In `persist.waydroid.multi_windows=true` mode, resizing App A would have resized all other Android application windows.
- **Fix:** Replaced single-window tracking with `MultiWindowResizeCoalescer` (per-`window_key` coalescers). Windows with class `waydroid.<package>` route exclusively to per-Task `task_resize` (via `task_list` package-to-`task_id` lookup); global `wm_size_set` is restricted to single-window full-UI mode (`Waydroid`) or explicit `--once-size`.
- **Test:** `test_multi_window_coalescer_isolates_task_a_from_task_b_and_display` in [test_waydroid_window_resize.py](../../tests/test_waydroid_window_resize.py).
- **Actual Result:** **PASS** (mocked/unit); **NOT TESTED** (bare-metal Hyprland + Waydroid GUI).

### Finding 2 (P0) — Android 13 `am stack list` Deprecation in `mark-waydroid-brokerd`
- **Source Files:** [mark-waydroid-brokerd](../../os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd)
- **Root Cause:** `task_list` originally executed `/system/bin/am stack list`, which was deprecated/removed in Android 12/13 (API 33 / LineageOS 20).
- **Fix:** Switched `task_list` primary query to `/system/bin/dumpsys activity activities` and added Android 13 `Task{... #<id> ... A=<uid>:<pkg> ...}` parsing alongside legacy `taskId=` format support.
- **Test:** `test_broker_multi_window_and_task_ops_allowlisted_and_validated` in [test_waydroid_window_resize.py](../../tests/test_waydroid_window_resize.py).
- **Actual Result:** **PASS** (mocked/unit); **NOT TESTED** (live Android 13 Waydroid container).

### Finding 3 (P1) — Teto-Only Policy Audit
- **Source Files:** [mark-arm-bridge](../../os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge), [native_bridge.rs](../../android/mai-waydroid-adapter/src/native_bridge.rs), [waydroid_backend.rs](../../android/mai-package-manager/src/waydroid_backend.rs)
- **Finding:** `recommend_backends_with_reason()` returns `("teto", ["teto"], "teto_only_arm64_policy")` on Android 13; `recommend_arm32_fallback()` returns `(None, "arm32_unsupported_policy")`; Rust `HostCpuInfo::recommended_arm32_fallback()` returns `NativeBridgeKind::None`. Legacy `libndk`/`libhoudini` metadata tables remain only for offline detection/cleanup/rollback of pre-existing user overlays, never active auto-selection.
- **Test:** `test_teto_arm64_first_default_and_independent_arm32_fallback` (`test_mark_arm_bridge.py`) + `host_cpu_recommends_teto_arm64_first_and_independent_arm32_fallback` (`native_bridge.rs`).
- **Actual Result:** **PASS**.

### Finding 4 (P1) — Pre-Existing `xapk.rs` Formatting Diff (Out-of-Scope)
- **Source Files:** `android/apk-installer/src/xapk.rs`
- **Finding:** `cargo fmt --all -- --check` reported formatting diffs in `xapk.rs` (XAPK is explicitly out of scope). All MAI crates (`mai-waydroid-adapter`, `mai-core`, `mai-package-manager`) pass `cargo fmt -- --check` cleanly.
- **Actual Result:** **PARTIAL** (MAI crates **PASS**; out-of-scope `xapk.rs` preserved untouched).

---

## 2. Full Verification Summary (Exact Commands & Exit Codes)

| Command | Exit Code | Result |
| :--- | :---: | :--- |
| `PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest tests/test_waydroid_window_resize.py tests/test_mark_arm_bridge.py tests/test_mai_stability_runner.py tests/test_mai_broker_and_runtime.py -v` | `0` | **75 passed, 0 failed** (`9.140s`) |
| `bash -n os/arch-base/profiles/desktop/profiledef.sh && bash -n os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-net-check` | `0` | **PASS** |
| `cargo fmt -p mai-waydroid-adapter -p mai-core -p mai-package-manager -- --check` | `0` | **PASS** |
| `cargo clippy --offline --no-deps -p mai-waydroid-adapter -p mai-core --all-targets -- -D warnings` | `0` | **PASS (0 warnings)** |
| `cargo test --offline --workspace` (in `android/`) | `0` | **PASS** (full Android workspace: all unit, integration, apksigner vector, and doc-tests passed; 0 failed) |
| Preservation (`AIROOTFS_PYCACHE=0`, `ARCH_ENV_MOUNTED=NO`, partition-fix ISO manifest SHA-256) | `0` | **PASS** |

---

## 3. Reproducible Physical-Machine Validation Procedure (P2 — `NOT TESTED` in WSL2)

Run on bare-metal Mark Linux (`x86_64`, `/dev/binderfs` present, RTX 2060 SUPER, Hyprland session):

1. **Binder & Waydroid Container**: `ls -la /dev/binderfs` -> `systemctl status waydroid-container` -> `waydroid status`.
2. **Teto ARM64 Verification**: `mark-arm-bridge status --json` (verify `backend=teto`, `arm64=true`, `arm32=false`), install 1 x86_64 APK, 1 ARM64 APK, and 1 ARM32-only APK (verify ARM32-only rejected cleanly).
3. **Multi-Window & Resize Verification**:
   - Enable multi-window: `waydroid prop set persist.waydroid.multi_windows true` + broker `multi_window_enable`.
   - Launch 2 independent Android apps (e.g., F-Droid + OpenCalculator).
   - Record `waydroid status` session/container PID and `pidof` for both apps.
   - Rapidly drag-resize App A for 10s, snap Left/Right, minimize/restore, fullscreen/windowed.
   - Verify App B bounds are unchanged, session/container PID and both app PIDs are unchanged (`0` restarts), and input clicks align with UI buttons.
4. **GPU, Audio, Network, Bluetooth & 30-Min Soak**:
   - Verify RTX 2060 SUPER EGL/GLES rendering (no black/frozen frames across 2 windows).
   - Verify `mark-waydroid-net-check`, audio playback, BlueZ adapter state, and run `scripts/testing/mai_stability_runner.py --soak-seconds 1800` (or `mai-arm-test --soak-seconds 1800`).
