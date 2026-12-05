#!/bin/bash
# Generate file inventory for both ISOs

echo "=== M4.14 FILE INVENTORY ==="
echo "File count:"
wc -l /tmp/m414_files.txt
echo "Total extracted size (bytes):"
awk '{s+=$1} END {print s}' /tmp/m414_files.txt

echo ""
echo "=== M4.14 TOP 30 LARGEST FILES ==="
sort -rn /tmp/m414_files.txt | head -30

echo ""
echo "=== M4.14.3 FILE INVENTORY ==="
echo "File count:"
wc -l /tmp/m4143_files.txt
echo "Total extracted size (bytes):"
awk '{s+=$1} END {print s}' /tmp/m4143_files.txt

echo ""
echo "=== M4.14.3 TOP 30 LARGEST FILES ==="
sort -rn /tmp/m4143_files.txt | head -30

echo ""
echo "=== KEY FILES COMPARISON ==="
echo "M4.14 airootfs.sfs:"
grep "airootfs.sfs" /tmp/m414_files.txt
echo "M4.14.3 airootfs.sfs:"
grep "airootfs.sfs" /tmp/m4143_files.txt
echo ""
echo "M4.14 vmlinuz-linux:"
grep "vmlinuz-linux" /tmp/m414_files.txt
echo "M4.14.3 vmlinuz-linux:"
grep "vmlinuz-linux" /tmp/m4143_files.txt
echo ""
echo "M4.14 initramfs-linux.img:"
grep "initramfs-linux.img" /tmp/m414_files.txt
echo "M4.14.3 initramfs-linux.img:"
grep "initramfs-linux.img" /tmp/m4143_files.txt
echo ""
echo "M4.14 efi.img:"
grep "efi.img" /tmp/m414_files.txt
echo "M4.14.3 efi.img:"
grep "efi.img" /tmp/m4143_files.txt
