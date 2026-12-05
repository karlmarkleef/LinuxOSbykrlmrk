#!/bin/bash
set -e

echo "=== Extracting initramfs ==="
rm -rf /tmp/m4143327_final
mkdir -p /tmp/m4143327_final/initramfs_root
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143327_final/initramfs-linux.img 2>&1 | tail -1
cd /tmp/m4143327_final/initramfs_root
gzip -dc /tmp/m4143327_final/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo ""
echo "=== switch_root disassembly: fork area (0x2bf0-0x2cd0) ==="
objdump -d --start-address=0x2bf0 --stop-address=0x2cd0 /tmp/m4143327_final/initramfs_root/bin/switch_root

echo ""
echo "=== switch_root: Does parent exit with 0 or nonzero? ==="
# Look for mov instructions setting %edi before exit@plt in parent path (after fork at 0x2c1b)
objdump -d /tmp/m4143327_final/initramfs_root/bin/switch_root > /tmp/m4143327_final/switch_root.dis 2>&1

echo "=== All 'mov.*%edi' instructions before exit calls ==="
grep -B3 "call.*2240 <exit@plt>" /tmp/m4143327_final/switch_root.dis | head -60

echo ""
echo "=== Specifically: instructions between 0x2ca7 and 0x2cae ==="
objdump -d --start-address=0x2ca0 --stop-address=0x2cb0 /tmp/m4143327_final/initramfs_root/bin/switch_root
