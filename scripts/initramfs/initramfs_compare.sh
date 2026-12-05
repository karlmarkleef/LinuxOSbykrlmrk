#!/bin/bash
rm -rf /tmp/m414_initramfs /tmp/m4143_initramfs
mkdir -p /tmp/m414_initramfs /tmp/m4143_initramfs

echo "=== Extracting M4.14 initramfs ==="
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m414_initramfs/initramfs-linux.img 2>&1 | tail -2

echo ""
echo "=== Extracting M4.14.3 initramfs ==="
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143_initramfs/initramfs-linux.img 2>&1 | tail -2

echo ""
echo "=== M4.14 initramfs: lib64/ld-linux, lib64/libc, /init, /bin/sh ==="
gzip -dc /tmp/m414_initramfs/initramfs-linux.img | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND"

echo ""
echo "=== M4.14.3 initramfs: lib64/ld-linux, lib64/libc, /init, /bin/sh ==="
gzip -dc /tmp/m4143_initramfs/initramfs-linux.img | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND"

echo ""
echo "=== M4.14 initramfs: all lib64 files ==="
gzip -dc /tmp/m414_initramfs/initramfs-linux.img | cpio -itv 2>&1 | grep "lib64/" || echo "NO LIB64"

echo ""
echo "=== M4.14.3 initramfs: all lib64 files ==="
gzip -dc /tmp/m4143_initramfs/initramfs-linux.img | cpio -itv 2>&1 | grep "lib64/" || echo "NO LIB64"
