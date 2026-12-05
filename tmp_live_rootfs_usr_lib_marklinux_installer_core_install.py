#!/usr/bin/env python3
"""Mark Linux Installer Backend - Core installation logic.

This script is called by the GTK4 installer frontend via pkexec.
It performs the actual installation of Mark Linux to a target disk.
"""

import sys
import os
import json
import subprocess
import argparse
import time
import shutil


def log(message):
    """Print a log message to stderr for the frontend to capture."""
    print(f"[INSTALLER] {message}", file=sys.stderr, flush=True)


def run_cmd(cmd, check=True, input_data=None):
    """Run a command and return the result."""
    log(f"Running: {' '.join(cmd) if isinstance(cmd, list) else cmd}")
    try:
        result = subprocess.run(
            cmd,
            input=input_data,
            capture_output=True,
            text=True,
            timeout=300,
        )
        if result.returncode != 0 and check:
            log(f"ERROR: Command failed with code {result.returncode}")
            log(f"STDOUT: {result.stdout}")
            log(f"STDERR: {result.stderr}")
            sys.exit(1)
        return result
    except subprocess.TimeoutExpired:
        log(f"ERROR: Command timed out: {' '.join(cmd) if isinstance(cmd, list) else cmd}")
        sys.exit(1)
    except Exception as e:
        log(f"ERROR: Exception running command: {e}")
        sys.exit(1)


def validate_disk(disk_path):
    """Validate that the target disk exists and is writable."""
    if not os.path.exists(disk_path):
        log(f"ERROR: Target disk {disk_path} does not exist")
        sys.exit(1)

    if not os.path.isblock(disk_path):
        log(f"ERROR: {disk_path} is not a block device")
        sys.exit(1)

    if not os.access(disk_path, os.W_OK):
        log(f"ERROR: {disk_path} is not writable")
        sys.exit(1)

    log(f"Disk {disk_path} validated successfully")


def get_disk_size(disk_path):
    """Get the size of the disk in bytes."""
    result = run_cmd(["blockdev", "--getsize64", disk_path])
    return int(result.stdout.strip())


def create_partition_layout(disk_path):
    """Create GPT partition layout on the target disk."""
    log("Creating GPT partition table...")
    run_cmd(["sgdisk", "--zap-all", disk_path])

    disk_size = get_disk_size(disk_path)
    disk_size_gb = disk_size / (1024**3)
    log(f"Disk size: {disk_size_gb:.1f} GB")

    # Partition plan:
    # p1: EFI (512 MB, FAT32)
    # p2: BIOS Boot (1 MB, unformatted)
    # p3: /boot (512 MB, ext4)
    # p4: LVM PV (remaining space)

    log("Creating EFI partition (p1)...")
    run_cmd(["sgdisk", "--new=1:2048:+512M", "--typecode=1:ef00", "--change-name=1:EFI", disk_path])

    log("Creating BIOS Boot partition (p2)...")
    run_cmd(["sgdisk", "--new=2:+0:+1M", "--typecode=2:ef02", "--change-name=2:BIOS-Boot", disk_path])

    log("Creating /boot partition (p3)...")
    run_cmd(["sgdisk", "--new=3:+0:+512M", "--typecode=3:8300", "--change-name=3:Boot", disk_path])

    log("Creating LVM partition (p4)...")
    run_cmd(["sgdisk", "--new=4:+0:+0", "--typecode=4:8e00", "--change-name=4:LVM", disk_path])

    run_cmd(["partprobe", disk_path])
    time.sleep(2)

    if disk_path.endswith('nvme') or 'mmcblk' in disk_path:
        efi_part = f"{disk_path}p1"
        bios_part = f"{disk_path}p2"
        boot_part = f"{disk_path}p3"
        lvm_part = f"{disk_path}p4"
    else:
        efi_part = f"{disk_path}1"
        bios_part = f"{disk_path}2"
        boot_part = f"{disk_path}3"
        lvm_part = f"{disk_path}4"

    log(f"Partitions: EFI={efi_part}, BIOS={bios_part}, Boot={boot_part}, LVM={lvm_part}")

    return efi_part, bios_part, boot_part, lvm_part


