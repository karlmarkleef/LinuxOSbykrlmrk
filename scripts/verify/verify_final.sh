#!/bin/bash
set -e

echo "=== Verifying initramfs from M4.14.3.3.2.10 ISO ==="

rm -rf /tmp/m41433210_final_verify
mkdir -p /tmp/m41433210_final_verify/initramfs_root

echo "=== Extracting initramfs ==="
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.10.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m41433210_final_verify/initramfs-linux.img 2>&1 | tail -1

cd /tmp/m41433210_final_verify/initramfs_root
gzip -dc /tmp/m41433210_final_verify/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo ""
echo "=== /init handoff lines ==="
grep -n "chroot\|switch_root\|exec" /tmp/m41433210_final_verify/initramfs_root/init

echo ""
echo "=== chroot binary ==="
ls -la /tmp/m41433210_final_verify/initramfs_root/usr/sbin/chroot 2>&1 || echo "NO chroot"

echo ""
echo "=== switch_root binary ==="
ls -la /tmp/m41433210_final_verify/initramfs_root/bin/switch_root 2>&1 || echo "switch_root NOT present"

echo ""
echo "DONE"
