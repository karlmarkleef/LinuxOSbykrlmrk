# MAI M3.10 Phase 2 — Kernel and Android Container Requirements

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.9):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase researches the kernel requirements for running Waydroid on the selected Linux environment (Option B: dedicated Linux SSD on PHYSICALDRIVE1). It covers binder, binderfs, ashmem alternatives, namespaces, cgroups, SELinux, LXC, networking, and Android shared memory.

No kernel modifications were performed during this phase. All analysis is based on Waydroid documentation and kernel configuration research.

## 2. Waydroid Kernel Requirements

Waydroid 1.6.x requires the following kernel features:

| Requirement | Minimum Kernel | Notes |
|-------------|---------------|-------|
| Binder IPC | 4.4+ | `CONFIG_ANDROID_BINDER_IPC` |
| binderfs | 4.4+ | `CONFIG_ANDROID_BINDERFS` |
| Ashmem (optional) | 4.4+ | `CONFIG_ASHMEM` — newer Waydroid may use memfd instead |
| User namespaces | 3.8+ | `CONFIG_USER_NS` |
| cgroups v1 or v2 | 2.6+ | `CONFIG_CGROUPS` |
| LXC | 1.0+ | Container runtime |
| Network namespace | 3.8+ | `CONFIG_NET_NS` |
| Mount namespace | 3.8+ | `CONFIG_MOUNT_NS` |
| DRM | 2.6+ | Graphics |
| DMA-BUF | 3.3+ | Buffer sharing |

### Current WSL2 Kernel Status

| Requirement | WSL2 Kernel (6.18.54.1) | Status |
|-------------|------------------------|--------|
| Binder IPC | `CONFIG_ANDROID_BINDER_IPC` not set | **MISSING** |
| binderfs | Not configured | **MISSING** |
| Ashmem | `CONFIG_ASHMEM` not set | **MISSING** |
| User namespaces | `CONFIG_USER_NS=y` | OK |
| cgroups | `CONFIG_CGROUPS=y` | OK |
| DRM | `CONFIG_DRM=y` | OK |
| DMA-BUF | Implicitly available | OK |

### Native Linux Kernel Status (to be installed)

The Linux kernel to be installed on PHYSICALDRIVE1 must have:
- `CONFIG_ANDROID_BINDER_IPC=y` or `=m` (binder_linux module)
- `CONFIG_ANDROID_BINDERFS=y` or `=m` (binderfs)
- `CONFIG_ASHMEM=y` or `=m` (ashmem, if required by Waydroid version)
- `CONFIG_USER_NS=y`
- `CONFIG_CGROUPS=y`

## 3. Binder vs Ashmem — Critical Analysis

### 3.1 Binder

Binder is Android's IPC mechanism. Waydroid uses binder for communication between Android system services (SurfaceFlinger, ActivityManager, etc.) and the container.

- Kernel module: `binder_linux` (modern) or `binder` (legacy)
- Device node: `/dev/binder`, `/dev/vndbinder`, `/dev/hwbinder`
- Filesystem: `binderfs` (can be mounted at `/dev/binderfs`)

### 3.2 Ashmem

Ashmem (Android Shared Memory) was historically used for shared memory between Android processes.

- Kernel module: `ashmem_linux`
- Device node: `/dev/ashmem`

### 3.3 Modern Alternative: memfd

Newer Android versions and Waydroid releases have moved away from ashmem in favor of `memfd_create()` (Linux native anonymous shared memory). This means:

- Waydroid 1.6.x may work without ashmem if it uses memfd
- The `ashmem_linux` kernel module may not be strictly required

### 3.4 Recommendation

**Install both binder_linux and ashmem_linux kernel modules** to maximize compatibility with Waydroid 1.6.x. If ashmem proves unnecessary at runtime, it can be left unloaded.

## 4. Kernel Module Availability

### 4.1 WSL2 Kernel (Current)

| Module | Config | Status | Action |
|--------|--------|--------|--------|
| binder_linux | Not set | Not available | Requires kernel rebuild or out-of-tree module |
| ashmem_linux | Not set | Not available | Requires kernel rebuild or out-of-tree module |
| Kernel headers | Present | Available | Out-of-tree build possible (requires authorization) |

