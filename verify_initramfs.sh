#!/bin/bash
rm -rf /tmp/m4143-final-final
mkdir -p /tmp/m4143-final-final/extract
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143-final-final/initramfs-linux.img 2>&1 | tail -2

echo ""
echo "=== Files with ld-linux or libc in initramfs ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -iE "ld-linux|libc.so"
echo ""
echo "=== All lib64 files ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep "lib64"
echo ""
echo "=== All lib files ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep "^./lib/" | grep -v "^./lib/$"
echo ""
echo "=== /init and /bin/sh ==="
gzip -dc /tmp/m4143-final-final/initramfs-linux.img | cpio -itv 2>&1 | grep -E "^\./init|^\./bin/sh"