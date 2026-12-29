# MAI 0.0.3_dev — Runtime Validation & Acceptance Report

**Date:** 2026-12-28  
**Repository:** `/mnt/h/LinuxOSbykrlmrk` (branch `main`, HEAD `9718e29918c74126348dea7b0d939dce3a088e07`)  
**ISO Build Status:** **NOT BUILT** (per preservation rules).  
**Overall Acceptance Verdict:** **NOT FULLY ACCEPTED — BLOCKED ON BARE-METAL ANDROID 13 / WAYDROID RUNTIME VALIDATION.**

---

## 1. Captured Execution Environment

```text
Kernel:     Linux DESKTOP-VK88JP7 6.18.54.1-microsoft-standard-WSL2 #1 SMP PREEMPT_DYNAMIC x86_64
CPU:        AuthenticAMD — AMD Ryzen 5 5600X 6-Core Processor
BINDERFS:   NO  (/dev/binderfs absent)
KVM:        NO  (/dev/kvm absent)
WAYDROID:   NO  (waydroid binary not installed in WSL2 host)
HYPRCTL:    NO  (no Hyprland Wayland compositor session)
LXC_ATTACH: YES
DRI:        /dev/dri/card0, /dev/dri/renderD128 (WSL2 virtual DRI; not bare-metal RTX 2060 SUPER)
```

Because `/dev/binderfs`, `/dev/kvm`, `waydroid`, and `hyprctl` are unavailable in this WSL2 environment, **no real Android 13 Waydroid container or Hyprland GUI session can be booted here**. No simulated tests were substituted as runtime proof.

---

## 2. Phase-by-Phase Runtime Validation Record

| Phase | Test / Procedure | Test Type | Expected Result | Actual Result | Status |
| :--- | :--- | :--- | :--- | :--- | :---: |
| **Phase 1 — Android 13 Runtime Compatibility** | `dumpsys activity activities` parsing, `task_list`, `task_resize`, `task_focus` against live Android 13 Waydroid container; stale/disappeared Task handling | Real Android 13 runtime | Real `taskId` discovered, resized, focused; unsupported/stale Task fails safely without session restart | Cannot start Waydroid container (`BINDERFS=NO`, `WAYDROID=NO`) | **BLOCKED** |
| **Phase 2 — Real Multi-Window Validation** | Launch >=2 independent Android apps under `persist.waydroid.multi_windows=true`; verify independent windows, resize isolation, focus, minimize/restore/maximize/close/snap, overview, non-resizable compat | Real GUI + Waydroid | Distinct Wayland windows backed by distinct Android Tasks; resizing App A does not resize App B | Cannot launch Hyprland or Waydroid GUI (`HYPRCTL=NO`, `WAYDROID=NO`) | **BLOCKED** |
| **Phase 3 — Resize & 30-Min Stability** | Rapid resize sequences, minimize/restore cycles, verify zero global `wm size`/`wm density` calls during per-Task resize, monitor `SurfaceFlinger`/`zygote`/`system_server`, 30-min soak | Real GUI + Waydroid | Zero session/Zygote/SurfaceFlinger restarts; stable RSS/PSS over 30 min | Cannot run live container/GUI (`BINDERFS=NO`, `HYPRCTL=NO`) | **BLOCKED** |
| **Phase 4 — APK End-to-End Lifecycle** | Validate -> real Android `pm install` -> Launcher entry -> launch -> UI interaction -> resize -> relaunch -> `pm uninstall` for x86_64 native & ARM64/Teto APKs; ARM32-only rejected with `UnsupportedArchitecture` | Real Android PM + Teto ART | Native x86_64 & ARM64/Teto install/run/uninstall cleanly; ARM32-only rejected pre-install | Cannot invoke live Android `pm` or ART `nbpoke` (`BINDERFS=NO`, `WAYDROID=NO`) | **BLOCKED** |
| **Phase 5 — Bare-Metal Hardware & Integration** | RTX 2060 SUPER EGL/GLES/Vulkan rendering, `SurfaceFlinger`/HWC, audio, keyboard/mouse, networking/DNS, BlueZ Bluetooth, clipboard, notifications | Bare-metal Mark Linux | Hardware-accelerated rendering, working I/O & network, honest Bluetooth state | WSL2 host; not bare-metal Mark Linux hardware | **NOT TESTED** |

---

## 3. Five-Category Acceptance Matrix

| Category | Scope | Evidence | Status |
| :--- | :--- | :--- | :---: |
| **1. Source-Level Verified** | Teto-only ARM64 policy, ARM32 unsupported rejection, 5-layer resize separation (`MultiWindowResizeCoalescer`), Android 13 `dumpsys activity activities` `task_list`, allowlisted broker ops, Clippy `-D warnings` clean (`mai-waydroid-adapter`, `mai-core`), shell syntax (`profiledef.sh`, `mark-waydroid-net-check`), preservation (`AIROOTFS_PYCACHE=0`, `ARCH_ENV_MOUNTED=NO`, ISO manifest SHA-256 `OK`) | Direct source audit + `cargo fmt` + `cargo clippy -- -D warnings` + `bash -n` | **PASS** |
| **2. Unit / Integration Tested (Mocked)** | Full `android/` Rust workspace (`392 passed, 0 failed, 2 ignored`, incl. 12 apksigner vectors, 64 `mai-waydroid-adapter` tests, 12-scenario multitasking matrix, 50-event resize coalescing) + Python MAI suites (`75 passed, 0 failed`) | `cargo test --offline --workspace` (exit `0`) + `unittest` (exit `0`) | **PASS** |
| **3. Real Android Runtime Verified** | Live Waydroid Android 13 `dumpsys`/`task_list`/`task_resize`/`task_focus`, live `pm install`/`uninstall`, live ART `nbpoke` Teto ARM64 execution, multi-window `SurfaceFlinger` & 30-min soak | Blocked in WSL2 (`BINDERFS=NO`, `KVM=NO`, `WAYDROID=NO`, `HYPRCTL=NO`) *(Note: prior AMD Ryzen 5 5600X OverlayFS Bionic chroot harness is NOT counted as full Android Framework verification)* | **BLOCKED** |
| **4. Bare-Metal Hardware Verified** | RTX 2060 SUPER GPU rendering, audio, keyboard/mouse, live networking/DNS, BlueZ Bluetooth, clipboard/notifications, Intel `x86_64` host | Requires bare-metal Mark Linux boot | **NOT TESTED** |
| **5. Blocked by Current Environment** | All Phases 1–4 live runtime tests and Phase 5 bare-metal hardware tests | WSL2 kernel `6.18.54.1-microsoft-standard-WSL2` lacks `/dev/binderfs`, `/dev/kvm`, `waydroid`, and `hyprctl` | **BLOCKED** |
