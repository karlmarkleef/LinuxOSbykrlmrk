# MAI M3.15.3 — Arch Linux Installation Plan (Inside VM)

**Status:** PLANNED — AWAITING USER AUTHORIZATION  
**Date:** 2026-11-20  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmx`)

---

## 1. Current State

The VM `marklinux-main` is currently running the **Arch Linux installation ISO** (live environment). Arch Linux is NOT installed on the virtual disk.

| Field | Value |
|-------|-------|
| Guest hostname | `archiso` |
| Kernel | 7.2.11-arch1-1 (ISO kernel) |
| Guest IP | 192.168.84.175 (NAT) |
| VM access | Via `vmrun` (guest commands work, SSH available) |
| Virtual disk | `marklinux-main.vmdk` — growable, ~13 MB allocated, 100 GB max |
| Disk partitions | NONE (blank virtual disk) |
| VMware Tools | Running |

---

## 2. Installation Target (VERIFIED)

**Target virtual disk:** `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk`

**Identity confirmed:**
- VMX `scsi0:0.fileName = "marklinux-main.vmdk"`
- VMDK file exists at the expected path
- VMDK is growable (thin provisioned), not pre-allocated
- Maximum capacity: 100 GB
- Lock file present (VM is running, disk is in use)

**NO PHYSICAL DISK WILL BE TOUCHED.** All installation occurs inside the VMware virtual disk.

---

## 3. Proposed Virtual Disk Layout

| Partition | Size | Type | Mount Point | Filesystem |
|-----------|------|------|-------------|------------|
| Partition 1 | 512 MB | EFI System (FAT32) | `/boot/efi` | FAT32 |
| Partition 2 | Remaining (~99 GB) | Linux filesystem | `/` | Btrfs |

**Rationale:**
- EFI partition required for UEFI boot (VM firmware = EFI)
- Btrfs for the root filesystem (snapshots, easy rollback)
- 512 MB EFI is sufficient for systemd-boot or GRUB
- Remaining ~99 GB gives ample space for Arch Linux + Hyprland + Waydroid + MAI + build tools

---

## 4. Installation Steps

### Step 4.1 — Partition the Virtual Disk (INSIDE VM)

```bash
# Identify the disk (the VM's virtual disk, /dev/sda)
lsblk

# Create GPT partition table
parted /dev/sda mklabel gpt

# Create EFI partition (512 MB, FAT32)
parted -a optimal /dev/sda mkpart primary fat32 1MiB 513MiB
parted -a optimal /dev/sda set 1 esp on

# Create root partition (remaining space)
parted -a optimal /dev/sda mkpart primary btrfs 513MiB 100%

# Format partitions
mkfs.fat -F32 /dev/sda1
mkfs.btrfs -L mai_root /dev/sda2
```

### Step 4.2 — Mount and Install Base System

```bash
mount /dev/sda2 /mnt
mkdir /mnt/boot/efi
mount /dev/sda1 /mnt/boot/efi

pacstrap /mnt base base-devel linux linux-firmware networkmanager sudo vim git \
    btrfs-progs efibootmgr dosfstools

genfstab -U /mnt >> /mnt/etc/fstab
```

### Step 4.3 — Configure Base System (inside chroot)

```bash
arch-chroot /mnt

# Timezone
ln -sf /usr/share/zoneinfo/UTC /etc/localtime
hwclock --systohc

# Locale
echo "en_US.UTF-8 UTF-8" > /etc/locale.gen
locale-gen
echo "LANG=en_US.UTF-8" > /etc/locale.conf

# Hostname
echo "mai-linux" > /etc/hostname

# Network (enable systemd-networkd or NetworkManager)
systemctl enable systemd-networkd
systemctl enable systemd-resolved

# Root password
passwd

# Create mai user
useradd -m -G wheel -s /bin/bash mai
passwd mai
echo "mai ALL=(ALL:ALL) NOPASSWD:ALL" > /etc/sudoers.d/mai

# Bootloader (systemd-boot)
bootctl install

