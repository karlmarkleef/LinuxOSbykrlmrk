# MAI M3.14 Phase M3.14-D — Linux Deployment Plan

**Status:** COMPLETE (PLANNED, NOT EXECUTED)  
**Date:** 2026-11-20  
**Baseline status (M3.13):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Prepare a non-destructive installation plan for deploying Arch Linux + Hyprland + MAI Android Agent inside a VMware Workstation VM. No installation, formatting, or disk modification is performed during this phase. All operations requiring user authorization are explicitly identified.

## 2. Deployment Architecture

```
Windows 11 IoT LTSC
    |
    +-- H:\LinuxOSbykrlmrk
            |
            +-- MAI
            |     +-- VMs
            |     |     +-- marklinux-main\
            |     |     |     +-- marklinux-main.vmx
            |     |     |     +-- marklinux-main.vmdk
            |     |     |     +-- marklinux-main.nvram
            |     |     |     +-- marklinux-main.vmxf
            |     |     |     +-- marklinux-main.vmsd
            |     |     |     +-- marklinux-main-*.log
            |     |
            |     +-- Agent
            |     +-- Documentation
            |
            +-- Source
            +-- Build
            +-- Installer
            +-- Configuration

VMware Workstation
    |
    +-- marklinux-main
            |
            +-- Arch Linux (guest OS)
            +-- Hyprland (Wayland compositor)
            +-- MAI Agent (cross-compiled C++)
            +-- Waydroid (evaluation only)
```

## 3. Proposed Deployment Components

| Component | Selection | Version | Source |
|-----------|-----------|---------|--------|
| Linux distribution | Arch Linux (rolling) | 2026.11.01 | `H:\LinuxOSbykrlmrk\builds\cache\archlinux-2026.11.01-x86_64.iso` |
| Kernel | Stock Arch `linux` | Latest from repos | Pacman |
| NVIDIA driver | `nvidia-dkms` + `nvidia-utils` | From Arch repos | Pacman |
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
| VM virtual disk | `marklinux-main.vmdk` (growable, 100 GB max) |
| VM location | `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx` |

**No physical disk formatting or modification.** All Linux installation occurs inside the VMware virtual disk.

### 4.2 Proposed VM Virtual Disk Layout

| Partition | Size | Type | Mount Point | Filesystem |
|-----------|------|------|-------------|------------|
| Partition 1 | 1 GB | EFI System (FAT32) | /boot/efi | FAT32 |
| Partition 2 | Remaining (~99 GB) | Linux filesystem | / | Btrfs |

**Note:** The existing virtual disk (`marklinux-main.vmdk`) is growable (thin provisioned). The actual allocated size is 13,172,736 bytes (~13 MB), but the maximum capacity is 100 GB. Arch Linux base installation typically requires 2-4 GB, with additional packages potentially requiring 10-20 GB more. The 100 GB maximum is more than sufficient.

## 5. EFI/Bootloader Plan

| Component | Plan |
|-----------|------|
| EFI partition | New 512 MB FAT32 partition on VM virtual disk |
| Bootloader | systemd-boot (simpler) or GRUB |
| Windows EFI | **NOT MODIFIED** — PHYSICALDRIVE0 EFI partition untouched |
| Boot selection | VMware firmware boot menu (select VM to boot) |
| Windows bootloader | **PRESERVED** — not modified |

**Windows preservation:** The Windows system on PHYSICALDRIVE0 is completely isolated from the VM. The VM uses a virtual disk on H: drive. No changes to Windows bootloader, EFI partition, or Windows data.

## 6. Package Installation Plan

### 6.1 Base System

| Package | Purpose |
|---------|---------|
| `base` | Minimal Arch Linux base |
| `base-devel` | Build tools (gcc, make, etc.) |
| `linux` | Stock Arch Linux kernel |
| `linux-firmware` | Firmware blobs |
| `networkmanager` | Network management |
| `sudo` | Privilege escalation |
| `vim` or `nano` | Text editor |
| `git` | Version control |

### 6.2 Graphics Stack

| Package | Purpose |
|---------|---------|
| `nvidia-dkms` | NVIDIA proprietary kernel module (builds nvidia-drm.ko) |
| `nvidia-utils` | NVIDIA userspace libraries (libGL, libEGL) |
| `nvidia-settings` | NVIDIA configuration tool |
| `libglvnd` | OpenGL dispatch library |
| `mesa` | Mesa graphics library (GBM, Vulkan) |
| `vulkan-icd-loader` | Vulkan ICD loader |
| `wayland` | Wayland libraries |
| `wayland-protocols` | Wayland protocol definitions |
| `hyprland` | Wayland compositor |
| `xorg-server-xwayland` | X11 compatibility (optional) |
| `seatd` | Seat management (without systemd-logind) |
| `dbus` | D-Bus message bus |

