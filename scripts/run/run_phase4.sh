#!/bin/bash
set -e

echo "=== libsystemd-core-262.2-1.so ==="
readelf -d /tmp/m4143326/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libsystemd-shared-262.2-1.so ==="
readelf -d /tmp/m4143326/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libgcc_s.so.1 ==="
readelf -d /tmp/m4143326/squashfs_root/lib64/libgcc_s.so.1 | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libm.so.6 ==="
readelf -d /tmp/m4143326/squashfs_root/lib64/libm.so.6 | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== libc.so.6 ==="
readelf -d /tmp/m4143326/squashfs_root/lib64/libc.so.6 | grep -E "NEEDED|RPATH|RUNPATH"

echo ""
echo "=== ld.so.cache ==="
ldconfig -p -C /tmp/m4143326/squashfs_root/etc/ld.so.cache 2>/dev/null | grep -i systemd

echo ""
echo "=== Library file locations ==="
ls -la /tmp/m4143326/squashfs_root/usr/lib/systemd/libsystemd-core-262.2-1.so
ls -la /tmp/m4143326/squashfs_root/usr/lib/systemd/libsystemd-shared-262.2-1.so
ls -la /tmp/m4143326/squashfs_root/lib64/libgcc_s.so.1
ls -la /tmp/m4143326/squashfs_root/lib64/libm.so.6
ls -la /tmp/m4143326/squashfs_root/lib64/libc.so.6
ls -la /tmp/m4143326/squashfs_root/lib64/ld-linux-x86-64.so.2

echo ""
echo "=== switch_root in initramfs ==="
ls -la /tmp/m4143326/initramfs_root/bin/switch_root
ls -la /tmp/m4143326/initramfs_root/usr/bin/switch_root
ls -la /tmp/m4143326/initramfs_root/usr/sbin/switch_root

echo ""
echo "=== /init line numbers around switch_root ==="
grep -n "switch_root\|LD_LIBRARY_PATH\|exec /bin/sh\|ERROR" /tmp/m4143326/initramfs_root/init

echo ""
echo "=== umount / squashfs ==="
umount /tmp/m4143326/squashfs_root 2>/dev/null || true

echo "DONE"
