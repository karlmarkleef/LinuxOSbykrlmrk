#!/bin/bash
set -e

echo "============================================"
echo "M4.14.3.3.2.7 - switch_root Execution Semantics"
echo "============================================"

# Extract artifacts
rm -rf /tmp/m4143327_audit
mkdir -p /tmp/m4143327_audit/initramfs_root

echo "=== Extracting initramfs from ISO ==="
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m4143327_audit/initramfs-linux.img 2>&1 | tail -1

cd /tmp/m4143327_audit/initramfs_root
gzip -dc /tmp/m4143327_audit/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo ""
echo "=== Extracting squashfs from ISO ==="
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.2.2.iso -osirrox on -extract /marklinux/x86_64/airootfs.sfs /tmp/m4143327_audit/airootfs.sfs 2>&1 | tail -1

echo ""
echo "=== Mounting squashfs ==="
mkdir -p /tmp/m4143327_audit/squashfs_root
losetup -D 2>/dev/null || true
sleep 1
LOOP=$(losetup -f --show /tmp/m4143327_audit/airootfs.sfs 2>&1)
echo "Loop device: $LOOP"
mount -o ro $LOOP /tmp/m4143327_audit/squashfs_root 2>&1
echo "Squashfs mounted"

echo ""
echo "=== switch_root binary identification ==="
echo "File:"
file /tmp/m4143327_audit/initramfs_root/bin/switch_root
echo ""
echo "All three copies:"
ls -la /tmp/m4143327_audit/initramfs_root/bin/switch_root
ls -la /tmp/m4143327_audit/initramfs_root/usr/bin/switch_root
ls -la /tmp/m4143327_audit/initramfs_root/usr/sbin/switch_root
echo ""
echo "MD5 checksums:"
md5sum /tmp/m4143327_audit/initramfs_root/bin/switch_root /tmp/m4143327_audit/initramfs_root/usr/bin/switch_root /tmp/m4143327_audit/initramfs_root/usr/sbin/switch_root

echo ""
echo "=== ELF header ==="
readelf -h /tmp/m4143327_audit/initramfs_root/bin/switch_root

echo ""
echo "=== Dynamic section ==="
readelf -d /tmp/m4143327_audit/initramfs_root/bin/switch_root

echo ""
echo "=== Dynamic symbols (imported functions, UND) ==="
readelf -s /tmp/m4143327_audit/initramfs_root/bin/switch_root | awk '$1 ~ /^[0-9]+:$/ && $NF ~ /@/' | head -50

echo ""
echo "=== Strings (Debian package info) ==="
strings /tmp/m4143327_audit/initramfs_root/bin/switch_root | grep -i "debian\|util-linux\|version\|package"

echo ""
echo "=== Strings (usage/error messages) ==="
strings /tmp/m4143327_audit/initramfs_root/bin/switch_root | grep -i "failed\|execute\|change root\|directory\|usage\|switch_root\|arguments\|not enough"

echo ""
echo "=== Disassembly - PLT entries ==="
objdump -d /tmp/m4143327_audit/initramfs_root/bin/switch_root > /tmp/m4143327_audit/switch_root.dis 2>&1
echo "Disassembly lines: $(wc -l < /tmp/m4143327_audit/switch_root.dis)"
echo ""
echo "=== PLT function calls ==="
grep -E "<.*@plt>:" /tmp/m4143327_audit/switch_root.dis

echo ""
echo "=== /init line-by-line (critical sections) ==="
grep -n "exec switch_root\|exec /bin/sh\|LD_LIBRARY_PATH\|switch_root invocation\|switch_root returned\|target init verified\|command found\|ERROR:" /tmp/m4143327_audit/initramfs_root/init

echo ""
echo "=== /init full script (numbered) ==="
cat -n /tmp/m4143327_audit/initramfs_root/init

echo ""
echo "=== systemd dependency chain ==="
echo "systemd NEEDED:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/systemd | grep NEEDED
echo ""
echo "systemd RUNPATH/RPATH:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/systemd | grep -E "RPATH|RUNPATH"
echo ""
echo "libsystemd-core NEEDED:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep NEEDED
echo ""
echo "libsystemd-core RUNPATH/RPATH:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep -E "RPATH|RUNPATH"
echo ""
echo "libsystemd-shared NEEDED:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep NEEDED
echo ""
echo "libsystemd-shared RUNPATH/RPATH:"
readelf -d /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep -E "RPATH|RUNPATH"
echo ""
echo "ld.so.cache systemd entries:"
ldconfig -p -C /tmp/m4143327_audit/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd

echo ""
echo "=== Library file locations ==="
ls -la /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so
ls -la /tmp/m4143327_audit/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so
ls -la /tmp/m4143327_audit/squashfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143327_audit/squashfs_root/lib64/libm.so.6
ls -la /tmp/m4143327_audit/squashfs_root/lib64/libc.so.6

# Cleanup
umount /tmp/m4143327_audit/squashfs_root 2>/dev/null || true
losetup -D 2>/dev/null || true

echo ""
echo "=== ALL ANALYSIS COMPLETE ==="