### 6.3 Android Container

| Package | Purpose |
|---------|---------|
| `waydroid` | Android container runtime (1.6.3-1) |
| `lxc` | Linux containers |
| `android-tools` | adb, fastboot |
| `dnsmasq` | Container networking |
| `python-gbinder` | Binder Python bindings |
| `libgbinder` | Binder library |

### 6.4 Development Tools

| Package | Purpose |
|---------|---------|
| `rust` | Rust toolchain |
| `cargo` | Rust package manager |
| `cmake` | Build system |
| `ninja` | Build system |

## 5. Installation Steps (Prepared, Not Executed)

### Step 1: Verify VM Configuration

Verify `marklinux-main.vmx` can boot Arch Linux ISO:
- SATA CD-ROM 0 currently points to `android-2026.11.01-x86_64.iso`
- May need to change to `archlinux-2026.11.01-x86_64.iso`
- Requires VM configuration modification (authorization required)

### Step 2: Boot from Arch Linux ISO

Boot the VM from the Arch Linux ISO via VMware firmware boot menu.

### Step 3: Partition VM Virtual Disk

```bash
# Identify the disk (already known: /dev/sda where X is the VM virtual disk)
# Create GPT partition table
parted /dev/sda mklabel gpt

# Create EFI partition (512 MB, FAT32)
parted /dev/sda mkpart primary fat32 1MiB 513MiB
parted /dev/sda set 1 esp on

# Create root partition (remaining space, ext4 or btrfs)
parted /dev/sda mkpart primary ext4 513MiB 100%

# Format partitions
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
# Set timezone, locale, hostname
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

**Note:** In VMware, NVIDIA GPU passthrough is NOT available. The VM uses VMware SVGA virtual graphics. NVIDIA drivers may not function as expected in the VM. This is a known limitation — see Section 7.

### Step 7: Install Hyprland

```bash
pacman -S hyprland wayland-protocols xorg-server-xwayland seatd
# Configure Hyprland (~/.config/hypr/hyprland.conf)
# Configure NVIDIA environment variables
# Configure user to start Hyprland on login
```

### Step 8: Install Waydroid (Evaluation Only)

```bash
pacman -S waydroid lxc android-tools dnsmasq python-gbinder libgbinder
# Kernel modules: binder_linux, ashmem_linux (may need custom kernel or AUR package)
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

1. Launch Android test application in Waydroid
2. Start MAI AndroidListener on Linux host
3. Launch MAI Android Agent in VM
4. Verify FD transfer via SCM_RIGHTS
5. Verify DMA-BUF import into Hyprland
6. Verify frame presentation

## 7. VMware Limitations (Important)

| Component | VMware Limitation | Impact on MAI |
|-----------|-------------------|---------------|
| GPU | VMware SVGA virtual graphics | No NVIDIA RTX 2060 SUPER passthrough |
| GPU passthrough | Not available | Cannot pass through physical NVIDIA GPU |
| Waydroid GPU acceleration | Limited by VMware SVGA | May not function correctly |
| DMA-BUF | Limited by VMware virtual graphics | Cannot test NVIDIA DMA-BUF |

**Critical:** VMware virtual graphics do **not** provide direct NVIDIA GPU access. The RTX 2060 SUPER is **not** visible to the VM. NVIDIA DMA-BUF support cannot be validated in the VM.

**Architecture Limitation:**
- VMware SVGA graphics → No DMA-BUF export to host
- NVIDIA GPU passthrough → Not configured in WSL2
- DMA-BUF import in VM → Possible (software rendering) but not NVIDIA-specific
- DMA-BUF import test → Possible (software rendering) but not NVIDIA-specific

**Implication:** The MAI Android agent can run in a Waydroid container inside a VMware VM, and DMA-BUF fds can be transferred to the host. However, the compositor (Hyprland running in the VM or on the host) will be using VMware virtual graphics, not real NVIDIA GPU. This means:
- DMA-BUF import will work (software rendering)
- GPU-accelerated presentation will NOT work
- Performance will be software-rendered, not GPU-accelerated
- NVIDIA-specific DMA-BUF optimizations cannot be tested

**Recommendation:** Use VMware VM for software-level validation of the acquisition pipeline. For hardware-accelerated DMA-BUF validation, bare-metal Linux with NVIDIA GPU is required.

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

- `android/MAI_M3_14_PHASE_D_INSTALLATION.md` — this document

No source code changes in this phase. No disks were formatted, repartitioned, or written to.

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

- `android/MAI_M3_14_PHASE_D_INSTALLATION.md` — this document

No source code changes in this phase. No disks were formatted, repartitioned, or written to.

## 12. Next Steps

1. Present Phases M3.11-A through M3.11-D to the user for review.
2. Upon authorization, proceed with VM modification and Arch Linux installation.
3. Test the full MAI pipeline inside the VM.
