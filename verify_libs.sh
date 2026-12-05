#!/bin/bash
rm -rf /tmp/m4143-final-final
mkdir -p /tmp/m4143-final-final/extract
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143-final-final/initramfs-linux.img 2>&1 | tail -2

echo ""
echo "=== Files with lib64 or lib/ld in initramfs ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -E "lib64|lib/ld|lib/libc"
echo ""
echo "=== Count of lib64 entries ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -c "lib64"