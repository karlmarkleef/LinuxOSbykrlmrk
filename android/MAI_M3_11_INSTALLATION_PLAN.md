# MAI M3.11 Phase 4 — Installation Plan

**Status:** COMPLETE (PLANNED, NOT EXECUTED)  
**Date:** 2026-11-20  
**Baseline status (M3.10):** PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED

## 1. Scope

Prepare a non-destructive installation plan for deploying MAI on native Linux. No installation, formatting, or disk modification is performed during this phase. All operations requiring user authorization are explicitly identified.

## 2. Proposed Architecture

| Component | Selection | Justification |
|-----------|-----------|---------------|
| Linux distribution | Arch Linux (rolling) | Already used in WSL2; full package repositories; AUR access |
| Kernel | `linux` (stock) or `linux-zen` | Stock Arch kernel; may need binder modules |
| NVIDIA driver | `nvidia-dkms` + `nvidia-utils` | Proprietary driver with DRM/KMS support |
| NVIDIA kernel parameter | `nvidia-drm.modeset=1` | Required for DRM device nodes |
| Wayland compositor | Hyprland | Dynamic tiling, supports linux-dmabuf_v1 |
| Android container | Waydroid 1.6.3-1 | Container-based Android runtime |
| Android SDK | `android-tools` | adb, fastboot |
| MAI Android agent | Cross-compiled with NDK r27c | Already built for aarch64 and x86_64 |
| Disk target | PHYSICALDRIVE1 (Lexar 256 GB SSD) | Verified in Phase 2 |

## 3. Disk Installation Target — PHYSICALDRIVE1

### 3.1 Current State (Verified in Phase 2)

| Field | Value |
|-------|-------|
| Model | Lexar SSD NM620 256GB |
| SerialNumber | `0000_0006_2511_3012_CAF2_5B03_8000_028B.` |
| Size | 256,052,966,400 bytes (~256 GB) |
| FirmwareRevision | SN15117 |
| Current partitions | 1 (GPT: Basic Data, ~256 GB) |
| Current filesystem | NTFS (volume N:, "New Volume") |
| Used space | ~173 GB |
| Free space | ~82 GB |
| HealthStatus | Healthy |
| EFI partition | None on this disk |
| Bootable | False |

### 3.2 Data That Would Be Erased

**ALL DATA ON PHYSICALDRIVE1 WOULD BE ERASED** during Linux installation. This includes:
- The NTFS volume N: (~256 GB, ~82 GB free, ~173 GB used)
- Volume label "New Volume"
- Any files stored on this volume

**User authorization is required** — this data is not expendable without explicit confirmation.

### 3.3 Proposed Partition Plan

| Partition | Size | Type | Mount Point | Purpose |
|-----------|------|------|-------------|---------|
| Partition 1 | 512 MB | EFI System (FAT32) | /boot/efi | EFI boot partition |
| Partition 2 | Remaining (~255.5 GB) | Linux filesystem (ext4 or btrfs) | / | Root filesystem |
| Swap | Swap file (2-4 GB) | On root partition | — | Swap space (24 GB RAM available, swap optional) |

**No separate /home partition** — simpler layout, root partition holds all user data.

### 3.4 EFI/Bootloader Plan

| Component | Plan |
|-----------|------|
| EFI partition | New 512 MB FAT32 partition on PHYSICALDRIVE1 |
| Bootloader | systemd-boot (simpler) or GRUB |
| Windows EFI | **NOT MODIFIED** — PHYSICALDRIVE0 EFI partition untouched |
| Boot selection | System firmware boot menu (F12/Esc) to choose between Windows and Linux |
| Windows bootloader | **PRESERVED** — not modified |

**Windows preservation:** The Windows EFI partition on PHYSICALDRIVE0 (Partition 0, 100 MB, Bootable=True) will NOT be modified. The Linux EFI partition will be created on PHYSICALDRIVE1. The system firmware boot menu will be used to select between operating systems.

## 4. Package Installation Plan

### 4.1 Base System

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

### 4.2 Graphics Stack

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

### 4.3 Android Container

| Package | Purpose |
|---------|---------|
| `waydroid` | Android container runtime (1.6.3-1) |
| `lxc` | Linux containers |
| `android-tools` | adb, fastboot |
| `dnsmasq` | Container networking |
| `python-gbinder` | Binder Python bindings |
| `libgbinder` | Binder library |

### 4.4 Development Tools

| Package | Purpose |
|---------|---------|
| `rust` | Rust toolchain (already in WSL2, install on native Linux) |
| `cargo` | Rust package manager |
| `cmake` | Build system |
| `ninja` | Build system |

## 5. Installation Steps (Prepared, Not Executed)

### Step 1: Create Bootable Installation Media

Download Arch Linux ISO and create bootable USB (on a separate USB drive, not PHYSICALDRIVE1).

### Step 2: Boot from Installation Media

Reboot system, select USB drive from firmware boot menu.

### Step 3: Partition PHYSICALDRIVE1

```bash
# Identify the disk (already known: /dev/sdX where X is the Lexar SSD)
# Create GPT partition table
parted /dev/sdX mklabel gpt

# Create EFI partition (512 MB, FAT32)
parted /dev/sdX mkpart primary fat32 1MiB 513MiB
parted /dev/sdX set 1 esp on

# Create root partition (remaining space, ext4 or btrfs)
parted /dev/sdX mkpart primary ext4 513MiB 100%

# Format partitions
mkfs.fat -F32 /dev/sdX1
mkfs.ext4 /dev/sdX2
```

