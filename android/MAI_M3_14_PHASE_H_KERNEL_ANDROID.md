# MAI M3.14 Phase H — Kernel Requirements

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase identifies kernel requirements for running Android applications and DMA-BUF sharing in the MAI architecture. All analysis is based on kernel capability research; no kernel changes were made.

## 2. Required Kernel Capabilities

### 2.1 Mandatory Capabilities

| Capability | Config Option | Purpose | Status in WSL2 |
|------------|---------------|---------|----------------|
| Unix Domain Sockets | CONFIG_UNIX | Socket communication between agent and host | Available |
| DRM | CONFIG_DRM | Direct Rendering Manager | Available |
| DMA-BUF | CONFIG_DMA_BUF | Buffer sharing between processes | Available |
| User Namespaces | CONFIG_USER_NS | Container isolation | Available |
| Cgroups | CONFIG_CGROUPS | Resource control | Available |

### 2.2 Required for Android Container (Waydroid)

| Capability | Config Option | Purpose | Status in WSL2 |
|------------|---------------|---------|----------------|
| Binder IPC | CONFIG_ANDROID_BINDER_IPC | Android IPC | NOT AVAILABLE |
| Ashmem | CONFIG_ASHMEM | Android shared memory | NOT AVAILABLE |
| binderfs | CONFIG_ANDROID_BINDERFS | Binder filesystem | NOT AVAILABLE |

### 2.3 Optional but Recommended

| Capability | Config Option | Purpose | Status in WSL2 |
|------------|---------------|---------|----------------|
| DRM Prime | CONFIG_DRM_PRIME | DMA-BUF import/export | Available |
| DRM Atomic | CONFIG_DRM_ATOMIC | Atomic page flips | Unknown |
| DRM FB Helper | CONFIG_DRM_FB_HELPER | Framebuffer helper | Unknown |
| Virgl GPU | CONFIG_DRM_VIRGL_GPU | Virgl GPU passthrough | NOT AVAILABLE |
| NVIDIA DRM | CONFIG_DRM_NVIDIA | NVIDIA DRM driver | NOT AVAILABLE |

## 3. Kernel Configuration by Environment

### 3.1 WSL2 Kernel (Current)

| Capability | Status | Impact |
|------------|----------|--------|
| Unix Domain Sockets | Available | Socket communication works |
| DRM | Available | DMA-BUF import possible |
| DMA-BUF | Available | Buffer sharing works |
| Binder IPC | NOT Available | Waydroid cannot run |
| Ashmem | NOT Available | Waydroid cannot run |
| NVIDIA DRM | Not Available | No NVIDIA DMA-BUF |
| Virgl GPU | Not Available | No virgl acceleration |
| User Namespaces | Available | Container isolation works |

### 3.2 Native Linux (Proposed)

| Capability | Required | Status |
|------------|----------|--------|
| Unix Domain Sockets | Yes | Available |
| DRM | Yes | Available |
| DMA-BUF | Yes | Available |
| Binder IPC | Yes (for Waydroid) | Installable (dkms) |
| Ashmem | Yes (or memfd) | Installable (dkms) |
| NVIDIA DRM | Yes (for NVIDIA GPU) | Installable (nvidia-dkms) |
| User Namespaces | Yes | Available |
| Cgroups | Yes | Available |

## 4. Kernel Module Requirements for Waydroid

### 4.1 binder_linux

**Purpose:** Android IPC mechanism  
**Status:** Not in WSL2 kernel  
**Installation:** DKMS module or custom kernel  
**Package:** `binder-dkms` (AUR)

### 4.2 ashmem_linux

**Purpose:** Android shared memory  
**Status:** Not in WSL2 kernel  
**Installation:** DKMS module or custom kernel  
**Package:** `ashmem-dkms` (AUR)

### 4.3 Alternative: memfd

Modern Android (API 29+) uses `memfd_create()` instead of ashmem. This may reduce the need for ashmem kernel module.

## 5. DMA-BUF Capabilities

### 5.1 DMA-BUF Export (Android Side)

| Requirement | Status |
|-------------|----------|
| DMA-BUF subsystem | Available |
| DRM PRIME | Available |
| GBM | Available |
| AHardwareBuffer_getNativeHandle | Available (LLNDK) |

### 5.2 DMA-BUF Import (Host Side)

| Component | Status |
|-----------|----------|
| DRM device | Available (renderD128) |
| zwp_linux_dmabuf_v1 | Not available in WSLg |
| GBM | Available |
| EGL | Available |

## 6. Kernel Module Installation (Future)

When native Linux is installed:

```bash
# Install binder/ashmem DKMS modules
pacman -S binder-dkms ashmem-dkms

# Install NVIDIA driver
pacman -S nvidia-dkms nvidia-utils

# Enable nvidia-drm modeset
echo "options nvidia-drm modeset=1" > /etc/modprobe.d/nvidia.conf
mkinitcpio -P
```

## 7. Files Created

- `android/MAI_M3_14_PHASE_H_KERNEL_ANDROID.md` — this document

No source code changes in this phase.

## 8. Next Steps

Proceed to Phase M3.14-I — Security Model, to design the security architecture for Android application isolation.
