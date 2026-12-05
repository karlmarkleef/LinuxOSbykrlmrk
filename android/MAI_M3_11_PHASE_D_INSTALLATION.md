# MAI M3.11 Phase M3.11-D — Linux Deployment Plan

**Status:** COMPLETE (PLANNED, NOT EXECUTED)  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

This phase prepares a non-destructive installation plan for deploying Arch Linux + Hyprland + MAI Android Agent inside a VMware Workstation VM. No installation, formatting, or disk modification is performed during this phase.

All operations requiring user authorization are explicitly identified.

## 2. Deployment Architecture

```
Windows 11 IoT LTSC
    |
    +-- H:\LinuxOSbykrlmrk
            |
            +-- MAI
            |     +-- VMs
            |     +-- Agent
            |     +-- Documentation
            |
            +-- Source
            +-- Build
            +-- Installer
            +-- Configuration

VMware Workstation
    |
    +-- marklinux-install-test
            |
            +-- Arch Linux (guest OS)
            +-- Hyprland (Wayland compositor)
            +-- MAI Agent (cross-compiled C++)
            +-- Waydroid (evaluation only)
```

## 3. Proposed Deployment Components

| Component | Selection | Version | Source |
|-----------|-----------|---------|--------|
| Linux distribution | Arch Linux | Rolling (2026.11.01 ISO) | `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` |
| Kernel | Stock Arch `linux` | Latest from repos | Pacman |
| NVIDIA driver | `nvidia-dkms` | From Arch repos | Pacman |
| NVIDIA kernel parameter | `nvidia-drm.modeset=1` | Kernel cmdline | Config file |
| Wayland compositor | Hyprland | From Arch repos | Pacman |
| Android container | Waydroid | 1.6.3-1 from Arch repos | Pacman |
| Android SDK tools | `android-tools` | From Arch repos | Pacman |
| MAI Android agent | Cross-compiled C++ | NDK r27c | Already built |
| Graphics stack | mesa, libglvnd, vulkan | From Arch repos | Pacman |
| Build tools | rust, cargo, cmake, ninja | From Arch repos | Pacman |

## 4. Disk Installation Target

### 4.1 Target Disk

| Field | Value |
|-------|-------|
| Physical disk | PHYSICALDRIVE1 — NOT USED (VMware virtual disk instead) |
| VM virtual disk | `marklinux-install-test.vmdk` (split, ~13 GB allocated) |
| VM location | `H:\LinuxOSbykrlmrk\tools\marklinux-install-test.vmx` |
| Proposed VM storage | `H:\LinuxOSbykrlmrk\MAI\VMs\` (directory does not exist) |

**No physical disk formatting or modification.** All Linux installation occurs inside the VMware virtual disk.

### 4.2 Proposed VM Virtual Disk Layout

| Partition | Size | Type | Mount Point | Filesystem |
|-----------|------|------|-------------|------------|
| Partition 1 | 512 MB | EFI System | /boot/efi | FAT32 |
| Partition 2 | Remaining (~12+ GB) | Linux filesystem | / | ext4 or btrfs |

**Note:** The existing virtual disk (`marklinux-install-test.vmdk`) is split into 26 segments of 512 KB each plus a final 128 KB segment. The actual virtual disk capacity needs to be verified from the .vmdk descriptor file.

## 5. EFI/Bootloader Plan

| Component | Plan |
|-----------|------|
| EFI partition | New 512 MB FAT32 partition on VM virtual disk |
| Bootloader | systemd-boot (simpler) or GRUB |
| Windows EFI | **NOT MODIFIED** — PHYSICALDRIVE0 EFI partition untouched |
| Boot selection | VMware firmware boot menu (select VM to boot) |
| Windows bootloader | **PRESERVED** — not modified |

**Windows preservation:** The Windows system on PHYSICALDRIVE0 is completely isolated from the VM. The VM uses a virtual disk on H: drive. No changes to Windows bootloader, EFI partition, or Windows data.

## 6. Installation Steps (Prepared, Not Executed)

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
# Partition 1: 512 MB EFI (EF00)
# Partition 2: Remaining space, Linux filesystem (8300)
mkfs.fat -F32 /dev/sda1
mkfs.ext4 /dev/sda2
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
# Configure nvidia-drm.modeset=1 kernel parameter
mkinitcpio -P
```

### Step 6: Install NVIDIA Drivers

```bash
pacman -S nvidia-dkms nvidia-utils nvidia-settings libglvnd
# Add nvidia-drm.modeset=1 to kernel cmdline
# Rebuild initramfs
mkinitcpio -P
```

**Note:** In VMware, NVIDIA GPU passthrough is NOT available. The VM uses VMware SVGA virtual graphics. NVIDIA drivers may not function as expected in the VM. This is a known limitation — see Section 8.

