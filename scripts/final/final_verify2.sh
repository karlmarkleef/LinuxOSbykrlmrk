#!/bin/bash
rm -rf /tmp/m41433-final-verify/root
mkdir -p /tmp/m41433-final-verify/root
cd /tmp/m41433-final-verify/root
gzip -dc /tmp/m41433-final-verify/initramfs-linux.img | cpio -id 2>&1

echo "=== ELF header checks ==="
echo "--- /bin/sh ---"
readelf -h /tmp/m41433-final-verify/root/bin/sh 2>&1 | head -8
readelf -l /tmp/m41433-final-verify/root/bin/sh 2>&1 | grep -A1 INTERP
readelf -d /tmp/m41433-final-verify/root/bin/sh 2>&1 | grep NEEDED
echo ""
echo "--- ld-linux-x86-64.so.2 ---"
readelf -h /tmp/m41433-final-verify/root/lib64/ld-linux-x86-64.so.2 2>&1 | head -8
echo ""
echo "--- libc.so.6 ---"
readelf -h /tmp/m41433-final-verify/root/lib64/libc.so.6 2>&1 | head -8
readelf -d /tmp/m41433-final-verify/root/lib64/libc.so.6 2>&1 | grep NEEDED
echo ""
echo "=== Symlinks check ==="
find /tmp/m41433-final-verify/root -type l 2>&1
echo "(no symlinks found if empty above)"
echo ""
echo "=== Execution test ==="
/tmp/m41433-final-verify/root/lib64/ld-linux-x86-64.so.2 --library-path /tmp/m41433-final-verify/root/lib64:/tmp/m41433-final-verify/root/lib /tmp/m41433-final-verify/root/bin/sh -c "echo FINAL_ISO_INITRAMFS_OK" > /tmp/final_sh_test.txt 2>&1
echo "exit_code=$?"
cat /tmp/final_sh_test.txt 2>/dev/null || echo "NO_OUTPUT"