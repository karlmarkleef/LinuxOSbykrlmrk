#!/bin/bash
set -e

echo "=== CHROOT BINARY ELF METADATA ==="
file /tmp/m41433210/initramfs_root/usr/sbin/chroot
readelf -h /tmp/m41433210/initramfs_root/usr/sbin/chroot | head -12

echo ""
echo "=== CHROOT DYNAMIC DEPENDENCIES ==="
readelf -d /tmp/m41433210/initramfs_root/usr/sbin/chroot

echo ""
echo "=== CHROOT EMBEDDED PACKAGE METADATA ==="
strings /tmp/m41433210/initramfs_root/usr/sbin/chroot | grep -i "deb\|util-linux\|coreutils\|package\|version" || echo "No package metadata found"

echo ""
echo "=== CHROOT DYNAMIC SYMBOLS (imported functions) ==="
readelf -s /tmp/m41433210/initramfs_root/usr/sbin/chroot | grep "UND" | grep -v "_ITM\|__gmon\|_ITM_register\|_ITM_deregister"

echo ""
echo "=== DISASSEMBLY - looking for fork/execv/chroot/chdir calls ==="
objdump -d /tmp/m41433210/initramfs_root/usr/sbin/chroot > /tmp/m41433210/chroot.dis 2>&1
echo "Disassembly lines: $(wc -l < /tmp/m41433210/chroot.dis)"
grep "call.*@plt" /tmp/m41433210/chroot.dis | head -50

echo ""
echo "=== Checking for fork call ==="
grep -c "fork@plt" /tmp/m41433210/chroot.dis
grep -n "fork@plt" /tmp/m41433210/chroot.dis

echo ""
echo "=== Checking for execv call ==="
grep -c "execv@plt" /tmp/m41433210/chroot.dis
grep -n "execv@plt" /tmp/m41433210/chroot.dis

echo ""
echo "=== Checking for chroot call ==="
grep -c "chroot@plt" /tmp/m41433210/chroot.dis
grep -n "chroot@plt" /tmp/m41433210/chroot.dis

echo ""
echo "=== Checking for exit call ==="
grep -c "exit@plt" /tmp/m41433210/chroot.dis
grep -n "exit@plt" /tmp/m41433210/chroot.dis

echo ""
echo "=== Checking for _exit call ==="
grep -c "_exit@plt" /tmp/m41433210/chroot.dis
grep -n "_exit@plt" /tmp/m41433210/chroot.dis