### Step 7: Install Hyprland

```bash
pacman -S hyprland wayland-protocols xorg-server-xwayland seatd
# Configure Hyprland (~/.config/hypr/hyprland.conf)
# Configure user to start Hyprland on login
```

### Step 8: Install Waydroid (Evaluation Only)

```bash
pacman -S waydroid lxc android-tools dnsmasq python-gbinder libgbinder
# Kernel modules: binder_linux, ashmem_linux (may need custom kernel or AUR)
waydroid container init
waydroid container start
```

**Waydroid in VMware:** Waydroid requires binder and ashmem kernel modules. In a VMware VM with Arch Linux kernel, these modules may need to be built or loaded. This is an evaluation — success is not guaranteed.

### Step 9: Deploy MAI Android Agent

```bash
# Cross-compile agent on Linux host with NDK r27c
# Transfer binary to VM (via scp, shared folder, or VMware tools)
# Configure socket path
# Launch agent
```

### Step 10: Test Full Pipeline

1. Launch Android test application in Waydroid (if Waydroid works)
2. Start MAI AndroidListener on Linux host
3. Launch MAI Android Agent in VM
4. Verify FD transfer via SCM_RIGHTS
5. Verify DMA-BUF import into Hyprland
6. Verify frame presentation

## 7. VMware Limitations (Important)

| Component | VMware Limitation | Impact on MAI |
|-----------|-------------------|---------------|
| GPU | VMware SVGA virtual graphics (not NVIDIA RTX 2060 SUPER) | No real NVIDIA DRM, no real DMA-BUF from NVIDIA GPU |
| GPU passthrough | Not available (not configured) | Cannot pass through physical NVIDIA GPU to VM |
| Waydroid GPU acceleration | Limited by VMware SVGA | Waydroid may not function correctly without GPU passthrough |
| DMA-BUF | Limited by VMware virtual graphics | DMA-BUF import/export may not work as on bare metal |

**Critical limitation:** VMware virtual graphics do **not** provide the same capabilities as direct NVIDIA GPU access. The RTX 2060 SUPER is **not** accessible from the VM. NVIDIA DMA-BUF support cannot be validated in the VM.

**Waydroid in VMware:** Waydroid requires binder and ashmem kernel modules and GPU acceleration for graphics. In a VMware VM without GPU passthrough, Waydroid may start but graphics will not be accelerated. This is an evaluation — success is not guaranteed.

## 8. Compatibility Assessment (VMware Context)

| Component | Compatible | Evidence | Risk |
|-----------|-----------|----------|------|
| Arch Linux + VMware | Yes | Arch Linux officially supports VMware | Low |
| Hyprland + VMware SVGA | Yes | Hyprland runs on VMware SVGA | Medium (limited graphics performance) |
| Waydroid + VMware | Maybe | Waydroid requires binder + GPU acceleration | High (GPU passthrough not available) |
| NVIDIA DMA-BUF | No | No NVIDIA GPU passthrough to VM | High (cannot test NVIDIA DMA-BUF) |
| MAI agent + VMware | Yes | Agent is userspace C++, runs anywhere | Low |
| SCM_RIGHTS + VMware | Yes | Unix sockets work in VMware NAT | Low |

## 9. Files Created

- `android/MAI_M3_11_PHASE_D_INSTALLATION.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to.

## 10. Authorization Gates

The following operations **require explicit user authorization**:

| # | Operation | Description |
|---|-----------|-------------|
| 1 | Modify VMX configuration | Change CD-ROM ISO, vCPU, RAM, etc. |
| 2 | Boot VM from Arch Linux ISO | Starts installation process |
| 3 | Partition VM virtual disk | Creates partitions on virtual disk |
| 4 | Install Arch Linux | Installs OS onto VM virtual disk |
| 5 | Install NVIDIA drivers | Kernel module installation |
| 6 | Install Hyprland | Wayland compositor installation |
| 7 | Install Waydroid | Android container runtime installation |
| 8 | Deploy MAI agent | Cross-compiled agent deployment |
| 9 | Create new VM | Alternative to reusing existing VM |
| 10 | Move VM files | From `H:\LinuxOSbykrlmrk\tools\` to `H:\LinuxOSbykrlmrk\MAI\VMs\` |

**Physical disk formatting remains prohibited regardless of authorization.**

## 11. Files Created

- `android/MAI_M3_11_PHASE_D_INSTALLATION.md` — this document

No source code changes. No disks were formatted, repartitioned, or written to.

## 12. Next Steps

1. Present Phases M3.11-A through M3.11-D to the user for review.
2. Upon authorization, proceed with VM modification and Arch Linux installation.
3. Test the full MAI pipeline inside the VM.
