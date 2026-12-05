#!/bin/bash
echo "=== Initramfs files from final ISO ==="
gzip -dc /tmp/m41433-final-verify/initramfs-linux.img | cpio -itv 2>&1 | grep -E "(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)"