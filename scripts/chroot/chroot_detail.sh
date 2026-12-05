#!/bin/bash
set -e

echo "=== CHROOT PLT CALLS ==="
grep "call.*@plt" /tmp/m41433210/chroot.dis | grep -E "fork|execv|chroot|chdir|exit"

echo ""
echo "=== Context around execvp call ==="
objdump -d --start-address=0x2c00 --stop-address=0x2c30 /tmp/m41433210/initramfs_root/usr/sbin/chroot

echo ""
echo "=== Context around chroot call ==="
objdump -d --start-address=0x2af0 --stop-address=0x2c20 /tmp/m41433210/initramfs_root/usr/sbin/chroot