def create_filesystems(efi_part, boot_part, lvm_part):
    """Create filesystems on partitions."""
    log("Formatting EFI partition as FAT32...")
    run_cmd(["mkfs.vfat", "-F32", "-n", "MARK-EFI", efi_part])

    log("Formatting /boot partition as ext4...")
    run_cmd(["mkfs.ext4", "-F", "-L", "MARK-BOOT", boot_part])

    log("Creating LVM physical volume...")
    run_cmd(["pvcreate", lvm_part])

    log("Creating volume group mark-vg...")
    run_cmd(["vgcreate", "mark-vg", lvm_part])

    log("Creating thin pool mark-pool...")
    run_cmd(["lvcreate", "--type", "thin-pool", "--name", "mark-pool", "--size", "80%VG", "mark-vg"])

    log("Creating thin root LV lv-root...")
    run_cmd(["lvcreate", "--type", "thin", "--name", "lv-root", "--size", "40%VG", "mark-vg/mark-pool"])

    log("Creating thick home LV lv-home...")
    run_cmd(["lvcreate", "--name", "lv-home", "--size", "20%VG", "mark-vg"])

    log("Creating thick swap LV lv-swap...")
    run_cmd(["lvcreate", "--name", "lv-swap", "--size", "4G", "mark-vg"])

    log("Creating thick recovery LV lv-recovery...")
    run_cmd(["lvcreate", "--name", "lv-recovery", "--size", "10%VG", "mark-vg"])

    log("Formatting root LV as ext4...")
    run_cmd(["mkfs.ext4", "-F", "-L", "MARK-ROOT", "/dev/mapper/mark--vg-lv--root"])

    log("Formatting home LV as ext4...")
    run_cmd(["mkfs.ext4", "-F", "-L", "MARK-HOME", "/dev/mapper/mark--vg-lv--home"])

    log("Formatting swap LV...")
    run_cmd(["mkswap", "-L", "MARK-SWAP", "/dev/mapper/mark--vg-lv--swap"])

    log("Formatting recovery LV as ext4...")
    run_cmd(["mkfs.ext4", "-F", "-L", "MARK-RECOVERY", "/dev/mapper/mark--vg-lv--recovery"])

    run_cmd(["vgchange", "-ay", "mark-vg"])

    return {
        'root': '/dev/mapper/mark--vg-lv--root',
        'home': '/dev/mapper/mark--vg-lv--home',
        'swap': '/dev/mapper/mark--vg-lv--swap',
        'recovery': '/dev/mapper/mark--vg-lv--recovery',
        'boot': boot_part,
        'efi': efi_part,
    }


def mount_target(filesystems):
    """Mount target filesystems."""
    log("Mounting target filesystems...")

    os.makedirs("/mnt/mark-install", exist_ok=True)
    os.makedirs("/mnt/mark-install/boot", exist_ok=True)
    os.makedirs("/mnt/mark-install/boot/efi", exist_ok=True)
    os.makedirs("/mnt/mark-install/home", exist_ok=True)
    os.makedirs("/mnt/mark-install/recovery", exist_ok=True)

    run_cmd(["mount", filesystems['root'], "/mnt/mark-install"])
    run_cmd(["mount", filesystems['boot'], "/mnt/mark-install/boot"])
    run_cmd(["mount", filesystems['efi'], "/mnt/mark-install/boot/efi"])
    run_cmd(["mount", filesystems['home'], "/mnt/mark-install/home"])
    run_cmd(["mount", filesystems['recovery'], "/mnt/mark-install/recovery"])

    log("Target filesystems mounted successfully")


def install_base_system(target_root):
    """Install base system packages using pacman."""
    log("Installing base system packages...")

    base_packages = [
        "base", "linux", "linux-firmware", "systemd",
        "grub", "efibootmgr", "dosfstools", "lvm2", "e2fsprogs",
        "gptfdisk", "mtools", "openssh", "networkmanager",
        "vim", "nano", "bash-completion",
    ]

    run_cmd([
        "pacman", "--root", target_root, "--dbpath", f"{target_root}/var/lib/pacman",
        "-S", "--noconfirm", "--needed"
    ] + base_packages)


def install_kernel_and_initramfs(target_root):
    """Ensure kernel and initramfs are installed in target."""
    log("Verifying kernel and initramfs in target...")

    kernel_path = f"{target_root}/boot/vmlinuz-linux"
    initramfs_path = f"{target_root}/boot/initramfs-linux.img"

    if not os.path.exists(kernel_path):
        log(f"ERROR: Kernel not found at {kernel_path}")
        sys.exit(1)
    if not os.path.exists(initramfs_path):
        log(f"ERROR: Initramfs not found at {initramfs_path}")
        sys.exit(1)

    log("Kernel and initramfs verified")


def generate_fstab(target_root, filesystems):
    """Generate /etc/fstab for the target system."""
    log("Generating /etc/fstab...")

    result = run_cmd(["blkid", "-s", "UUID", "-o", "value", filesystems['root']])
    root_uuid = result.stdout.strip()

    result = run_cmd(["blkid", "-s", "UUID", "-o", "value", filesystems['boot']])
    boot_uuid = result.stdout.strip()

    result = run_cmd(["blkid", "-s", "UUID", "-o", "value", filesystems['efi']])
    efi_uuid = result.stdout.strip()

    result = run_cmd(["blkid", "-s", "UUID", "-o", "value", filesystems['home']])
    home_uuid = result.stdout.strip()

    result = run_cmd(["blkid", "-s", "UUID", "-o", "value", filesystems['swap']])
    swap_uuid = result.stdout.strip()

    fstab_content = f"""# Mark Linux fstab
UUID={root_uuid}  /  ext4  defaults,noatime  0  1
UUID={boot_uuid}  /boot  ext4  defaults,noatime  0  2
UUID={efi_uuid}  /boot/efi  vfat  defaults,noatime  0  2
UUID={home_uuid}  /home  ext4  defaults,noatime  0  2
UUID={swap_uuid}  none  swap  defaults  0  0
"""

    fstab_path = f"{target_root}/etc/fstab"
    with open(fstab_path, 'w') as f:
        f.write(fstab_content)

    log(f"Generated {fstab_path}")


