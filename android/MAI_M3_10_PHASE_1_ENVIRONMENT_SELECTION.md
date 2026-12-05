# MAI M3.10 Phase 1 — Environment Selection

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.9):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase evaluates the Linux environment options identified in Phase 0 and selects a recommended architecture for running MAI's real Android graphics pipeline.

No OS installation or system modification was performed during this phase. All analysis is based on the Phase 0 hardware audit.

## 2. Evaluation Criteria

| Criterion | Weight | Description |
|-----------|--------|-------------|
| Android Binder support | Critical | Waydroid requires binder kernel module |
| Waydroid compatibility | Critical | Android container runtime |
| NVIDIA DRM support | Critical | DMA-BUF export/import with NVIDIA GPU |
| Hyprland compatibility | Critical | Wayland compositor with linux-dmabuf_v1 |
| DMA-BUF interoperability | Critical | Cross-process buffer sharing |
| GPU acceleration | Critical | Hardware rendering |
| Performance | High | Frame latency, FPS |
| Installation complexity | Medium | Time and effort |
| Risk to Windows | High | Data safety |
| Long-term suitability | High | Sustainable development |

## 3. Option Analysis

### Option A: Native Linux dual-boot on PHYSICALDRIVE0 (Windows system disk)

| Factor | Assessment |
|-----------|-----------|
| Available space | C: has 11 GB free (insufficient) |
| Repartitioning | Required (shrink Windows) |
| Risk to Windows | Moderate (bootloader, EFI) |
| NVIDIA DRM | Yes (bare metal) |
| Waydroid | Yes |
| Hyprland | Yes |
| DMA-BUF | Yes |
| Installation complexity | High |
| **Verdict** | Not recommended — insufficient space, high risk |

### Option B: Dedicated Linux SSD on PHYSICALDRIVE1 (Lexar 256 GB)

| Factor | Assessment |
|-----------|-----------|
| Available space | 82 GB free on N: (NTFS) |
| Disk type | Internal SCSI SSD |
| Repartitioning | Required (reformat as Linux) |
| Risk to Windows | Low (separate physical disk) |
| NVIDIA DRM | Yes (bare metal) |
| Waydroid | Yes (with kernel modules) |
| Hyprland | Yes |
| DMA-BUF | Yes |
| Installation complexity | Medium |
| **Verdict** | **RECOMMENDED** — separate disk, sufficient capacity, low risk |

### Option C: Separate Linux on PHYSICALDRIVE2 (JMicron 500 GB External)

| Factor | Assessment |
|-----------|-----------|
| Available space | 122 GB free on H: |
| Disk type | External hard disk |
| Risk to Windows | Low |
| NVIDIA DRM | Yes |
| Waydroid | Yes |
| Performance | May be slower (external disk) |
| **Verdict** | Possible but Option B preferred (internal SSD faster) |

### Option D: Linux VM with GPU passthrough

| Factor | Assessment |
|-----------|-----------|
| KVM | /dev/kvm absent (WSL2 limitation) |
| QEMU | Not installed |
| GPU passthrough | Requires KVM + IOMMU |
| **Verdict** | BLOCKED — no KVM, no QEMU in WSL2 |

### Option E: Improved WSL2 environment

| Factor | Assessment |
|-----------|-----------|
| binder kernel module | Not available (Microsoft WSL2 kernel) |
| ashmem kernel module | Not available |
| NVIDIA driver | Not available in WSL2 |
| zwp_linux_dmabuf_v1 | Not advertised by WSLg |
| **Verdict** | BLOCKED — WSL2 kernel lacks Android graphics support |

## 4. Comparison Summary

| Option | Binder | Waydroid | NVIDIA DRM | Hyprland | DMA-BUF | Risk to Windows | Verdict |
|--------|--------|----------|------------|----------|---------|-----------------|---------|
| A: Dual-boot | Yes | Yes | Yes | Yes | Yes | Moderate | Not recommended |
| B: Dedicated SSD | Yes | Yes | Yes | Yes | Yes | Low | **RECOMMENDED** |
| C: External disk | Yes | Yes | Yes | Yes | Yes | Low | Possible |
| D: VM | No | No | No | No | No | None | BLOCKED |
| E: WSL2 | No | No | No | No | No | None | BLOCKED |