# Kernel parameter for NVIDIA (nvidia-drm.modeset=1)
# Create /boot/loader/entries/arch.conf
```

### Step 4.4 — Install Graphics and Desktop Packages

```bash
# Inside chroot
pacman -S hyprland wayland-protocols xorg-server-xwayland \
    mesa vulkan-radeon libva-mesa-driver \
    pipewire pipewire-pulse pipewire-alsa wireplumber \
    seatd dbus \
    waydroid lxc android-tools dnsmasq python-gbinder libgbinder \
    rust cargo cmake ninja \
    qemu-full vde2 virt-manager \
    --needed
```

### Step 4.5 — Configure NVIDIA (if available in VM)

**Note:** The VM uses VMware SVGA virtual graphics, NOT the physical NVIDIA RTX 2060 SUPER. NVIDIA drivers will NOT function for GPU passthrough. Install `nvidia-dkms` only if the user wants to test the driver build path, but expect no GPU acceleration.

```bash
# Inside chroot - optional, may not work without physical GPU
pacman -S nvidia-dkms nvidia-utils --needed
# Add nvidia-drm.modeset=1 to kernel cmdline
mkinitcpio -P
```

### Step 4.6 — Configure Waydroid (Android Container)

**Blocker:** Waydroid requires `binder_linux` and `ashmem_linux` kernel modules. These are NOT in the stock Arch Linux kernel by default.

Options:
1. Use `binder_linux-dkms` and `ashmem-linux-dkms` from AUR
2. Use a custom kernel with binder/ashmem support
3. Document as BLOCKED BY KERNEL and proceed with non-Android testing

**Recommended:** Install `binder_linux-dkms` and `ashmem-linux-dkms` from AUR, then build and install.

### Step 4.7 — Configure Hyprland

Create Hyprland config for the `mai` user:
- `~/.config/hypr/hyprland.conf`
- Configure VMware SVGA as the graphics backend
- Configure input devices
- Configure autostart of MAI services

### Step 4.8 — Configure SSH for Remote Access

SSH is already running in the ISO. After installation, ensure SSH is enabled in the installed system.

### Step 4.9 — Reboot into Installed Arch Linux

Exit chroot, unmount, reboot. Remove ISO from CD-ROM or change boot order.

---

## 5. Post-Installation Verification

| Check | Command | Expected Result |
|-------|---------|-----------------|
| Boot to installed system | Reboot VM | Arch Linux login prompt |
| Kernel version | `uname -r` | `7.2.11-arch1-1` or newer |
| Binder module | `lsmod | grep binder` | `binder_linux` loaded |
| Ashmem module | `lsmod | grep ashmem` | `ashmem_linux` loaded |
| Rust toolchain | `rustc --version` | Rust 1.x |
| NDK | Check `/home/workspace/tools/android-ndk-r27c/` | NDK r27c available |
| Waydroid | `waydroid status` | Running (if kernel modules installed) |
| Hyprland | `Hyprland` (from TTY) | Compositor starts |

---

## 6. Safety and Authorization

**This operation modifies the VM's virtual disk (VMDK):**
- Will partition the virtual disk (`parted /dev/sda mklabel gpt`)
- Will format partitions (`mkfs.fat`, `mkfs.btrfs`)
- Will install Arch Linux onto the virtual disk
- Will install a bootloader (systemd-boot) on the virtual disk's EFI partition

**NO physical disks will be touched.** The target is exclusively the VMware virtual disk at `H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-main\marklinux-main.vmdk`.

**Authorization required:** Yes — this is a potentially destructive operation inside the VM (even though it's only the virtual disk, not physical hardware).

---

## 7. Files Created

- `android/MAI_M3_15_3_ARCH_LINUX_INSTALLATION_PLAN.md` — this document

No source code changes. No disks were modified.

---

## 8. Next Steps (Upon Authorization)

1. Partition and format the virtual disk inside the VM
2. Install Arch Linux base system
3. Configure base system (locale, timezone, hostname, network, bootloader)
4. Install graphics/desktop packages (Hyprland, Waydroid, etc.)
5. Install kernel modules for binder/ashmem
6. Reboot into installed Arch Linux
7. Verify installation
8. Proceed to Phase M3.15.4+ (Android runtime, Binder, APK manager, etc.)