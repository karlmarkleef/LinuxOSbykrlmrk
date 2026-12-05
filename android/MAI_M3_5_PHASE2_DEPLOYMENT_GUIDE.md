# MAI M3.5 — Phase 2: Native Linux Deployment Preparation

**Date:** 2026-11-19  
**Milestone:** M3.5 — Native Linux Hardware Presentation Validation  
**Phase:** 2 — Native Linux Deployment Preparation  
**Component:** MAI deployment target  

---

## 1. Objective

Produce a documented, reproducible native Linux deployment procedure for the
hardware validation target:

- CPU: AMD Ryzen 5 5600X
- RAM: 24 GB
- GPU: NVIDIA RTX 2060 Super OC, 8 GB VRAM
- OS: Native Linux
- Compositor: Hyprland
- Android runtime: Waydroid

## 2. Current Environment Context (Phase 1)

- **Classification: WSL2** (Arch Linux, Microsoft kernel `6.18.54.1-microsoft-standard-WSL2`).
- NVIDIA RTX 2060 Super present but virtualized (`dxgkrnl` + paravirtualized NVIDIA stack).
- No native Linux session, no Hyprland, no Waydroid.

**Conclusion:** native deployment steps below are preparatory for Phase 6; they must
not be executed against the WSL2 environment as "native validation".

## 3. Reproducible Native Deployment Guide (proposed, non-destructive)

### 3.1 Base OS recommendation

- Primary: Arch Linux (current project image lineage: Arch Linux).
- Alternative: Ubuntu 24.04 LTS LTS (for packages: `nvidia-driver-535+`,
  `hyprland`, `waydroid`, `libdrm-dev`, `libgbm-dev`, `libwayland-dev`,
  `wayland-protocols`, `libxkbcommon-dev`).

### 3.2 NVIDIA proprietary driver

```bash
# Arch (example — do not run blindly without review)
sudo pacman -S nvidia nvidia-utils nvidia-dkms lib32-nvidia-utils

# Kernel module parameter required for modesetting/DRM
#   nvidia-drm.modeset=1
```

Verification:

```bash
nvidia-smi
lsmod | grep nvidia
ls -l /dev/dri
```

### 3.3 Wayland session + Hyprland

```bash
sudo pacman -S hyprland wayland wayland-protocols wayland-backend \
    smithay-client-toolkit xwayland
# Session: GDM/Wayland or `Hyprland` standalone via `sway`/`weston` backend
```

Start compositor:

```bash
hyprland &   # or via display manager
echo $WAYLAND_DISPLAY   # expect wayland-0
hyprctl info
```

### 3.4 Wayland development libraries for MAI build

```bash
sudo pacman -S libdrm libgbm wayland wayland-protocols libxkbcommon \
    mesa-libgbm egl gles vulkan-icd-loader
```

### 3.5 Waydroid

```bash
sudo pacman -S waydroid
# plus Android image: waydroid_init / waydroid.img or AOSP image
waydroid init /var/lib/waydroid/images/android_waydroid.img
waydroid session start
```

### 3.6 MAI Rust build environment

```bash
rustup default 1.99.1
sudo pacman -S pkgconf libxkbcommon libdrm libgbm wayland wayland-protocols \
    egl gles vulkan vulkan-icd-loader
cargo build --release
```

### 3.7 Runtime deployment

- Start Wayland session + Hyprland.
- Start Waydroid session.
- Start MAI host binary with `WAYLAND_DISPLAY=wayland-0`.

## 4. Rollback / recovery

- Keep pre-change snapshots / pacman logs.
- No bootloader/kernel/Secure Boot changes without approval.

## 5. Phase 2 Conclusion

Deployment guide documented. Actual deployment on native hardware must occur on
the AMD Ryzen 5 5600X + RTX 2060 Super host; no native environment was modified
here (WSL2 environment only inspected).

## 6. Next Phase

Proceed to **Phase 3 — Live Wayland Protocol Integration**
(`MAI_M3_5_PHASE3_WAYLAND_INTEGRATION_REPORT.md`).
