#!/bin/bash
set -euo pipefail

# Forensic inventory script - documents exact state of all build artifacts

ISO="/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.9.iso"
IMG="/tmp/mark-recovery.img"

echo "========================================="
echo "FORENSIC INVENTORY - M4.13.2.12"
echo "========================================="
echo ""

echo "=== 1. IMAGE FILE ==="
ls -la "$IMG" 2>&1
echo "SHA256: $(sha256sum "$IMG" | awk '{print $1}')"

echo ""
echo "=== 2. ISO FILE ==="
ls -la "$ISO" 2>&1
echo "SHA256: $(sha256sum "$ISO" | awk '{print $1}')"

echo ""
echo "=== 3. ISO CONTENTS (xorriso) ==="
xorriso -indev "$ISO" -ls -l / 2>&1 | grep -E "^'/"

echo ""
echo "=== 4. FILE SIZES IN ISO ==="
xorriso -indev "$ISO" -ls -l /boot 2>&1 | grep -E "vmlinuz|initramfs"
xorriso -indev "$ISO" -ls -l /recovery 2>&1 | grep recovery.sfs
xorriso -indev "$ISO" -ls -l /EFI/BOOT 2>&1 | grep BOOTX64

echo ""
echo "=== 5. SQUASHFS CONTENTS ==="
mkdir -p /mnt/iso_inventory
mount -o loop,ro "$ISO" /mnt/iso_inventory 2>&1
unsquashfs -s /mnt/iso_inventory/recovery/recovery.sfs 2>&1 | grep -E "Filesystem size|Compression|Inodes"
echo ""
unsquashfs -ll /mnt/iso_inventory/recovery/recovery.sfs 2>&1
umount /mnt/iso_inventory 2>/dev/null || true

echo ""
echo "=== 6. TOOL AVAILABILITY ==="
for tool in busybox mkinitcpio cpio lvm fsck.ext4 jq mark-recovery squashfs mkfs.ext4 mkfs.fat grub-install grub-mkrescue xorriso losetup mksquashfs unsquashfs; do
  if which "$tool" >/dev/null 2>&1; then
    echo "  $tool: $(which "$tool")"
  else
    echo "  $tool: NOT FOUND"
  fi
done

echo ""
echo "=== 7. KERNEL MODULES (Arch 7.3.4-arch1-1) ==="
for mod in squashfs loop isofs ext4 fat vfat; do
  if ls /lib/modules/7.3.4-arch1-1/kernel/*/*${mod}*.ko.zst 2>/dev/null | head -1 | grep -q .ko; then
    echo "  $mod: AVAILABLE"
  else
    echo "  $mod: NOT FOUND"
  fi
done

echo ""
echo "=== 8. INITRAMFS (host) ==="
file /boot/initramfs-linux.img
mkdir -p /tmp/initramfs_inv
cd /tmp/initramfs_inv
cpio -idmv < /boot/initramfs-linux.img 2>/dev/null
echo "Files in initramfs: $(find . -type f 2>/dev/null | wc -l)"
echo "Has /init: $([ -f init ] && echo YES || echo NO)"
echo "Has systemd: $([ -f usr/lib/systemd/systemd ] && echo YES || echo NO)"
cd /
rm -rf /tmp/initramfs_inv