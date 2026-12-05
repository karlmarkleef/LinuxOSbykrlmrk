# MAI M3.10 Phase 3 — Hyprland Environment

**Status:** DESIGNED — NOT IMPLEMENTED  
**Date:** 2026-11-20  
**Baseline status (M3.9):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the Hyprland Wayland compositor environment required for MAI's DMA-BUF presentation pipeline. No Hyprland installation or configuration was performed during this phase — all analysis is based on requirements research.

## 2. Hyprland Requirements

Hyprland is a dynamic tiling Wayland compositor. For MAI's purposes, it must:

| Requirement | Purpose | Status |
|-------------|---------|--------|
| Wayland session | Display server for MAI surfaces | Not installed |
| wl_compositor v4+ | Create wl_surface objects | Required |
| zwp_linux_dmabuf_v1 | Import DMA-BUF buffers | Required (critical) |
| DMA-BUF formats | ARGB8888, XRGB8888 support | Required |
| DMA-BUF modifiers | Linear or device-specific | Required |
| DRM/KMS access | Direct rendering | Required |
| GPU acceleration | NVIDIA RTX 2060 SUPER | Required |
| Multi-window support | Multiple Android apps | Required |

## 3. Hyprland Installation Requirements (Native Linux)

| Component | Package | Purpose |
|-----------|---------|---------|
| Hyprland | `hyprland` | Wayland compositor |
| Wayland protocols | `wayland-protocols` | Protocol definitions |
| wlroots | `wlroots` | Compositor library (Hyprland dependency) |
| mesa | `mesa` | OpenGL/Vulkan drivers |
| libdrm | `libdrm` | DRM library |
| Vulkan ICD | `vulkan-icd-loader` | Vulkan dispatch |
| NVIDIA drivers | `nvidia-dkms`, `nvidia-utils` | GPU driver |
| EGL | `libglvnd` | EGL library |
| GBM | `mesa` | Generic Buffer Management |
| seatd | `seatd` | Seat management (without systemd-logind) |
| xorg-xwayland | `xorg-server-xwayland` | X11 compatibility |

## 4. Hyprland DMA-BUF Configuration

### 3.1 Required Hyprland Config

For DMA-BUF support, Hyprland config (`~/.config/hypr/hyprland.conf`) must include:

```ini
# Enable DMA-BUF support
drm = enable
```

Hyprland automatically advertises `zwp_linux_dmabuf_v1` when running on a DRM/KMS device with DMA-BUF support.

### 3.2 NVIDIA-Specific Configuration

NVIDIA requires special handling in Hyprland:

```ini
# NVIDIA-specific
env = LIBVA_DRIVER_NAME,nvidia
env = XDG_SESSION_TYPE,wayland
env = GBM_BACKEND,nvidia-drm
env = __GLX_VENDOR_LIBRARY_NAME,nvidia
```

And in `/etc/modprobe.d/nvidia.conf`:
```
options nvidia-drm modeset=1
```

## 4. Verification Checklist (To Be Performed After Installation)

| # | Check | Command | Expected Result |
|---|-------|---------|-----------------|
| 1 | Hyprland starts | `Hyprland` (from TTY) | Compositor launches |
| 2 | Wayland clients connect | `wayland-info` | Can connect to display |
| 3 | wl_compositor advertised | `wayland-info` | wl_compositor version 4+ |
| 4 | zwp_linux_dmabuf_v1 advertised | `wayland-info` | zwp_linux_dmabuf_v1 present |
| 5 | DMA-BUF formats | `wayland-info` | ARGB8888/XRGB8888 listed |
| 6 | DMA-BUF modifiers | `wayland-info` | Modifiers listed (linear or device) |
| 7 | DRM render node | `ls -la /dev/dri/` | card0 and renderD128 present |
| 8 | NVIDIA DRM | `lsmod | grep nvidia` | nvidia_drm loaded |
| 9 | DMA-BUF import test | MAI test program | Successful import |

## 5. wayland-info Output Example (Expected)

When Hyprland is running with DMA-BUF support, `wayland-info` should show:

```
wl_compositor version 4
zwp_linux_dmabuf_v1 version 3
  format: ARGB8888 (0x34325241)
    modifier: 0 (linear)
    modifier: 0x0100000000000002 (NVIDIA)
  format: XRGB8888 (0x58525241)
    modifier: 0 (linear)
```

## 6. Blockers (Current Environment)

| Blocker | Evidence | Resolution |
|-----------|----------|------------|
| No Hyprland installed | `which hyprland` → not found | Install on native Linux |
| No local Wayland compositor | None found | Install Hyprland |
| WSLg lacks zwp_linux_dmabuf_v1 | M3.6 probe: `has_linux_dmabuf=false` | Use native Linux compositor |
| No DRM GPU driver | renderD128 is faux_driver | Install NVIDIA drivers on native Linux |

## 7. Files Created

- `android/MAI_M3_10_PHASE_3_HYPRLAND.md` — this document

No source code changes in this phase.

## 8. Next Steps

1. Present Phases 0-3 to the user for approval.
2. Upon approval, proceed with Linux installation on PHYSICALDRIVE1.
3. Install Hyprland and NVIDIA drivers.
4. Verify Hyprland starts and advertises `zwp_linux_dmabuf_v1`.
5. Proceed to Phase 4 (NVIDIA Hardware Integration).
