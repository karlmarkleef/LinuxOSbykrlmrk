# M4.18.4 — Graphics Dependency Audit

**Project:** Mark Linux / LEOS  
**Repository:** `H:\LinuxOSbykrlmrk`  
**Date:** 2026-12-06  
**Status:** AUDIT COMPLETE

---

## Executive Summary

The WSL build environment (Debian 13 "trixie") has most graphics runtime libraries installed, but **two critical development packages are missing**:

| Package | Status | Purpose |
|---------|--------|---------|
| `libgbm-dev` | ❌ **MISSING** | Generic Buffer Management API - development files |
| `libdrm-dev` | ❌ **MISSING** | Direct Rendering Manager - development files |
| `libgbm1` | ✅ Installed (25.0.7-2+deb13u1) | GBM runtime |
| `libdrm2` | ✅ Installed (2.4.124-2) | DRM runtime |
| `libwayland-dev` | ✅ Installed (1.23.1-3) | Wayland development files |
| `libegl-dev` | ✅ Installed | EGL development files |
| `libgles-dev` | ✅ Installed | GLES development files |
| `libvulkan-dev` | ✅ Installed | Vulkan development files |
| `wayland-protocols` | ✅ Installed (1.44-1) | Wayland protocol files |

---

## Environment Details

| Component | Version |
|-----------|---------|
| Distribution | Debian GNU/Linux 13 (trixie) |
| Kernel | 6.18.54.1-microsoft-standard-WSL2 |
| Rust | 1.89.0 (via rustup, project-scoped) |
| Cargo | 1.89.0 |
| pkg-config | Available |

---

## Installed Graphics Runtime Libraries

| Package | Version | Description |
|---------|---------|-------------|
| libgbm1 | 25.0.7-2+deb13u1 | GBM runtime |
| libdrm2 | 2.4.124-2 | DRM runtime |
| libdrm-amdgpu1 | 2.4.124-2 | AMD GPU DRM |
| libdrm-intel1 | 2.4.124-2 | Intel GPU DRM |
| libwayland-server0 | 1.23.1-3 | Wayland server runtime |
| libwayland-client0 | 1.23.1-3 | Wayland client runtime |
| libegl1 | 1.7.0-1+b2 | EGL runtime |
| libegl-mesa0 | 25.0.7-2+deb13u1 | EGL Mesa runtime |
| libgles2 | 1.7.0-1+b2 | GLESv2 runtime |
| libvulkan1 | 1.4.309.0-1 | Vulkan runtime |
| mesa-vulkan-drivers | 25.0.7-2+deb13u1 | Mesa Vulkan drivers |

---

## Installed Development Packages

| Package | Version | Description |
|---------|---------|-------------|
| libwayland-dev | 1.23.1-3 | Wayland development files |
| libegl-dev | 1.7.0-1+b2 | EGL development files |
| libegl1-mesa-dev | 25.0.7-2+deb13u1 | EGL Mesa development files |
| libgles-dev | 1.7.0-1+b2 | GLES development files |
| libvulkan-dev | 1.4.309.0-1 | Vulkan development files |
| wayland-protocols | 1.44-1 | Wayland protocol files |

---

## Missing Development Packages (CRITICAL)

| Package | Version (Expected) | Purpose |
|---------|-------------------|---------|
| **libgbm-dev** | 25.0.7-2+deb13u1 | GBM development headers & pkg-config |
| **libdrm-dev** | 2.4.124-2 | DRM development headers & pkg-config |

---

## pkg-config Verification

```bash
# Available
pkg-config --list-all | grep -E "vulkan|egl|gles|wayland|gbm|drm"
# Shows: vulkan, egl, glesv1_cm, wayland-client, wayland-egl, glesv2, wayland-cursor, wayland-server, wayland-protocols, wayland-scanner, gtk4-wayland

# Missing (no output)
pkg-config --list-all | grep -E "gbm|drm"
# No output - confirms libgbm-dev and libdrm-dev missing
```

---

## Linker Error from M4.18.3

```
= note: /usr/bin/ld: cannot find -lgbm: No such file or directory
```

This confirms `libgbm-dev` is the primary blocker for linking graphics-dependent crates.

---

## Required Actions

1. Install `libgbm-dev` (provides `libgbm.so` and `gbm.pc`)
2. Install `libdrm-dev` (provides `libdrm.so` and `drm.pc`)

Both packages are available in Debian 13 (trixie) main repository.

---

## Package Installation Plan

| Package | Command | Size | Disk Usage |
|---------|---------|------|------------|
| libgbm-dev | `apt install -y libgbm-dev` | ~200 KB | ~1 MB |
| libdrm-dev | `apt install -y libdrm-dev` | ~500 KB | ~2 MB |

**Total Download:** ~700 KB  
**Total Disk Usage:** ~3 MB

---

## Authorization Required

**STOP - EXPLICIT AUTHORIZATION REQUIRED**

Installing these packages will:
1. Download ~700 KB from Debian repositories
2. Install development headers and pkg-config files for GBM and DRM
3. Modify `/usr/include/`, `/usr/lib/x86_64-linux-gnu/pkgconfig/`
4. Not affect any runtime libraries (already present)
4. Not require WSL restart or kernel changes

**Please confirm authorization to proceed with installation.**