### 4.2 Native Linux (Arch Linux on PHYSICALDRIVE1)

| Module | Source | Status |
|--------|--------|--------|
| binder_linux | `android-tools` or `dkms` package | Installable via pacman |
| ashmem_linux | `dkms` or AUR package | Installable via pacman/AUR |
| Kernel | Arch Linux kernel | Has binder config options |

Arch Linux provides:
- `android-tools` package (adb, fastboot)
- `waydroid` package (includes waydroid-container, waydroid-session)
- `linux` or `linux-zen` kernel (may include binder config)

If the stock Arch kernel doesn't include binder, options:
1. Use `linux-android` kernel from AUR
2. Build custom kernel with binder config
3. Use dkms binder module

## 5. Android Container Namespaces

Waydroid uses LXC (Linux Containers) to isolate the Android system. Required namespace support:

| Namespace | Config | Current WSL2 | Native Linux |
|-----------|--------|--------------|--------------|
| User | `CONFIG_USER_NS` | y | y |
| Mount | `CONFIG_MOUNT_NS` | y | y |
| Network | `CONFIG_NET_NS` | y | y |
| PID | `CONFIG_PID_NS` | y | y |
| IPC | `CONFIG_IPC_NS` | y | y |
| UTS | `CONFIG_UTS_NS` | y | y |
| Cgroup | `CONFIG_CGROUPS` | y | y |

All namespace support is available on both WSL2 and native Linux.

## 6. SELinux

Waydroid runs Android in a container with SELinux policies. On the host:

- If SELinux is enforcing, it may interfere with container operations
- If SELinux is disabled/permissive, Waydroid runs more easily

Current WSL2: SELinux not compiled (`-SELINUX` in systemd build flags)
Native Linux: Arch Linux typically has SELinux disabled by default

**No SELinux changes required.**

## 7. LXC

Waydroid uses LXC for container management.

| Component | WSL2 | Native Linux |
|-----------|------|--------------|
| LXC | Not installed | Installable via `pacman -S lxc` |
| LXC templates | Not available | Installable |
| LXC network bridge | Not available | Configurable |

## 8. Network Configuration

Waydroid creates a network namespace for the Android container. Required:

| Component | Status |
|-----------|--------|
| Network namespace | Available |
| veth pairs | Available on native Linux |
| Bridge interface | Configurable on native Linux |
| NAT/masquerade | Configurable on native Linux |
| DNS forwarding | Configurable |

Waydroid handles most of this automatically via `waydroid-container`.

## 9. Android Shared Memory

Waydroid allocates shared memory for graphics buffers. Options:

| Mechanism | Kernel requirement | Status |
|-----------|-------------------|--------|
| ashmem | `CONFIG_ASHMEM` | Not in WSL2, installable on native Linux |
| memfd | `CONFIG_MEMFD_CREATE` (3.17+) | Available on modern kernels |

Modern Waydroid (1.6.x) uses memfd where possible, reducing the ashmem dependency.

## 10. Graphics Requirements for Waydroid

| Component | Requirement |
|-----------|-------------|
| DRM | Kernel DRM subsystem |
| DMA-BUF | Kernel DMA-BUF support |
| GPU driver | NVIDIA proprietary (nvidia-drm) |
| Wayland compositor | Hyprland with linux-dmabuf_v1 |
| Vulkan/ICD | vulkan-icd-loader (already installed in WSL2) |

Native Linux on PHYSICALDRIVE1 can satisfy all of these.

## 11. Files Created

- `android/MAI_M3_10_PHASE_2_KERNEL_ANDROID.md` — this document

No source code changes in this phase.

## 12. Next Steps

1. Present this document to the user along with Phase 0 and Phase 1 for approval.
2. Upon approval, proceed with Linux installation on PHYSICALDRIVE1.
3. Install kernel with binder support (or build out-of-tree modules).
4. Install Waydroid and verify Android container boots.
5. Proceed to Phase 3 (Hyprland Environment).
