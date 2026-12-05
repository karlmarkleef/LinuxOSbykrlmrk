#!/bin/bash
set -e

echo "============================================"
echo "INVESTIGATION A - Dynamic Linker Analysis"
echo "============================================"

# Extract artifacts
rm -rf /tmp/m4143324_audit
mkdir -p /tmp/m4143324_audit
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/x86_64/airootfs.sfs /tmp/m4143324_audit/airootfs.sfs 2>&1 | tail -1
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143324_audit/initramfs-linux.img 2>&1 | tail -1

# Extract initramfs
mkdir -p /tmp/m4143324_audit/initramfs_root
cd /tmp/m4143324_audit/initramfs_root
gzip -dc /tmp/m4143324_audit/initramfs-linux.img | cpio -id 2>&1 | tail -1

# Mount squashfs
mkdir -p /tmp/m4143324_audit/squashfs_root
losetup -D 2>/dev/null || true
sleep 1
LOOP=$(losetup -f --show /tmp/m4143324_audit/airootfs.sfs 2>&1)
echo "Loop device: $LOOP"
mount -o ro $LOOP /tmp/m4143324_audit/squashfs_root 2>&1
echo "Squashfs mounted"

echo ""
echo "=== systemd NEEDED/RPATH/RUNPATH ==="
readelf -d /tmp/m4143324_audit/squashfs_root/usr/lib/systemd/systemd | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libsystemd-core NEEDED/RPATH/RUNPATH ==="
readelf -d /tmp/m4143324_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libsystemd-shared NEEDED/RPATH/RUNPATH ==="
readelf -d /tmp/m4143324_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libm NEEDED/RPATH/RUNPATH ==="
readelf -d /tmp/m4143324_audit/squashfs_root/lib64/libm.so.6 | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== ld.so.cache systemd entries ==="
ldconfig -p -C /tmp/m4143324_audit/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd

echo ""
echo "=== Library locations ==="
ls -la /tmp/m4143324_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so
ls -la /tmp/m4143324_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so
ls -la /tmp/m4143324_audit/squashfs_root/lib64/libm.so.6
ls -la /tmp/m4143324_audit/squashfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143324_audit/squashfs_root/lib64/libc.so.6

echo ""
echo "============================================"
echo "INVESTIGATION B - /init Script Analysis"
echo "============================================"

echo ""
echo "=== Full /init script ==="
cat /tmp/m4143324_audit/initramfs_root/init

echo ""
echo "=== LD_LIBRARY_PATH in /init ==="
grep -n "LD_LIBRARY_PATH" /tmp/m4143324_audit/initramfs_root/init

echo ""
echo "=== switch_root invocation in /init ==="
grep -n "switch_root" /tmp/m4143324_audit/initramfs_root/init

echo ""
echo "=== switch_root binary check ==="
file /tmp/m4143324_audit/initramfs_root/bin/switch_root
readelf -d /tmp/m4143324_audit/initramfs_root/bin/switch_root | grep NEEDED

echo ""
echo "============================================"
echo "INVESTIGATION D - Kernel Provenance"
echo "============================================"

echo ""
echo "=== Kernel file info ==="
file /tmp/m4143324_audit/vmlinuz-linux

echo ""
echo "=== Kernel modules in squashfs ==="
ls /tmp/m4143324_audit/squashfs_root/usr/lib/modules/ 2>/dev/null

echo ""
echo "=== Pacman database ==="
ls /tmp/m4143324_audit/squashfs_root/var/lib/pacman/local/ 2>/dev/null | head -10
echo "..."
ls /tmp/m4143324_audit/squashfs_root/var/lib/pacman/local/ 2>/dev/null | wc -l

echo ""
echo "============================================"
echo "INVESTIGATION E - Build Artifact Timestamps"
echo "============================================"

echo ""
echo "=== ISO artifacts ==="
ls -la --time-style=full-iso /tmp/m4143324_audit/vmlinuz-linux /tmp/m4143324_audit/initramfs-linux.img /tmp/m4143324_audit/airootfs.sfs

echo ""
echo "=== Build directory ==="
ls -la --time-style=full-iso /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final/
ls -la --time-style=full-iso /mnt/h/LinuxOSbykrlmrk/build/recovery-usb/

echo ""
echo "=== All ISOs ==="
ls -la --time-style=full-iso /mnt/h/LinuxOSbykrlmrk/builds/iso/

# Cleanup
umount /tmp/m4143324_audit/squashfs_root 2>/dev/null || true
losetup -D 2>/dev/null || true

echo ""
echo "=== ALL CHECKS COMPLETE ==="
