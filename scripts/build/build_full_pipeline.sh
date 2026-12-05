#!/bin/bash
set -e

losetup -D 2>/dev/null || true
sleep 1

echo "=== BUILDING RECOVERY IMAGE ==="
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build_recovery2.sh 2>&1

echo "=== VERIFYING TMP FILES ==="
ls -la /tmp/mark-recovery-initramfs.img /tmp/mark-recovery-kernel

echo "=== CHECKING INITRAMFS FOR FIXES ==="
rm -rf /tmp/initramfs_check && mkdir -p /tmp/initramfs_check/root
cd /tmp/initramfs_check/root
gzip -dc /tmp/mark-recovery-initramfs.img | cpio -id 2>&1 | tail -1
echo "LD_LIBRARY_PATH matches: $(grep -c "LD_LIBRARY_PATH" /tmp/initramfs_check/root/init)"
echo "switch_root invocation matches: $(grep -c "switch_root invocation" /tmp/initramfs_check/root/init)"
echo "target init verified matches: $(grep -c "target init verified" /tmp/initramfs_check/root/init)"
echo "Live squashfs located matches: $(grep -c "Live squashfs located" /tmp/initramfs_check/root/init)"
echo "Live root mount completed matches: $(grep -c "Live root mount completed" /tmp/initramfs_check/root/init)"

echo "=== BUILDING ISO ==="
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build_iso2.sh 2>&1

echo "=== COPYING TO VERSIONED PATH ==="
cp /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.iso /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso

echo "=== VERIFYING ISO ==="
sha256sum /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso
ls -la /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso

echo "=== EXTRACTING AND VERIFYING ISO INITRAMFS ==="
rm -rf /tmp/iso_initramfs_check && mkdir -p /tmp/iso_initramfs_check/root
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/iso_initramfs_check/initramfs-linux.img 2>&1 | tail -1
cd /tmp/iso_initramfs_check/root
gzip -dc /tmp/iso_initramfs_check/initramfs-linux.img | cpio -id 2>&1 | tail -1
echo "ISO LD_LIBRARY_PATH matches: $(grep -c "LD_LIBRARY_PATH" /tmp/iso_initramfs_check/root/init)"
echo "ISO switch_root invocation matches: $(grep -c "switch_root invocation" /tmp/iso_initramfs_check/root/init)"
echo "ISO target init verified matches: $(grep -c "target init verified" /tmp/iso_initramfs_check/root/init)"

echo "=== DONE ==="
