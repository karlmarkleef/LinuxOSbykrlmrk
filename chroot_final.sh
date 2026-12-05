#!/bin/bash
set -e

echo "============================================"
echo "M4.14.3.3.2.10 - CHROOT BINARY ANALYSIS"
echo "============================================"

# Extract initramfs from M4.14.3.3.2.8 ISO
rm -rf /tmp/m41433210_final
mkdir -p /tmp/m41433210_final/initramfs_root

xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.8.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m41433210_final/initramfs-linux.img 2>&1 | tail -1

cd /tmp/m41433210_final/initramfs_root
gzip -dc /tmp/m41433210_final/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo ""
echo "=== CHROOT BINARY IDENTITY ==="
file /tmp/m41433210_final/initramfs_root/usr/sbin/chroot
readelf -h /tmp/m41433210/initramfs_root/usr/sbin/chroot | grep -E "Class|Machine|Type|Interpreter"

echo ""
echo "=== CHROOT DYNAMIC DEPENDENCIES ==="
readelf -d /tmp/m41433210/initramfs_root/usr/sbin/chroot | grep NEEDED

echo ""
echo "=== CHROOT PACKAGE METADATA ==="
strings /tmp/m41433210/initramfs_root/usr/sbin/chroot | grep -i "deb\|util-linux\|coreutils\|package\|GNU" | head -10

echo ""
echo "=== CHROOT DYNAMIC SYMBOLS ==="
readelf -s /tmp/m41433210/initramfs_root/usr/sbin/chroot | awk '$NF ~ /@/' | grep -v "_ITM\|__gmon" | head -40

echo ""
echo "=== CHROOT DISASSEMBLY - PLT CALLS ==="
objdump -d /tmp/m41433210/initramfs_root/usr/sbin/chroot > /tmp/m41433210_final/chroot.dis 2>&1
grep "call.*@plt" /tmp/m41433210_final/chroot.dis

echo ""
echo "=== FORK CHECK ==="
grep -c "fork@plt" /tmp/m41433210_final/chroot.dis || echo "0 fork calls found"

echo ""
echo "=== EXECVP CALL ==="
grep -n "execvp@plt" /tmp/m41433210_final/chroot.dis

echo ""
echo "=== CHROOT CALL ==="
grep -n "chroot@plt" /tmp/m41433210_final/chroot.dis

echo ""
echo "=== CHDIR CALL ==="
grep -n "chdir@plt" /tmp/m41433210_final/chroot.dis

echo ""
echo "=== Context around execvp call ==="
objdump -d --start-address=0x2c00 --stop-address=0x2c30 /tmp/m41433210/initramfs_root/usr/sbin/chroot

echo ""
echo "=== Context around chroot call ==="
objdump -d --start-address=0x2af0 --stop-address=0x2c20 /tmp/m41433210/initramfs_root/usr/sbin/chroot

echo ""
echo "=== DONE ==="
