#!/bin/bash
echo "=== M4.14 initramfs: init, bin/sh, lib64/ld-linux, lib64/libc, lib/ld-linux, lib/libc ==="
cpio -itv < /tmp/m414_initramfs/initramfs-linux.img 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND"

echo ""
echo "=== M4.14 initramfs: all lib64 files ==="
cpio -itv < /tmp/m414_initramfs/initramfs-linux.img 2>&1 | grep "lib64/" || echo "NO LIB64"

echo ""
echo "=== M4.14 initramfs: total file count ==="
cpio -itv < /tmp/m414_initramfs/initramfs-linux.img 2>&1 | wc -l

echo ""
echo "=== M4.14.3 initramfs (gunzip): init, bin/sh, lib64/ld-linux, lib64/libc, lib/ld-linux, lib/libc ==="
gzip -dc /tmp/m4143_initramfs/initramfs-linux.img | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND"

echo ""
echo "=== M4.14.3 initramfs: all lib64 files ==="
gzip -dc /tmp/m4143_initramfs/initramfs-linux.img | cpio -itv 2>&1 | grep "lib64/" || echo "NO LIB64"

echo ""
echo "=== M4.14.3 initramfs: total file count ==="
gzip -dc /tmp/m4143_initramfs/initramfs-linux.img | cpio -itv 2>&1 | wc -l
