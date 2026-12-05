#!/bin/bash
set -euo pipefail

# Clean up loop devices
losetup -l 2>/dev/null | awk 'NR>1{print $1}' | while read d; do
  losetup -d "$d" 2>/dev/null || true
done
sleep 1

# Unmount any leftover mounts
for m in /mnt/mark-efi /mnt/mark-recovery /mnt/mark-persistence /mnt/mark-bios-boot /mnt/iso_test /mnt/efi_test /mnt/recovery /mnt/squash_test /mnt/squash_root; do
  umount "$m" 2>/dev/null || true
done

# Remove old build artifacts
cd /mnt/h/LinuxOSbykrlmrk
rm -f /tmp/mark-recovery.img /tmp/mark-recovery.img.sha256 /tmp/mark-recovery.img.xz /tmp/mark-recovery.img.xz.sha256
rm -f /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso

echo "=== Environment cleaned ==="