## 5. Recommended Architecture: Option B

**Dedicated Linux installation on PHYSICALDRIVE1 (Lexar 256 GB SSD)**

### Rationale

1. **Separate physical disk** — Zero risk to Windows system drive and bootloader
2. **Sufficient capacity** — 256 GB is adequate for Linux + Waydroid + Android SDK + MAI workspace
3. **Bare metal** — Full NVIDIA DRM, DMA-BUF, and Hyprland support
4. **Internal SSD** — Better performance than external disk (Option C)
5. **Reversible** — Disk can be reformatted back to NTFS without affecting Windows

### Required Software

| Component | Purpose |
|-----------|---------|
| Linux distribution | Arch Linux (consistent with WSL2 environment) |
| Linux kernel | With binder, ashmem, DRM, NVIDIA support |
| NVIDIA proprietary driver | nvidia-drm kernel module for DMA-BUF |
| Hyprland | Wayland compositor with linux-dmabuf_v1 |
| Waydroid | Android container runtime |
| Android SDK platform-tools | adb for device communication |
| NDK r27c | Already available, can be reused |

### Required Hardware

| Component | Status |
|-----------|--------|
| GPU | NVIDIA RTX 2060 SUPER (4 GB VRAM) — present |
| Disk | Lexar 256 GB SSD (PHYSICALDRIVE1) — present |
| RAM | 24 GB total — sufficient |
| CPU | AMD Ryzen 5 5600X — sufficient |

### Operations Requiring User Authorization

Per M3.10 safety rules, the following require explicit user approval:

1. **Reformat PHYSICALDRIVE1** — Currently NTFS (drive N:), needs Linux filesystem
2. **Install Linux OS** — New operating system installation
3. **Install NVIDIA proprietary drivers** — Kernel module installation
4. **Configure bootloader** — May modify EFI boot entries (not Windows bootloader itself)

No modifications will be made to:
- Windows bootloader
- EFI system partition on PHYSICALDRIVE0
- Secure Boot settings
- BIOS/UEFI configuration
- Any Windows partitions

## 6. Installation Steps (Prepared, Not Executed)

The following steps are prepared for execution after user authorization:

### Step 1: Reformat PHYSICALDRIVE1

```bash
# Identify the disk (already known: /dev/sdX where X is the Lexar SSD)
# Create GPT partition table
# Create EFI partition (512 MB, FAT32)
# Create root partition (remaining space, ext4 or btrfs)
# Create swap partition or swap file (optional, 24 GB RAM available)
```

### Step 2: Install Arch Linux

```bash
# Base installation
# Configure bootloader (systemd-boot or GRUB)
# Configure fstab
# Set hostname, locale, timezone
# Create user account
```

### Step 3: Install NVIDIA Drivers

```bash
pacman -S nvidia-dkms nvidia-utils nvidia-settings libnvidia-...
# Configure nvidia-drm.modeset=1 kernel parameter
# Rebuild initramfs
```

### Step 4: Install Hyprland

```bash
pacman -S hyprland wayland-protocols xorg-server-xwayland
# Configure Hyprland config file
```

### Step 5: Install Waydroid

```bash
pacman -S waydroid lxc android-tools
# Kernel modules: binder_linux, ashmem_linux (or modern alternatives)
# waydroid container init
# waydroid container start
```

### Step 6: Deploy MAI Android Agent

```bash
# Cross-compile agent with NDK r27c
# Push to Waydroid container
# Configure socket path
# Launch agent
```

### Step 7: Test Full Pipeline

1. Launch Android test application in Waydroid
2. Start MAI AndroidListener on Linux host
3. Launch MAI Android Agent in container
4. Verify FD transfer via SCM_RIGHTS
5. Verify DMA-BUF import into Hyprland
6. Verify frame presentation

## 7. Files Created

- `android/MAI_M3_10_PHASE_1_ENVIRONMENT_SELECTION.md` — this document

No source code changes in this phase.

## 8. Next Steps

1. Present this architecture recommendation to the user for approval.
2. Upon approval, proceed with Phase 2 (Kernel and Android Container Requirements).
3. Then proceed with Linux installation on PHYSICALDRIVE1.
