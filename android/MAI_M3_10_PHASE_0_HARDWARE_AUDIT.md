# MAI M3.10 Phase 0 — Hardware and Environment Audit

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.9):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This audit inspects the actual development machine to determine what Linux graphics environment can be established for MAI M3.10. It covers both the Windows host and the WSL2 subsystem.

Per the M3.10 safety rules, no installation, formatting, repartitioning, or system modification was performed during this audit. All operations were read-only.

## 2. Windows Host

### 2.1 System

| Component | Value | Source |
|-----------|-------|--------|
| OS | Microsoft Windows 11 IoT Enterprise LTSC Evaluation | `Get-ComputerInfo` |
| OS Build | 10.0.26100 | `Get-ComputerInfo` |
| Computer name | DESKTOP-VK88JP7 | `Get-ComputerInfo` |
| CPU | AMD Ryzen 5 5600X 6-Core Processor | `Get-ComputerInfo` |
| CPU threads | 12 (6 cores × 2 threads) | `lscpu` (WSL2) |
| RAM | 24 GB (25,671,438,336 bytes) | `Get-ComputerInfo` |
| Secure Boot | Could not determine (access denied) | `Confirm-SecureBootUEFI` |
| Hyper-V | Requires elevation to check | `Get-WindowsOptionalFeature` |
| Virtual Machine Platform | Requires elevation to check | `Get-WindowsOptionalFeature` |
| Windows Subsystem for Linux | Installed (WSL2) | `wsl --status` |

### 2.2 GPU

| Component | Value | Source |
|-----------|-------|--------|
| GPU | NVIDIA GeForce RTX 2060 SUPER | `Get-CimInstance Win32_VideoController` |
| Driver version | 32.0.16.2114 | `Get-CimInstance Win32_VideoController` |
| VRAM | 4 GB (4,293,918,720 bytes) | `AdapterRAM` property |
| Video mode | 1920 × 1080 | `VideoModeDescription` |

**Note:** Previously reported as 8 GB VRAM; actual is 4 GB. This affects DMA-BUF buffer size limits.

### 2.3 Storage

| Disk | Model | Size | Partitions | Mount | Free Space |
|------|-------|------|------------|-------|------------|
| PHYSICALDRIVE0 | KINGSTON OM8PCP3512F-AI1 | 512 GB | 7 | C: (Windows), D:, E:, F:, G: | C: 11 GB free, D: 14 GB free, E: 44 GB free, F: 793 MB free, G: 38 GB free |
| PHYSICALDRIVE1 | Lexar SSD NM620 256GB | 256 GB | 1 | N: | 82 GB free |
| PHYSICALDRIVE2 | JMicron Generic SCSI Disk | 500 GB | 2 | H: | 122 GB free |

All drives are NTFS. No unallocated space available on any drive without repartitioning (requires user authorization).

## 3. WSL2 Subsystem (MarkLinuxArchBuild)

### 3.1 System

| Component | Value | Source |
|-----------|-------|--------|
| Distribution | Arch Linux (rolling), IMAGE_VERSION 2026.11.01 | `/etc/os-release` |
| Kernel | 6.18.54.1-microsoft-standard-WSL2 | `uname -a` |
| Virtualization type | WSL2 | `systemd-detect-virt` |
| RAM allocated to WSL2 | 15 GiB | `free -h` |
| Disk available | 899 GiB on `/` | `df -h` |
| CPU visible to WSL2 | 12 threads (AMD Ryzen 5 5600X) | `lscpu` |
| User namespaces | enabled (max_user_namespaces=64397, `unshare -U` OK) | `/proc/sys/user/max_user_namespaces` |
| Seccomp | disabled (0) | `/proc/self/status` |

### 3.2 Kernel Configuration (relevant items)

| Config | Value | Significance |
|--------|-------|--------------|
| CONFIG_NAMESPACES | y | Namespaces enabled |
| CONFIG_USER_NS | y | User namespaces enabled |
| CONFIG_CGROUPS | y | Control groups enabled |
| CONFIG_DRM | y | DRM subsystem enabled |
| CONFIG_DRM_VGEM | y | Virtual GEM driver |
| CONFIG_DRM_ACCEL | not set | No DRM accel |
| CONFIG_DRM_AMDGPU | not set | No AMD GPU driver |
| CONFIG_DRM_I915 | not set | No Intel GPU driver |
| CONFIG_DRM_NVIDIA | not set | No NVIDIA DRM driver |
| CONFIG_DRM_VIRTIO_GPU | not set | No virtio GPU driver |
| CONFIG_ANDROID_BINDER_IPC | not set | **No binder IPC** |
| CONFIG_ASHMEM | not set | **No ashmem** |
| CONFIG_KVM | m | KVM available as module |
| CONFIG_KVM_AMD | m | KVM AMD available as module |
| CONFIG_KVM_INTEL | m | KVM Intel available as module |
| CONFIG_VIRTIO_GPU | not set | No virtio GPU |

