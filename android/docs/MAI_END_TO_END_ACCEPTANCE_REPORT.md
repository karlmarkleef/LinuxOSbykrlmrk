# MAI — End-to-End Acceptance Report (`0.0.3_dev`)

**Date:** 2026-12-28  
**Repository:** `/mnt/h/LinuxOSbykrlmrk` (branch `main`, HEAD `9718e29918c74126348dea7b0d939dce3a088e07`)  
**ISO Build Status:** **NOT BUILT** (per mission constraints; existing ISO candidates preserved untouched).

---

## 1. Subsystem Acceptance Matrix

| Subsystem | Verification Scope | Environment | Status |
| :--- | :--- | :--- | :--- |
| **Teto-Only ARM64 Policy** | `mark-arm-bridge`, `native_bridge.rs`, `waydroid_backend.rs`, pre-install ARM32-only rejection (`UnsupportedArchitecture`), zero active `libhoudini`/`libndk` fallback | Python + Rust unit/integration + AMD Ryzen 5 5600X OverlayFS Bionic harness | **PASS** (source/harness); **NOT TESTED** (live ART `nbpoke` on bare-metal) |
| **Waydroid Window Resize Fix** | 5-layer separation, `mark-waydroid-brokerd` `wm_size_*`/`wm_density_*`, `mark-waydroid-resize-daemon` 150ms coalescer, `display.rs` | Python + Rust mocked regression (`0` restarts across 50 rapid resizes) | **PASS** (mocked/unit); **NOT TESTED** (bare-metal Hyprland GUI) |
| **Android Desktop Multitasking** | `multitasking.rs` (12-scenario matrix), `mark-waydroid-brokerd` (`multi_window_*`, `task_*`), snap layouts, overview, compat mode, 6-class Google/Play compatibility classifier | Python + Rust mocked acceptance | **PASS** (mocked/unit); **NOT TESTED** (bare-metal Waydroid GUI) |
| **APK Lifecycle & Launcher** | `mai-package-manager` validation, ABI gate, PackageManager backend, Launcher sync, uninstall | Rust & Python suites | **PASS** (mocked/unit); **NOT TESTED** (live Android PM) |
| **Networking / Bluetooth / Audio / Input / GPU** | Configs, broker ops, BlueZ D-Bus bridge, dynamic interface detection (`mark-waydroid-net-check`), input coordinate mapping | Unit/static/shell syntax | **PASS** (unit/static); **NOT TESTED** (bare-metal RTX 2060 SUPER / Intel host) |
| **Preservation & Safety** | `AIROOTFS_PYCACHE=0`, `ARCH_ENV_MOUNTED=NO`, partition-fix ISO manifest SHA-256 `OK`, no `git reset`/`clean`/`commit`, no ISO built | Host WSL2 | **PASS** |

## 2. Remaining Blockers (Environment-Bound)

1. **No `/dev/binderfs` or `/dev/kvm` in WSL2 (`6.18.54.1-microsoft-standard-WSL2`)**: Prevents booting a live Waydroid LXC container, Android Framework/ART, `SurfaceFlinger`, or real Hyprland GUI session inside this environment.
2. **Physical Hardware Validation Required**: Real Waydroid GUI resize, multi-window rendering, RTX 2060 SUPER GPU acceleration, 30-min soak, and physical Intel x86_64 host validation must be executed on bare-metal Mark Linux hardware.
