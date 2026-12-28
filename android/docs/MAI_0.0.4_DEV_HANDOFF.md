# Mark Linux `0.0.4_dev` — MAI Engineering Handoff

**Date:** 2026-12-28  
**Transition Gate:** Do **NOT** begin `0.0.4_dev` implementation until bare-metal runtime validation of the `0.0.3_dev` Beta Candidate ISO (`BETA_CANDIDATE_RUNTIME_VALIDATION_BLOCKED`) is completed and signed off. No mandatory `0.0.3_dev` feature or P0/P1 release gate is deferred to `0.0.4_dev`.

---

## 1. Prerequisites Before Opening `0.0.4_dev`

Before starting `0.0.4_dev` development, complete the bare-metal validation checklist in [MAI_PHYSICAL_HARDWARE_VALIDATION.md](MAI_PHYSICAL_HARDWARE_VALIDATION.md) and [MAI_RUNTIME_VALIDATION_REPORT.md](MAI_RUNTIME_VALIDATION_REPORT.md) on physical Mark Linux hardware (`/dev/binderfs`, Hyprland, Waydroid, RTX 2060 SUPER & physical Intel `x86_64` host), confirming live Android 13 multi-window/resize, real `pm install`/`uninstall`, Teto ART `nbpoke`, GPU/audio/input/network/Bluetooth, and the 30-minute stability soak.

---

## 2. Genuine `0.0.4_dev` Future Engineering Scope

1. **NVIDIA-Specific GPU & Waydroid Graphics Optimization**
   - Dedicated bare-metal NVIDIA RTX 2060 SUPER (and newer Ada/Blackwell) Wayland + `dma-buf` / `gbm` / EGL / Vulkan (`libvk2.so`) optimization and multi-window `SurfaceFlinger` frame-pacing telemetry.
   - Hardware-decoded video acceleration path (`VA-API` / `NVDEC`) between Android media codecs and host GPU without altering host NVIDIA driver packages silently.
2. **Additional Hardware & Multi-Architecture Validation**
   - Physical Intel `x86_64` (Alder Lake / Raptor Lake / Meteor Lake) + AMD iGPU/dGPU matrix testing (Mesa RADV / ANV / NVIDIA proprietary).
   - Multi-monitor heterogeneous DPI scaling (mixed 100% + 150%/200% displays) and dynamic display hotplug for Android freeform windows.
3. **Desktop & SDDM Qt6 Theme Modernization**
   - Coordinated update of `sddm` theme (`10-marklinux.conf`, `packages.x86_64`, `dependency-lock.json`, `test_desktop_iso_profile.py`, `verify-desktop-iso-deep.sh`) to ship a verified native Qt6 SDDM theme (eliminating reliance on SDDM's built-in fallback when `qt5-declarative` is absent).
   - Rebuild and hash-pin `mark-power` and `mark-store` into the verified candidate artifact pipeline instead of static ELF check-ins in `airootfs/`.
4. **Native Wayland / Rust Bridge Consolidation**
   - Complete or retire the excluded experimental crates outside `android/Cargo.toml` (`mai-android-runtime`, `mai-window-bridge`, `mai-audio-bridge`, `mai-clipboard-bridge`, `mai-android-platform`), resolving workspace dependencies and replacing no-op stubs (e.g., `mai-clipboard-bridge` Wayland backend, `mai-android-platform` `PropertiesManager::initialize()` read-only default bug) only where Waydroid's built-in capabilities are insufficient.
   - Integrate `mai-waydroid-adapter`'s `BrokerDisplayBackend` and `BrokerMultitaskingBackend` directly into a dedicated LEOS desktop Overview/Task Switcher UI widget (Caelestia/Quickshell panel).
5. **Performance & Resource Optimization**
   - Cold/warm Android session startup profiling, Berberis/Teto JIT cache persistence across restarts, and adaptive `memory.high` cgroup tuning for 8 GB / 16 GB / 24 GB+ RAM profiles.
   - Automated bare-metal CI runner (self-hosted Arch Linux x86_64 machine with `/dev/binderfs`, `/dev/kvm`, and real GPU) to run live Waydroid GUI + Teto ART tests on every release candidate.
6. **Features Explicitly Excluded from `0.0.3_dev`**
   - XAPK / Split-APK / OBB bundle installer (`android/apk-installer/src/xapk.rs` full integration).
   - Multi-user Android profiles and work-profile isolation.
   - Any ARM32 (`armeabi-v7a`) translation support remains **excluded** unless a legally redistributable FOSS ARM32 Native Bridge emerges (proprietary `libhoudini`/`libndk` remain permanently excluded from Mark Linux ISOs).