### 3.3 Device Nodes

| Device | Path | Status |
|--------|------|--------|
| DRM card | /dev/dri/card0 | Present |
| DRM render node | /dev/dri/renderD128 | Present |
| NVIDIA device | /dev/nvidia* | **Absent** |
| Binder | /dev/binder* | **Absent** |
| Ashmem | /dev/ashmem | **Absent** |
| KVM | /dev/kvm | **Absent** |

### 3.4 Kernel Module Status

| Module | `modprobe` result | Notes |
|--------|------------------|-------|
| binder_linux | FATAL: not found | Not installed |
| binder | FATAL: not found | Not installed |
| ashmem_linux | FATAL: not found | Not installed |
| ashmem | not attempted | Implied failure |
| KVM modules | not loaded | CONFIG_KVM=m but not loaded |

Kernel headers are present at `/lib/modules/6.18.54.1-microsoft-standard-WSL2/build`, so out-of-tree modules could theoretically be built, but building/loading kernel modules requires user authorization per M3.10 safety rules.

### 3.5 Graphics / Wayland

| Component | Value | Status |
|-----------|-------|--------|
| WAYLAND_DISPLAY | wayland-0 | Present (WSLg) |
| XDG_RUNTIME_DIR | /mnt/wslg/runtime-dir | Present |
| Wayland socket | Present (owned by `builder`) | WSLg compositor |
| Local compositor binary | None | No hyprland, weston, kwin_wayland, mutter, wayfire, labwc |
| zwp_linux_dmabuf_v1 | Not advertised | From M3.6 probe: `has_linux_dmabuf=false`, 0 formats |
| DRM driver | Microsoft Basic Render Driver | PCI: d83b:00:00.0 (paravirtualized) |
| NVIDIA DRM | Not available | /dev/nvidia* absent |

### 3.6 Virtualization

| Component | Value | Status |
|-----------|-------|--------|
| KVM device | /dev/kvm | **Absent** |
| QEMU | Not installed | `which qemu-system-x86_64` → not found |
| libvirt | Not installed | Not found |
| virt-manager | Not installed | Not found |
| Nested virtualization | Not available | No /dev/kvm |
| CPU virtualization flags | No vmx/svm visible | WSL2 guest |

### 3.7 Installed Packages (relevant)

| Package | Version |
|-----------|---------|
| libdrm | 2.4.134-1 |
| mesa | 1:26.2.7-1 |
| vulkan-icd-loader | 1.4.363.0-1 |
| wayland | 1.26.0-1 |
| linux-firmware-nvidia | 20261019-1 |

### 3.8 Android Toolchain

| Component | Value | Status |
|-----------|-------|--------|
| NDK | r27c (27.2.12479018) | Present at /home/workspace/tools/android-ndk-r27c |
| NDK clang | 18.0.3 | Present |
| adb | Not installed | Not found |
| fastboot | Not installed | Not found |
| Java/JDK | Not installed | Not found |
| cmake | Not installed | Not found |
| ninja | Not installed | Not found |

### 3.9 WSL2 Distributions

| Distribution | State | Version |
|--------------|-------|---------|
| Debian-Recovered | Stopped | 2 |
| MarkLinuxArchBuild | Running | 2 |
| MarkLinuxBuildTools | Stopped | 2 |

Default distribution: Debian-Recovered

## 4. Capability Assessment

### 4.1 Available (can be used now)

| Capability | Evidence |
|------------|----------|
| Rust toolchain | rustc 1.99.1, cargo 1.99.1 |
| NDK r27c cross-compilation | Verified for aarch64 and x86_64 Android |
| MAI Rust workspace | 139 tests passing |
| DRM render node | /dev/dri/renderD128 present |
| Wayland socket | wayland-0 present |
| User namespaces | functional |
| Disk space | 899 GB available on WSL2 root |

### 4.2 Unavailable (blockers)

