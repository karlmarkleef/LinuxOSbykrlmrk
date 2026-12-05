# MAI M3.12 Phase M3.11-D — Arch Linux Deployment Design

**Status:** COMPLETE  
**Date:** 2026-11-20  
**Baseline status (M3.11):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase designs the Arch Linux deployment plan for the new `marklinux-main` VMware VM. All design values are proposed only — no Arch Linux installation, no package installation, and no system modification has been performed.

## 2. Proposed Deployment Components

| Component | Selection | Version | Source |
|-----------|-----------|---------|--------|
| Linux distribution | Arch Linux | Rolling (2026.11.01) | `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` |
| Kernel | Stock Arch `linux` | Latest from repos | Pacman |
| NVIDIA driver | `nvidia-dkms` | From Arch repos | Pacman (may not function in VM) |
| Wayland compositor | Hyprland | From Arch repos | Pacman |
| Android container | Waydroid | 1.6.3-1 from Arch repos | Pacman (evaluation only) |
| Android SDK tools | `android-tools` | From Arch repos | Pacman |
| MAI Android agent | Cross-compiled C++ | NDK r27c | Already built |
| Graphics stack | mesa, libglvnd, vulkan | From Arch repos | Pacman |
| Build tools | rust, cargo, cmake, ninja | From Arch repos | Pacman |
| Display manager | sddm or greetd | From Arch repos | Pacman |
| Bootloader | systemd-boot | From Arch repos | Pacman |

## 3. VMware Virtual Graphics Limitation

| Component | VMware Limitation | Impact on MAI |
|-----------|-------------------|---------------|
| GPU | VMware SVGA virtual graphics | No NVIDIA RTX 2060 SUPER passthrough |
| NVIDIA DRM | Not available in VM | No real NVIDIA DMA-BUF |
| GPU passthrough | Not configured | Cannot pass through physical NVIDIA GPU |
| Waydroid GPU acceleration | Limited by VMware SVGA | May not function correctly |
| DMA-BUF | Limited by VMware virtual graphics | Cannot test NVIDIA DMA-BUF |

**Critical:** VMware virtual graphics do **not** provide direct NVIDIA GPU access. The RTX 2060 SUPER is **not** visible to the VM. NVIDIA DMA-BUF support cannot be validated in the VM.

## 4. Proposed Installation Steps (Not Executed)

### Step 1: Verify VM Configuration

Verify `marklinux-install-test.vmx` can boot Arch Linux ISO:
- SATA CD-ROM 0 currently points to `marklinux-0.0.2_dev_201126_021.iso`
- May need to change to `archlinux-2026.11.01-x86_64.iso`
- Requires VM configuration modification (authorization required)

### Step 2: Boot from Arch Linux ISO

Boot the VM from the Arch Linux ISO via VMware firmware boot menu.

### Step 3: Partition VM Virtual Disk

```bash
# Inside Arch Linux live environment
lsblk                      # Identify VM virtual disk (likely /dev/sda)
fdisk /dev/sda             # Create GPT partition table
# Partition 1: 1 GB EFI (EF00)
# Partition 2: Remaining space, Linux filesystem (8300)
mkfs.fat -F32 /dev/sda1
mkfs.btrfs /dev/sda2
```

### Step 4: Mount and Install Base System

```bash
mount /dev/sda2 /mnt
mkdir /mnt/boot/efi
mount /dev/sda1 /mnt/boot/efi
pacstrap /mnt base base-devel linux linux-firmware networkmanager sudo vim git
genfstab -U /mnt >> /mnt/etc/fstab
arch-chroot /mnt
```

### Step 5: Configure Base System

```bash
ln -sf /usr/share/zoneinfo/UTC /etc/localtime
hwclock --systohc
echo "mai-linux" > /etc/hostname
# Configure locale, create user, set passwords
# Install and configure bootloader (systemd-boot)
bootctl install
# Configure nvidia-drm.modeset=1 kernel parameter (may not function in VM)
mkinitcpio -P
```

### Step 6: Install Graphics Stack

```bash
pacman -S mesa libglvnd vulkan-icd-loader hyprland wayland-protocols
# Configure Hyprland (~/.config/hypr/hyprland.conf)
# Configure user to start Hyprland on login
```

### Step 7: Install MAI Android Agent

```bash
# Cross-compile agent on Linux host with NDK r27c
# Transfer binary to VM (via scp, shared folder, or VMware tools)
# Configure socket path
# Launch agent
```

### Step 8: Install Waydroid (Evaluation Only)

```bash
pacman -S waydroid lxc android-tools dnsmasq python-gbinder libgbinder
# Kernel modules: binder_linux, ashmem_linux (may need custom kernel or AUR package)
waydroid container init
waydroid container start
```

**Waydroid in VMware:** Waydroid requires binder and ashmem kernel modules. In a VMware VM with Arch Linux kernel, these modules may need to be built or loaded. This is an evaluation — success is not guaranteed.

## 5. Compatibility Assessment (VMware Context)

| Component | Compatible | Evidence | Risk |
|-----------|-----------|----------|------|
| Arch Linux + VMware | Yes | Arch Linux officially supports VMware | Low |
| Hyprland + VMware SVGA | Yes | Hyprland runs on VMware SVGA | Medium (limited graphics performance) |
| Waydroid + VMware | Maybe | Waydroid requires binder + GPU acceleration | High (GPU passthrough not available) |
| NVIDIA DMA-BUF | No | No NVIDIA GPU passthrough to VM | High (cannot test NVIDIA DMA-BUF) |
| MAI agent + VMware | Yes | Agent is userspace C++, runs anywhere | Low |
| SCM_RIGHTS + VMware | Yes | Unix sockets work in VMware NAT | Low |

## 6. Files Created

- `android/MAI_M3_12_PHASE_D_INSTALLATION.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to.

## 7. Next Steps

1. Present Phases M3.11-A through M3.11-D to the user for review.
2. Upon authorization, proceed with VM modification and Arch Linux installation.
3. Test the full MAI pipeline inside the VM.
