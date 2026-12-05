#!/bin/bash
set -e

echo "============================================"
echo "M4.14.3.3.2.7 - Complete Analysis"
echo "============================================"

# Extract everything
rm -rf /tmp/m4143327_audit
mkdir -p /tmp/m4143327_audit/initramfs_root

echo "[1/6] Extracting initramfs..."
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143327_audit/initramfs-linux.img 2>&1 | tail -1
cd /tmp/m4143327_audit/initramfs_root
gzip -dc /tmp/m4143327_audit/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo "[2/6] Extracting squashfs..."
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/x86_64/airootfs.sfs /tmp/m4143327_audit/airootfs.sfs 2>&1 | tail -1

echo "[3/6] Mounting squashfs..."
mkdir -p /tmp/m4143327_audit/squashfs_root
losetup -D 2>/dev/null || true
sleep 1
LOOP=$(losetup -f --show /tmp/m4143327_audit/airootfs.sfs 2>&1)
mount -o ro $LOOP /tmp/m4143327_audit/squashfs_root 2>&1

echo "[4/6] Analyzing switch_root disassembly..."
objdump -d /tmp/m4143327_audit/initramfs_root/bin/switch_root > /tmp/m4143327_audit/switch_root.dis 2>&1

echo "=== switch_root PLT calls ==="
grep "call.*@plt" /tmp/m4143327_audit/switch_root.dis

echo ""
echo "=== switch_root: does it call fork? ==="
grep -c "call.*fork@plt" /tmp/m4143327_audit/switch_root.dis
grep -n "call.*fork@plt" /tmp/m4143327_audit/switch_root.dis

echo ""
echo "=== switch_root: does it call execv? ==="
grep -n "call.*execv@plt" /tmp/m4143327_audit/switch_root.dis

echo ""
echo "=== switch_root: context around fork call ==="
grep -B10 -A10 "call.*fork@plt" /tmp/m4143327_audit/switch_root.dis

echo ""
echo "=== switch_root: context around execv call ==="
grep -B10 -A10 "call.*execv@plt" /tmp/m4143327_audit/switch_root.dis

echo ""
echo "[5/6] systemd dependency chain..."
echo "systemd NEEDED:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/systemd | grep NEEDED
echo ""
echo "libsystemd-core NEEDED:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep NEEDED
echo ""
echo "ld.so.cache systemd entries:"
ldconfig -p -C /tmp/m4143327_audit/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd

echo ""
echo "[6/6] /init flow analysis..."
echo "Line 153: $(sed -n '153p' /tmp/m4143327_audit/initramfs_root/init)"
echo "Line 154: $(sed -n '154p' /tmp/m4143327_audit/initramfs_root/init)"
echo "Line 161: $(sed -n '161p' /tmp/m4143327_audit/initramfs_root/init)"
echo "Line 164: $(sed -n '164p' /tmp/m4143327_audit/initramfs_root/init)"
echo "Line 167: $(sed -n '167p' /tmp/m4143327_audit/initramfs_root/init)"
echo "Line 170: $(sed -n '170p' /tmp/m4143327_audit/initramfs_root/init)"

# Cleanup
umount /tmp/m4143327_audit/squashfs_root 2>/dev/null || true
losetup -D 2>/dev/null || true

echo ""
echo "=== COMPLETE ==="
