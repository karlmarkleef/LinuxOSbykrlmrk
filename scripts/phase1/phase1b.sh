#!/bin/bash
set -e

echo "=== PHASE 1B - Squashfs Root Details ==="

rm -rf /tmp/m4143329_audit2
mkdir -p /tmp/m4143329_audit2/squashfs_root

xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.8.iso -osirrox on -extract /marklinux/x86_64/airootfs.sfs /tmp/m4143329_audit2/airootfs.sfs 2>&1 | tail -1

mkdir -p /tmp/m4143329_audit2/squashfs_root
losetup -D 2>/dev/null || true
sleep 1
LOOP=$(losetup -f --show /tmp/m4143329_audit2/airootfs.sfs 2>&1)
mount -o ro $LOOP /tmp/m4143329_audit2/squashfs_root 2>&1
echo "Squashfs mounted at $LOOP"

echo ""
echo "=== SYSTEMD LIBRARIES ==="
ls -la /tmp/m4143329_audit2/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so
ls -la /tmp/m4143329_audit2/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so
ls -la /tmp/m4143329_audit2/squashfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143329_audit/squashfs_root/lib64/libc.so.6 2>/dev/null || ls -la /tmp/m4143329_audit2/squashfs_root/lib64/libc.so.6

echo ""
echo "=== LD_SO_CACHE ==="
ls -la /tmp/m4143329_audit2/squashfs_root/etc/ld.so.cache 2>&1 || echo "NO ld.so.cache in squashfs"
ldconfig -p -C /tmp/m4143329_audit2/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd || echo "No systemd entries"

echo ""
echo "=== KEY DIRECTORIES ==="
ls -la /tmp/m4143329_audit2/squashfs_root/etc/systemd/system/ 2>&1 | head -10
ls -la /tmp/m4143329_audit2/squashfs_root/etc/machine-id 2>&1 || echo "NO /etc/machine-id"
ls -la /tmp/m4143329_audit2/squashfs_root/etc/hostname 2>&1 || echo "NO /etc/hostname"

echo ""
echo "=== DEV ==="
ls /tmp/m4143329_audit2/squashfs_root/dev/ 2>&1 | head -20

echo ""
echo "=== RUN ==="
ls -la /tmp/m4143329_audit2/squashfs_root/run/ 2>&1 | head -10

echo ""
echo "=== SYSTEMD UNITS ==="
ls /tmp/m4143329_audit2/squashfs_root/usr/lib/systemd/system/ 2>&1 | head -30

echo ""
echo "=== SYSTEMD TARGETS ==="
ls /tmp/m4143329_audit2/squashfs_root/usr/lib/systemd/system/*.target 2>&1 | head -10

echo ""
echo "DONE - cleanup"
umount /tmp/m4143329_audit2/squashfs_root 2>/dev/null || true
losetup -D 2>/dev/null || true
