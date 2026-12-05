#!/bin/bash
set -e

echo "============================================"
echo "M4.14.3.3.2.9 - PHASE 1 & 2 - Artifact Identity & /init Analysis"
echo "============================================"

rm -rf /tmp/m4143329_audit
mkdir -p /tmp/m4143329_audit/initramfs_root

echo "[1] Extracting initramfs from ISO..."
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.8.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143329_audit/initramfs-linux.img 2>&1 | tail -1

cd /tmp/m4143329_audit/initramfs_root
gzip -dc /tmp/m4143329_audit/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo ""
echo "=== CHROOT BINARY ==="
ls -la /tmp/m4143329_audit/initramfs_root/usr/sbin/chroot
file /tmp/m4143329_audit/initramfs_root/usr/sbin/chroot
readelf -d /tmp/m4143329_audit/initramfs_root/usr/sbin/chroot

echo ""
echo "=== SWITCH_ROOT BINARY ==="
ls -la /tmp/m4143329_audit/initramfs_root/bin/switch_root
file /tmp/m4143329_audit/initramfs_root/bin/switch_root
readelf -d /tmp/m4143329_audit/initramfs_root/bin/switch_root | grep NEEDED

echo ""
echo "=== LIBC/LD ==="
ls -la /tmp/m4143329_audit/initramfs_root/lib64/libc.so.6
ls -la /tmp/m4143329_audit/initramfs_root/lib64/ld-linux-x86-64.so.2
readelf -d /tmp/m4143329_audit/initramfs_root/lib64/libc.so.6 | grep NEEDED

echo ""
echo "=== LD_SO_CACHE ==="
ls -la /tmp/m4143329_audit/initramfs_root/etc/ld.so.cache 2>&1 || echo "NO ld.so.cache in initramfs"

echo ""
echo "[2] Extracting squashfs from ISO..."
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.8.iso -osirrox on -extract /marklinux/x86_64/airootfs.sfs /tmp/m4143329_audit/airootfs.sfs 2>&1 | tail -1

mkdir -p /tmp/m4143329_audit/squashfs_root
losetup -D 2>/dev/null || true
sleep 1
LOOP=$(losetup -f --show /tmp/m4143329_audit/airootfs.sfs 2>&1)
echo "Loop device: $LOOP"
mount -o ro $LOOP /tmp/m4143329_audit/squashfs_root 2>&1
echo "Squashfs mounted"

echo ""
echo "=== SYSTEMD ELF ==="
file /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/systemd
readelf -d /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/systemd | grep NEEDED
readelf -d /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/systemd | grep -E "RPATH|RUNPATH"

echo ""
echo "=== LIBCORE ELF ==="
readelf -d /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep NEEDED
readelf -d /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep -E "RPATH|RUNPATH"

echo ""
echo "=== LIBSHARED ELF ==="
readelf -d /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep NEEDED
readelf -d /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep -E "RPATH|RUNPATH"

echo ""
echo "=== FILE LOCATIONS ==="
ls -la /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/systemd
ls -la /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so
ls -la /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so
ls -la /tmp/m4143329_audit/squashfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143329_audit/squashfs_root/lib64/libc.so.6
ls -la /tmp/m4143329_audit/squashfs_root/lib64/ld-linux-x86-64.so.2

echo ""
echo "=== LD_SO_CACHE ==="
ls -la /tmp/m4143329_audit/squashfs_root/etc/ld.so.cache 2>&1 || echo "NO ld.so.cache"
ldconfig -p -C /tmp/m4143329_audit/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd || echo "No systemd entries in cache"

echo ""
echo "=== KERNEL MODULES ==="
ls /tmp/m4143329_audit/squashfs_root/usr/lib/modules/ 2>&1

echo ""
echo "=== PACMAN PACKAGES ==="
ls /tmp/m4143329_audit/squashfs_root/var/lib/pacman/local/ 2>/dev/null | wc -l

echo ""
echo "=== /dev IN SQUASHFS ==="
ls /tmp/m4143329_audit/squashfs_root/dev/ 2>&1 | head -20

echo ""
echo "=== /etc/systemd SYSTEM ==="
ls /tmp/m4143329_audit/squashfs_root/etc/systemd/system/ 2>&1 | head -20

echo ""
echo "=== SYSTEMD UNIT FILES ==="
ls /tmp/m4143329_audit/squashfs_root/usr/lib/systemd/system/ 2>&1 | head -30

echo ""
echo "DONE - cleanup"
umount /tmp/m4143329_audit/squashfs_root 2>/dev/null || true
losetup -D 2>/dev/null || true
