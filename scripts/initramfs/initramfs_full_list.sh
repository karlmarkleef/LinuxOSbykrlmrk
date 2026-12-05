#!/bin/bash
echo "=== M4.14 initramfs: ALL 18 FILES ==="
cpio -itv < /tmp/m414_initramfs/initramfs-linux.img 2>&1

echo ""
echo "=== M4.14.3 initramfs: ALL 60 FILES ==="
gzip -dc /tmp/m4143_initramfs/initramfs-linux.img | cpio -itv 2>&1
