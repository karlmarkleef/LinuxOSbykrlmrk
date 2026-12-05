#!/bin/bash
rm -rf /tmp/m414331-verify
mkdir -p /tmp/m414331-verify/extract
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.3.1.iso -osirrox on -extract /marklinux/boot/x86_64/initramfs-linux.img /tmp/m414331-verify/initramfs-linux.img 2>&1 | tail -2

echo ""
echo "=== Initramfs files from final ISO ==="
gzip -dc /tmp/m414331-verify/initramfs-linux.img | cpio -itv 2>&1 | grep -E "(init|bin/sh|lib64/ld-linux|lib64/libc|lib/ld-linux|lib/libc)"

echo ""
echo "=== ELF interpreter check ==="
rm -rf /tmp/m414331-verify/root
mkdir -p /tmp/m414331-verify/root
cd /tmp/m414331-verify/root
gzip -dc /tmp/m414331-verify/initramfs-linux.img | cpio -id 2>&1 | tail -1

echo ""
echo "=== /bin/sh ELF info ==="
readelf -l /tmp/m414331-verify/root/bin/sh 2>&1 | grep -A2 INTERP
readelf -d /tmp/m414331-verify/root/bin/sh 2>&1 | grep NEEDED

echo ""
echo "=== Execution test ==="
/tmp/m414331-verify/root/lib64/ld-linux-x86-64.so.2 --library-path /tmp/m414331-verify/root/lib64:/tmp/m414331-verify/root/lib /tmp/m414331-verify/root/bin/sh -c "echo M414331_INITRAMFS_OK" > /tmp/final_sh_test.txt 2>&1
echo "exit_code=$?"
cat /tmp/final_sh_test.txt 2>/dev/null || echo "NO_OUTPUT"