# MAI M3.4 — Phase 2: Native Linux Environment Guide

**Date:** 2026-11-19  
M**Milestone:** M3.4 — Native Linux End-to-End Surface Presentation Validation  
**Phase:** 2 — Native Linux Environment Preparation  
**Component:** MAI deployment target

---

## 1. Objective

Prepare a documented, reproducible native Linux environment required for M3.4
Phase 6 hardware validation.

## 2. Target Hardware Recap

| Item | Value |
|------|-------|
| CPU | AMD Ryzen 5 5600X |
| RAM | 24 GB |
| GPU | NVIDIA RTX 2060 Super OC |
| VRAM | 8 GB |
| OS | Native Linux (Mark Linux) |
| Compositor | Hyprland |
| Android runtime | Waydroid (or equivalent) |

## 3. Required Software / Packages (native Linux)

### 3.1 GPU stack

- NVIDIA proprietary driver (recent, e.g. 535+): `nvidia`, `nvidia-dkms`, `nvidia-utils`.
- Kernel module parameter: `nvidia-drm.modeset=1` (required for modesetting/KMS).
- `libdrm`, `gbm`, `drm` Rust crates need dev packages:
  - Debian/Ubuntu: `libdrm-dev`, `libgbm-dev`, `libwayland-dev`, `libxkbcommon-dev`, `libegl1-mesa-dev`? (Rust side uses `khronos-egl` crate + `gbm`).
  - Arch: `libdrm`, `gbm`, `wayland`, `wayland-protocols`, `libxkbcommon`, `mesa-libgbm`, `egl` etc.

### 3.2 Wayland

- `wayland`, `wayland-protocols` (with `unstable` feature for `wp_linux_dmabuf`),
  `wayland-backend`, `smithay-client-toolkit`, `xwayland` (optional), compositor:
- Hyprland: package `hyprland` (Arch) / `hyprland` (Ubuntu PPA).
- Session: Wayland session (e.g. GDM → Wayland) with `WAYLAND_DISPLAY=wayland-0`.

### 3.3 Android runtime

- Waydroid package + Android image (`waydroid_init`, `waydroid.img` or AOSP).
- Or alternative container with Android graphics allocator exposing DMA-BUF.

### 3.4 MAI build environment

- Rust toolchain (1.99.1).
- Native libs: libdrm, gbm, wayland, wayland-protocols, pkg-config, libxkbcommon.
- `cargo build` from Linux-native checkout.

## 4. Reproducible Verification Procedure (pre-validation)

Before any hardware validation:

```bash
# 1. DRM render node present?
ls -la /dev/dri

# 2. Wayland socket + compositor ready?
echo $WAYLAND_DISPLAY
hyprctl info

# 3. GBM/DMA-BUF capability probe (via MAI bridge test or small Rust probe)

# 4. cargo check/test/clippy/fmt
cargo check --workspace && cargo test --workspace && cargo clippy --workspace --all-targets && cargo fmt --all -- --check

# 5. Hardware probe: GBM format support for ARGB8888/XRGB8888/NV12 etc.
```

## 5. Constraints and Approvals

- Do NOT blindly modify bootloader config, kernel cmdline, Secure Boot, or driver
  installs without approval.
- Any native Linux setup performed for validation must be documented with exact
  commands and outputs.

## 6. Phase 2 Conclusion

Native environment guide documented. Actual native-hardware validation deferred
until hardware is available.

## 7. Next Phase

Proceed to **Phase 3 — Wayland Connection Infrastructure**.