### Step 4: Mount and Install Base System

```bash
mount /dev/sdX2 /mnt
mkdir /mnt/boot/efi
mount /dev/sdX1 /mnt/boot/efi
pacstrap /mnt base base-devel linux linux-firmware networkmanager sudo vim git
genfstab -U /mnt >> /mnt/etc/fstab
arch-chroot /mnt
```

### Step 5: Configure Base System

```bash
# Set timezone, locale, hostname
# Create user account
# Set root password
# Install and configure bootloader (systemd-boot or GRUB)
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

### Step 7: Install Hyprland

```bash
pacman -S hyprland wayland-protocols xorg-server-xwayland seatd
# Configure Hyprland (~/.config/hypr/hyprland.conf)
# Configure NVIDIA environment variables
```

### Step 8: Install Waydroid

```bash
pacman -S waydroid lxc android-tools dnsmasq python-gbinder libgbinder
# Kernel modules: binder_linux, ashmem_linux (may need custom kernel or AUR package)
waydroid container init
waydroid container start
```

### Step 9: Deploy MAI Android Agent

```bash
# Cross-compile agent on Linux host with NDK r27c
# Push binary to Waydroid container via adb
# Configure socket path
# Launch agent
```

### Step 10: Test Full Pipeline

1. Launch Android test application in Waydroid
2. Start MAI AndroidListener on Linux host
3. Launch MAI Android Agent in container
4. Verify FD transfer via SCM_RIGHTS
5. Verify DMA-BUF import into Hyprland
6. Verify frame presentation

## 6. Windows Preservation Plan

| Windows Component | Action | Risk |
|-------------------|--------|------|
| PHYSICALDRIVE0 (Windows system disk) | **NOT MODIFIED** | None |
| PHYSICALDRIVE0 EFI partition | **NOT MODIFIED** | None |
| Windows bootloader | **NOT MODIFIED** | None |
| Secure Boot settings | **NOT MODIFIED** | None |
| BIOS/UEFI settings | **NOT MODIFIED** | None |
| PHYSICALDRIVE1 (Lexar 256 GB) | Reformatted for Linux | All data on N: erased |

**Boot selection:** Use system firmware boot menu (typically F12, Esc, or F2 during boot) to choose between Windows (PHYSICALDRIVE0) and Linux (PHYSICALDRIVE1). No changes to Windows boot configuration.

## 7. Recovery Procedure

| Scenario | Recovery Action |
|----------|----------------|
| Linux installation fails | Reinstall Linux on PHYSICALDRIVE1; Windows unaffected |
| Linux bootloader issues | Use firmware boot menu to select Windows; reinstall Linux bootloader |
| NVIDIA driver issues | Boot to multi-user.target (no GUI), uninstall nvidia-dkms, reinstall |
| Waydroid fails | Reinstall waydroid package; verify kernel modules |
| Complete system failure | Reinstall Linux on PHYSICALDRIVE1; Windows on PHYSICALDRIVE0 unaffected |
| Need to remove Linux | Reformat PHYSICALDRIVE1 to NTFS; Windows unaffected |

## 8. Verified Facts vs Assumptions

### Verified Facts

| Fact | Evidence |
|------|----------|
| PHYSICALDRIVE1 is Lexar 256 GB SSD | WMI `Win32_DiskDrive` |
| PHYSICALDRIVE1 has 1 NTFS partition (~256 GB, ~82 GB free) | WMI `Win32_DiskPartition`, `Win32_LogicalDisk` |
| PHYSICALDRIVE1 has no EFI partition | Single partition is "Basic Data" |
| NVIDIA RTX 2060 SUPER, 4 GB VRAM | WMI `Win32_VideoController` |
| WSL2 lacks binder/ashmem/KVM/NVIDIA driver | WSL2 inspection |
| Arch Linux packages available (waydroid, hyprland, nvidia-dkms, etc.) | `pacman -Ss` results |
| NDK r27c available at /home/workspace/tools/android-ndk-r27c | Filesystem inspection |
| MAI agent cross-compiles for aarch64 and x86_64 Android | Build verification in M3.8 |

### Assumptions (Require Verification After Installation)

| Assumption | Risk | Verification Method |
|------------|------|---------------------|
| Arch Linux stock kernel includes binder config | Medium | Check `/proc/config.gz` after install |
| nvidia-drm.modeset=1 enables DRM device nodes | Low | Standard NVIDIA configuration |
| Hyprland advertises zwp_linux_dmabuf_v1 | Medium | Run `wayland-info` after Hyprland starts |
| Waydroid works with Arch Linux kernel | Medium | Start Waydroid container; check for errors |
| AHardwareBuffer_getNativeHandle() works on Waydroid Android | Medium | Call function on target device; check return value |
| DMA-BUF export from Android agent works | Medium | Check `native_handle->numFds >= 1` |
| DMA-BUF import into Hyprland works | Medium | Run MAI test; check for successful import |
| 4 GB VRAM sufficient for target resolutions | Low | 4K buffer ≈ 33 MB; multiple buffers feasible |

## 9. Files Created

- `android/MAI_M3_11_INSTALLATION_PLAN.md` — this document

No source code changes in this phase. No disks were formatted, repartitioned, or written to.

## 9. Authorization Gate — Phase 5

All destructive operations are deferred to Phase 5 (Authorization Gate). No action will be taken without explicit user authorization.
