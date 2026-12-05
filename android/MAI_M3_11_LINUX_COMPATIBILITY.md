# MAI M3.11 Phase 3 — Linux Deployment Compatibility

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Verify the proposed Linux distribution (Arch Linux) against the NVIDIA RTX 2060 SUPER, proprietary NVIDIA driver, DRM/KMS, Hyprland, Waydroid, binder/binderfs, DMA-BUF, GBM/EGL, and the existing MAI architecture. All analysis is based on package availability research and hardware verification from Phases 1-2 — no software was installed.

## 2. Target Hardware Summary

| Component | Verified Value | Source |
|-----------|---------------|--------|
| GPU | NVIDIA GeForce RTX 2060 SUPER (VEN_10DE&DEV_1F06) | WMI `Win32_VideoController` |
| VRAM | 4 GB (4,293,918,720 bytes) | WMI `Win32_VideoController` |
| Windows driver | 32.0.16.2114 | WMI `Win32_VideoController` |
| WSL2 GPU visibility | None (Microsoft Basic Render Driver only) | WSL2 `lspci`, `/dev/nvidia*` absent |
| Proposed Linux disk | PHYSICALDRIVE1, Lexar 256 GB SSD | WMI `Win32_DiskDrive` |

## 3. Proposed Linux Distribution: Arch Linux

| Factor | Assessment | Evidence |
|---------|-----------|----------|
| Consistency | Already used in WSL2 (MarkLinuxArchBuild) | WSL2 distribution confirmed |
| Package availability | Full Arch Linux repositories | `pacman -Ss` results |
| Rolling release | Latest kernel, drivers, Wayland packages | Arch Linux model |
| AUR access | Community packages for out-of-tree modules | Arch Linux standard |
| Documentation | Extensive Arch Wiki | Community standard |

## 4. Component Compatibility Matrix

### 4.1 NVIDIA RTX 2060 SUPER + Proprietary Driver

| Component | Arch Package | Status | Notes |
|-----------|-------------|--------|-------|
| NVIDIA kernel module | `nvidia-dkms` | Available in `extra` | Builds `nvidia.ko`, `nvidia-modeset.ko`, `nvidia-drm.ko`, `nvidia-uvm.ko` |
| NVIDIA userspace | `nvidia-utils` | Available in `extra` | libGL, libEGL, etc. |
| NVIDIA settings | `nvidia-settings` | Available in `extra` | Configuration tool |
| Kernel parameter | `nvidia-drm.modeset=1` | Configurable | Required for DRM/KMS |
| DRM device nodes | /dev/dri/card0, /dev/dri/renderD128 | Expected after install | Bare metal NVIDIA DRM |
| DMA-BUF export/import | Via DRM PRIME | Supported by nvidia-drm | `DRM_PRIME_HANDLE_TO_FD`, `DRM_PRIME_FD_TO_HANDLE` |

**VRAM consideration:** 4 GB VRAM limits DMA-BUF buffer size. 4K resolution (3840×2160×4 bytes ≈ 33 MB per frame) is feasible. Multiple concurrent buffers limited but workable.

### 4.2 DRM/KMS

| Component | Requirement | Status |
|-----------|-------------|--------|
| Kernel DRM subsystem | `CONFIG_DRM=y` | Arch Linux kernel includes this |
| nvidia-drm module | `nvidia-dkms` package | Builds `nvidia-drm.ko` |
| Modesetting | `nvidia-drm.modeset=1` | Must be set in kernel cmdline or modprobe config |
| DRM render node | /dev/dri/renderD128 | Expected after driver install |

### 4.3 Hyprland

| Component | Arch Package | Version | Status |
|-----------|-------------|---------|--------|
| Hyprland | `hyprland` | Available in `extra` | Wayland compositor |
| Hyprland cursor | `hyprcursor` | 0.1.14-1 | Available |
| Hyprland graphics | `hyprgraphics` | 0.6.0-1 | Available |
| Hyprland idle | `hypridle` | 0.1.8-2 | Available |
| Wayland protocols | `wayland-protocols` | 1.50-1 | Available |
| wlroots | `wlroots` | Hyprland dependency | Available |

**zwp_linux_dmabuf_v1:** Hyprland advertises this when running on a DRM/KMS device with DMA-BUF support. Must be verified after installation.

### 4.4 Waydroid

| Component | Arch Package | Version | Status |
|-----------|-------------|---------|--------|
| Waydroid | `waydroid` | 1.6.3-1 | Available in `extra` |
| LXC | `lxc` | Available | Container runtime |
| android-tools | `android-tools` | 37.0.0.p1-1 | adb, fastboot |
| dnsmasq | `dnsmasq` | Available | Networking |
| python-gbinder | `python-gbinder` | Available | Binder Python bindings |
| libgbinder | `libgbinder` | Available | Binder library |

