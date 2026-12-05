#!/bin/bash
set -euo pipefail

# Clean up any leftover loop devices and mounts
for d in $(losetup -l 2>/dev/null | awk 'NR>1{print $1}'); do
  losetup -d "$d" 2>/dev/null || true
done
sleep 1

for m in /mnt/iso_test /mnt/efi_test /mnt/recovery /mnt/squash_test /mnt/squash_root /mnt/mark-efi /mnt/mark-recovery /mnt/mark-persistence /mnt/mark-bios-boot /mnt/check_recovery /mnt/iso_final; do
  umount "$m" 2>/dev/null || true
done

echo "=== Environment cleaned ==="