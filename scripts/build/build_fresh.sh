#!/bin/bash
set -euo pipefail

# Kill any QEMU processes
pkill -f qemu-system-x86_64 2>/dev/null || true
sleep 1

# Clean all loop devices properly
for d in $(losetup -l 2>/dev/null | awk 'NR>1{print $1}'); do
  losetup -d "$d" 2>/dev/null || true
done
sleep 2

# Unmount any leftover mounts
for m in /mnt/iso_test /mnt/efi_test /mnt/recovery /mnt/squash_test /mnt/squash_root /mnt/mark-efi /mnt/mark-recovery /mnt/mark-persistence /mnt/mark-bios-boot; do
  umount "$m" 2>/dev/null || true
done

# Remove old build artifacts
cd /mnt/h/LinuxOSbykrlmrk
rm -f /tmp/mark-recovery.img /tmp/mark-recovery.img.sha256 /tmp/mark-recovery.img.xz /tmp/mark-recovery.img.xz.sha256
rm -f /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.9.iso

echo "=== Environment cleaned ==="

# Build the project
cargo build --release -p mark-recovery-usb 2>&1 | tail -5

echo "=== Build complete ==="