**Kernel requirements for Waydroid:**
- `CONFIG_ANDROID_BINDER_IPC` — binder IPC mechanism
- `CONFIG_ANDROID_BINDERFS` — binderfs filesystem
- `CONFIG_ASHMEM` — ashmem shared memory (may be optional with memfd)
- `CONFIG_USER_NS` — user namespaces
- `CONFIG_CGROUPS` — control groups

Arch Linux kernel (`linux` or `linux-zen`) may include binder config options. If not, options include `linux-android` kernel from AUR, custom kernel build, or dkms binder module.

**Ashmem note:** Newer Waydroid (1.6.x) may use `memfd_create()` instead of ashmem. Ashmem is not strictly mandatory — must verify at runtime.

### 4.5 DMA-BUF

| Component | Requirement | Status |
|-----------|-------------|--------|
| Kernel DMA-BUF | Standard Linux subsystem | Available |
| DRM PRIME | Export/import via nvidia-drm | Supported by NVIDIA driver |
| zwp_linux_dmabuf_v1 | Wayland protocol | Advertised by Hyprland on DRM/KMS |
| GBM | Generic Buffer Management | Via mesa, libgbm |
| EGL | EGL interface | Via libglvnd, libEGL_nvidia |

### 4.6 GBM/EGL

| Component | Arch Package | Status |
|-----------|-------------|--------|
| Mesa | `mesa` | 1:26.2.7-1 (already in WSL2) |
| libglvnd | `libglvnd` | Available |
| libEGL | Part of libglvnd / nvidia-utils | NVIDIA EGL implementation |
| libGBM | Part of mesa / nvidia-utils | NVIDIA GBM implementation |

### 4.7 MAI Architecture Compatibility

| MAI Component | Linux Compatibility | Notes |
|---------------|-------------------|-------|
| Rust Wayland bridge | Yes | wayland-client 0.30, wayland-protocols 0.30 |
| DMA-BUF import | Yes | Via zwp_linux_dmabuf_v1 on bare metal |
| wl_surface lifecycle | Yes | Standard Wayland |
| OwnedFd resource management | Yes | Rust std::os::fd |
| GraphicsService dedicated thread | Yes | Rust std::thread |
| Runtime present_android_buffer | Yes | Routes through GraphicsService |
| NVIDIA driver detection | Yes | DrmCaps::driver_is_nvidia() |
| Android agent (C++/NDK) | Yes | Cross-compiled with NDK r27c |
| SCM_RIGHTS FD transfer | Yes | Linux Unix domain sockets |
| SO_PEERCRED verification | Yes | Linux socket API |

## 5. Kernel Requirements Summary

| Requirement | Config Option | Arch Linux Stock | Action if Missing |
|-------------|--------------|------------------|-------------------|
| Binder IPC | CONFIG_ANDROID_BINDER_IPC | Unknown — verify after install | linux-android kernel (AUR) or custom build |
| binderfs | CONFIG_ANDROID_BINDERFS | Unknown — verify after install | Same as above |
| Ashmem | CONFIG_ASHMEM | Unknown — verify after install | May be optional with memfd |
| User namespaces | CONFIG_USER_NS | Yes (confirmed in WSL2) | None |
| cgroups | CONFIG_CGROUPS | Yes | None |
| DRM | CONFIG_DRM | Yes | None |
| NVIDIA DRM | nvidia-drm.ko (module) | Via nvidia-dkms | Install package |

## 6. Compatibility Assessment Summary

| Component | Compatible | Evidence | Risk |
|-----------|-----------|----------|------|
| Arch Linux + NVIDIA RTX 2060 SUPER | Yes | nvidia-dkms available in extra | Low |
| nvidia-drm.modeset=1 | Yes | Standard NVIDIA configuration | Low |
| Hyprland + zwp_linux_dmabuf_v1 | Yes | Hyprland supports DMA-BUF on DRM/KMS | Medium (must verify after install) |
| Waydroid + binder | Yes | waydroid package available | Medium (binder module may need custom kernel) |
| Waydroid + ashmem | Maybe | memfd may replace ashmem | Medium (verify at runtime) |
| DMA-BUF import via nvidia-drm | Yes | DRM PRIME supported | Low |
| 4 GB VRAM limitation | Yes | Sufficient for 1080p buffers | Medium (limits buffer count/resolution) |
| MAI Rust bridge on Arch | Yes | Rust 1.99.1, wayland-client 0.30 | Low |
| MAI Android agent on Waydroid | Yes | Cross-compiled with NDK r27c | Medium (must verify AHardwareBuffer_getNativeHandle at runtime) |

## 7. Files Created

- `android/MAI_M3_11_LINUX_COMPATIBILITY.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase 4 (Installation Plan) and Phase 5 (Authorization Gate). All compatibility analysis is based on package repository research and hardware verification — no software was installed.
