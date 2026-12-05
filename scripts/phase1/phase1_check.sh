#!/bin/bash
set -e

echo "=== PHASE 1 - INITRAMFS ARTIFACTS ==="

echo ""
echo "=== CHROOT BINARY ELF METADATA ==="
file /tmp/m4143329/initramfs_root/usr/sbin/chroot
readelf -h /tmp/m4143329/initramfs_root/usr/sbin/chroot | head -12

echo ""
echo "=== CHROOT DYNAMIC DEPENDENCIES ==="
readelf -d /tmp/m4143329/initramfs_root/usr/sbin/chroot

echo ""
echo "=== CHROOT FILE LOCATIONS ==="
ls -la /tmp/m4143329/initramfs_root/usr/sbin/chroot
ls -la /tmp/m4143329/initramfs_root/lib64/libc.so.6
ls -la /tmp/m4143329/initramfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143329/initramfs_root/lib64/ld-linux-x86-64.so.2

echo ""
echo "=== SWITCH_ROOT BINARY ==="
file /tmp/m4143329/initramfs_root/bin/switch_root
readelf -d /tmp/m4143329/initramfs_root/bin/switch_root | grep NEEDED

echo ""
echo "=== INITRAMFS LD_SO_CACHE ==="
ls -la /tmp/m4143329/initramfs_root/etc/ld.so.cache 2>&1 || echo "NO ld.so.cache in initramfs"

echo ""
echo "=== PHASE 1 - SQUASHFS ARTIFACTS ==="

# Extract squashfs
rm -rf /tmp/m4143329/squashfs_root
mkdir -p /tmp/m4143329/squashfs_root
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.8.iso -osirrox on -extract /marklinux/x86_64/airootfs.sfs /tmp/m4143329/airootfs.sfs 2>&1 | tail -1

losetup -D 2>/dev/null || true
sleep 1
LOOP=$(losetup -f --show /tmp/m4143329/airootfs.sfs 2>&1)
echo "Loop device: $LOOP"
mount -o ro $LOOP /tmp/m4143329/squashfs_root 2>&1
echo "Squashfs mounted"

echo ""
echo "=== SYSTEMD ELF METADATA ==="
file /tmp/m4143329/squashfs_root/usr/lib/systemd/systemd
readelf -d /tmp/m4143329/squashfs_root/usr/lib/systemd/systemd | grep NEEDED
readelf -d /tmp/m4143329/squashfs_root/usr/lib/systemd/systemd | grep -E "RPATH|RUNPATH"

echo ""
echo "=== LIBCORE ELF METADATA ==="
readelf -d /tmp/m4143329/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep NEEDED
readelf -d /tmp/m4143329/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep -E "RPATH|RUNPATH"

echo ""
echo "=== LIBSHARED ELF METADATA ==="
readelf -d /tmp/m4143329/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep NEEDED
readelf -d /tmp/m4143329/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep -E "RPATH|RUNPATH"

echo ""
echo "=== LIBGCC_LIBC ==="
readelf -d /tmp/m4143329/squashfs_root/lib64/libgcc_s.so.1 | grep NEEDED
readelf -d /tmp/m4143329/squashfs_root/lib64/libc.so.6 | grep NEEDED
readelf -d /tmp/m4143329/squashfs_root/lib64/ld-linux-x86-64.so.2 | grep NEEDED

echo ""
echo "=== FILE LOCATIONS ==="
ls -la /tmp/m4143329/squashfs_root/usr/lib/systemd/systemd
ls -la /tmp/m4143329/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so
ls -la /tmp/m4143329/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so
ls -la /tmp/m4143329/squashfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143329/squashfs_root/lib64/libc.so.6
ls -la /tmp/m4143329/squashfs_root/lib64/ld-linux-x86-64.so.2

echo ""
echo "=== LD_SO_CACHE IN SQUASHFS ==="
ls -la /tmp/m4143329/squashfs_root/etc/ld.so.cache 2>&1 || echo "NO ld.so.cache"
ldconfig -p -C /tmp/m4143329/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd || echo "No systemd entries in cache"

echo ""
echo "=== KERNEL MODULES ==="
ls /tmp/m4143329/squashfs_root/usr/lib/modules/ 2>&1

echo ""
echo "DONE - cleanup"
umount /tmp/m4143329/squashfs_root 2>/dev/null || true
losetup -D 2>/dev/null || true
