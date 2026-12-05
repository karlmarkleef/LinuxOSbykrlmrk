#!/bin/bash
echo "=== Full cpio listing ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | head -80
echo ""
echo "=== Searching for lib64 or lib/ld ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -i "lib"