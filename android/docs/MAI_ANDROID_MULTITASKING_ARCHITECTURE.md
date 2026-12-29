# MAI — ChromeOS-Inspired Android Desktop Multitasking Architecture

**Date:** 2026-12-28  
**Project:** Mark Linux `0.0.3_dev` (`BUILD_ID=021226_11911`) — MAI (Mark Android Integration)  
**Target Platform:** Arch Linux + Hyprland + Waydroid (Android 13 / LineageOS 20)

---

## 1. Architecture Overview

MAI separates **six independent layers** so that windowing and multitasking operations never restart the Android container, Android Framework, or Waydroid session:

1. **Container & Session Lifecycle** (`mai-waydroid-adapter/src/session.rs`, `runtime_orchestrator.rs`) — Explicit start/stop/restart only.
2. **Android Multi-Window & Task Management** (`mark-waydroid-brokerd`: `multi_window_status`, `multi_window_enable`, `task_list`, `task_resize`, `task_focus`; `mai-waydroid-adapter/src/multitasking.rs`) — Backed by Waydroid `persist.waydroid.multi_windows=true` and Android 13 global freeform settings (`enable_freeform_support=1`, `force_resizable_activities=1`, `enable_non_resizable_multi_window=1`).
3. **Android Display Configuration** (`mark-waydroid-brokerd`: `wm_size_*`, `wm_density_*`; `mai-waydroid-adapter/src/display.rs`).
4. **Host Window Geometry & Hyprland IPC** (`mark-waydroid-resize-daemon`, `hyprland.lua`).
5. **Rendering Surface Lifecycle** (Wayland `xdg_toplevel` + `SurfaceFlinger` / `hwcomposer.waydroid.so` per-app surfaces in `multi_windows` mode).
6. **Input Coordinate Transformation** (`InputCoordinateTransform` in `display.rs`).

## 2. Independent Android App Windows vs. Framebuffer Duplication

- Each supported Android application runs as a distinct Android **Task** (`taskId`) inside Android's `ActivityTaskManager`, exposed as its own Wayland surface when `persist.waydroid.multi_windows=true` is enabled.
- `MultitaskingManager` tracks each window by `task_id`, `package_name`, `activity_name`, `title`, `icon_path`, `workspace`, `bounds`, `restore_bounds`, `z_order`, `focused`, `WindowState`, `CompatibilityProfile`, and `AppCompatibilityClass`.
- Closing one window invokes `am force-stop --user 0 <package>` for that package only; other running tasks and the Waydroid session remain untouched.

## 3. Freeform, Snap Layouts, Overview & Compatibility Mode

- **Snap Layouts (`SnapLayout`)**: `LeftHalf`, `RightHalf`, `TopLeftQuarter`, `TopRightQuarter`, `BottomLeftQuarter`, `BottomRightQuarter`, with even-pixel alignment (`& ~1`) and `restore_bounds` preservation.
- **Overview Mode (`overview()`)**: Returns Z-order sorted `OverviewEntry` items with `task_id`, `package_name`, `title`, `icon_path`, `workspace`, `focused`, `state`, and `bounds`.
- **Compatibility Mode (`CompatibilityProfile`)**:
  - `Freeform` (default resizable).
  - `FixedAspectLetterbox { aspect_w, aspect_h }` (preserves aspect ratio for phone-only/game apps without destabilizing the Activity).
  - `FixedSize { width, height }` (prevents unsupported resize mutations).
- **Google Services & Compatibility Classification (`AppCompatibilityClass`)**:
  - `Standard`, `RequiresGooglePlayServices`, `RequiresPlayIntegrity`, `RequiresHardwareAttestation`, `RequiresCertifiedHardware`, `IncompatibleAbiOrRuntime`.
  - Zero hardware-attestation spoofing or security-check bypassing.
