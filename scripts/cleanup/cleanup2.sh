#!/bin/bash
set -euo pipefail

# Kill any remaining processes
pkill -9 -f mark-recovery-usb 2>/dev/null || true
sleep 2

# Clean all loop devices properly
losetup -l 2>/dev/null | awk 'NR>1{print $1}' | while read d; do
  losetup -d "$d" 2>/dev/null || true
done
sleep 2

# Unmount any leftover mounts
for m in /mnt/iso_test /mnt/efi_test /mnt/recovery /mnt/squash_test /mnt/squash_root /mnt/mark-efi /mnt/mark-recovery /mnt/mark-persistence /mnt/mark-bios-boot; do
  umount "$m" 2>/dev/null || true
done

echo "=== Environment cleaned ==="