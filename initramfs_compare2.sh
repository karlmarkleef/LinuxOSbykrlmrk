#!/bin/bash
echo "=== M4.14 initramfs file type ==="
file /tmp/m414_initramfs/initramfs-linux.img
echo ""
echo "=== M4.14.3 initramfs file type ==="
file /tmp/m4143_initramfs/initramfs-linux.img
echo ""
echo "=== Try xz decompress M4.14 ==="
xz -dc /tmp/m414_initramfs/initramfs-linux.img 2>/dev/null | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND via xz"
echo ""
echo "=== Try xz decompress M4.14.3 ==="
xz -dc /tmp/m4143_initramfs/initramfs-linux.img 2>/dev/null | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND via xz"
echo ""
echo "=== Try lz4 decompress M4.14 ==="
lz4 -dc /tmp/m414_initramfs/initramfs-linux.img 2>/dev/null | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND via lz4"
echo ""
echo "=== Try lz4 decompress M4.14.3 ==="
lz4 -dc /tmp/m4143_initramfs/initramfs-linux.img 2>/dev/null | cpio -itv 2>&1 | grep -E "^\./(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)" || echo "NOT FOUND via lz4"