| Capability | Evidence | Impact |
|------------|----------|--------|
| Android container | No Waydroid, no LXC, no adb | Cannot run Android agent |
| binder kernel module | CONFIG_ANDROID_BINDER_IPC not set, modprobe fails | Waydroid cannot run |
| ashmem kernel module | CONFIG_ASHMEM not set, modprobe fails | Waydroid cannot run |
| KVM | /dev/kvm absent | No VM acceleration |
| QEMU | Not installed | No VM emulation |
| NVIDIA driver in WSL2 | /dev/nvidia* absent, nvidia-smi fails | No NVIDIA DRM |
| Local Wayland compositor | None installed | No Hyprland/weston |
| zwp_linux_dmabuf_v1 | Not advertised by WSLg | No DMA-BUF import |
| Java/JDK | Not installed | No Android SDK tooling |

### 4.3 Untested (requires environment change)

| Capability | Reason |
|------------|--------|
| NVIDIA DRM on bare metal | No bare-metal Linux installed |
| Waydroid on native Linux | No native Linux installed |
| Hyprland on native Linux | No native Linux installed |
| DMA-BUF import | No compositor + no DMA-BUF fd source |
| First Android frame | Full pipeline not available |

## 5. Possible Linux Deployment Options

Based on the hardware audit, the following deployment options exist:

### Option A: Native Linux dual-boot on PHYSICALDRIVE0 (Windows system disk)

| Factor | Assessment |
|-----------|-----------|
| Available space | C: has 11 GB free (insufficient for Linux + Waydroid) |
| Repartitioning required | Yes (shrink Windows partition) |
| Risk to Windows | Moderate (bootloader, EFI modifications) |
| Authorization required | Yes (disk modification) |
| NVIDIA DRM | Yes (bare metal) |
| Waydroid | Yes (if kernel supports binder) |
| Hyprland | Yes |
| **Verdict** | Possible but requires user authorization and sufficient space |

### Option B: Dedicated Linux SSD on PHYSICALDRIVE1 (Lexar 256 GB)

| Factor | Assessment |
|-----------|-----------|
| Available space | N: has 82 GB free (NTFS, would need reformatting) |
| Disk is | External/removable media |
| Risk to Windows | Low (separate physical disk) |
| Authorization required | Yes (disk modification) |
| NVIDIA DRM | Yes (bare metal) |
| Waydroid | Yes |
| Hyprland | Yes |
| **Verdict** | Recommended — separate disk, low risk to Windows |

### Option C: Separate Linux on PHYSICALDRIVE2 (JMicron 500 GB External)

| Factor | Assessment |
|-----------|-----------|
| Available space | H: has 122 GB free |
| Disk is | External hard disk (may be slower) |
| Risk to Windows | Low |
| Authorization required | Yes |
| **Verdict** | Possible but external disk may be slower |

### Option D: Linux VM with GPU passthrough

| Factor | Assessment |
|-----------|-----------|
| KVM | /dev/kvm absent |
| QEMU | Not installed |
| GPU passthrough | Requires KVM + IOMMU + NVIDIA driver |
| **Verdict** | BLOCKED — no KVM, no QEMU |

### Option E: Improved WSL2 environment

| Factor | Assessment |
|-----------|-----------|
| binder kernel module | Not available (WSL2 kernel is Microsoft's) |
| ashmem kernel module | Not available |
| /dev/kvm | Absent |
| NVIDIA driver | Absent in WSL2 |
| zwp_linux_dmabuf_v1 | Not advertised by WSLg |
| **Verdict** | BLOCKED — WSL2 kernel lacks required Android graphics support |

## 6. Recommended Architecture

**Option B (Dedicated Linux SSD on PHYSICALDRIVE1)** is recommended:

- Separate physical disk from Windows → low risk
- 256 GB capacity → sufficient for Linux + Waydroid + Android toolchain
- Bare metal → full NVIDIA DRM, DMA-BUF, Hyprland support
- No repartitioning of Windows system disk required
- Can be removed without affecting Windows

This requires user authorization to:
1. Reformat PHYSICALDRIVE1 (currently NTFS, single partition N:)
2. Install a Linux distribution (e.g., Arch Linux)
3. Install NVIDIA proprietary drivers
4. Install Hyprland
5. Install Waydroid

## 7. Files Created

- `android/MAI_M3_10_PHASE_0_HARDWARE_AUDIT.md` — this document

No source code changes in this phase.

## 8. Next Steps

1. Write Phase 1 (Environment Selection) comparing options in detail.
2. Present the recommended architecture to the user for approval.
3. Upon approval, proceed with Linux installation on PHYSICALDRIVE1.
4. Install NVIDIA drivers, Hyprland, Waydroid.
5. Deploy MAI Android Agent and test the full pipeline.