def configure_system(target_root, config):
    """Configure the installed system."""
    log("Configuring system...")

    hostname = config.get('hostname', 'marklinux')
    with open(f"{target_root}/etc/hostname", 'w') as f:
        f.write(hostname + '\n')

    timezone = config.get('timezone', 'UTC')
    zoneinfo_path = f"/usr/share/zoneinfo/{timezone}"
    if os.path.exists(zoneinfo_path):
        os.makedirs(f"{target_root}/etc", exist_ok=True)
        try:
            os.symlink(zoneinfo_path, f"{target_root}/etc/localtime")
        except FileExistsError:
            pass

    log("System configured")


def create_user(target_root, config):
    """Create user account on target system."""
    username = config.get('username', 'markuser')

    log(f"Creating user {username}...")

    run_cmd(["chroot", target_root, "useradd", "-m", "-G", "wheel", "-s", "/bin/bash", username])
    run_cmd(["chroot", target_root, "passwd", "-d", username])

    log(f"User {username} created")


def install_grub(target_root, loop_dev, efi_part):
    """Install GRUB bootloader."""
    log("Installing GRUB bootloader...")

    run_cmd([
        "grub-install",
        "--target=x86_64-efi",
        "--efi-directory", f"{target_root}/boot/efi",
        "--bootloader-id", "mark",
        "--removable",
        "--no-nvram",
        "--root-directory", target_root,
    ])

    run_cmd([
        "grub-install",
        "--target=i386-pc",
        "--boot-directory", f"{target_root}/boot",
        "--recheck",
        loop_dev,
    ])

    run_cmd([
        "chroot", target_root,
        "grub-mkconfig", "-o", "/boot/grub/grub.cfg",
    ])

    log("GRUB installed successfully")


def main():
    parser = argparse.ArgumentParser(description='Mark Linux Installer Backend')
    parser.add_argument('--disk', required=True, help='Target disk device')
    parser.add_argument('--disk-size-bytes', type=int, required=True, help='Disk size in bytes')
    parser.add_argument('--user', required=True, help='Username')
    parser.add_argument('--full-name', required=True, help='Full name')
    parser.add_argument('--timezone', required=True, help='Timezone')
    parser.add_argument('--keyboard-layout', required=True, help='Keyboard layout')
    parser.add_argument('--performance-profile', required=True, help='Performance profile')
    parser.add_argument('--filesystem', required=True, help='Filesystem type')
    parser.add_argument('--hostname', required=True, help='Hostname')
    parser.add_argument('--yes', action='store_true', help='Skip confirmation')
    parser.add_argument('--password-stdin', action='store_true', help='Read password from stdin')

    args = parser.parse_args()

    config = {
        'target_disk': args.disk,
        'disk_size_bytes': args.disk_size_bytes,
        'username': args.user,
        'full_name': args.full_name,
        'timezone': args.timezone,
        'keyboard_layout': args.keyboard_layout,
        'performance_profile': args.performance_profile,
        'filesystem': args.filesystem,
        'hostname': args.hostname,
    }

    log("=== Mark Linux Installer Backend ===")
    log(f"Target disk: {args.disk}")
    log(f"Username: {args.user}")
    log(f"Hostname: {args.hostname}")

    validate_disk(args.disk)

    efi_part, bios_part, boot_part, lvm_part = create_partition_layout(args.disk)

    filesystems = create_filesystems(efi_part, boot_part, lvm_part)

    mount_target(filesystems)

    try:
        install_base_system("/mnt/mark-install")
        install_kernel_and_initramfs("/mnt/mark-install")
        generate_fstab("/mnt/mark-install", filesystems)
        configure_system("/mnt/mark-install", config)
        create_user("/mnt/mark-install", config)
        install_grub("/mnt/mark-install", args.disk, efi_part)

        log("=== Installation Complete ===")
        log("Mark Linux has been successfully installed.")

    finally:
        log("Unmounting target filesystems...")
        for mount_point in [
            "/mnt/mark-install/boot/efi",
            "/mnt/mark-install/boot",
            "/mnt/mark-install/home",
            "/mnt/mark-install/recovery",
            "/mnt/mark-install",
        ]:
            run_cmd(["umount", mount_point], check=False)
        run_cmd(["vgchange", "-an", "mark-vg"], check=False)
        log("Unmount complete")


if __name__ == "__main__":
    main()
