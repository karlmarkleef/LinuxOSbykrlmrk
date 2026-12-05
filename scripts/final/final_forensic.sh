#!/bin/bash
set -euo pipefail

echo "========================================="
echo "FINAL FORENSIC AUDIT"
echo "========================================="

ISO="/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.9.iso"

echo ""
echo "=== BASIC INFO ==="
ISO_SIZE=$(stat -c %s "$ISO")
echo "Size: $ISO_SIZE bytes ($(awk -v s=$ISO_SIZE 'BEGIN{printf "%.2f MB", s/1024/1024}'))"
echo "SHA256: $(sha256sum "$ISO" | awk '{print $1}')"

echo ""
echo "=== XORRISO ROOT LISTING ==="
xorriso -indev "$ISO" -ls -l / 2>&1 | grep "^'"

echo ""
echo "=== EFI STRUCTURE ==="
xorriso -indev "$ISO" -ls -l /EFI/BOOT 2>&1
xorriso -indev "$ISO" -ls -l /EFI/mark 2>&1

echo ""
echo "=== MARKLINUX STRUCTURE ==="
xorriso -indev "$ISO" -ls -l /marklinux 2>&1
xorriso -indev "$ISO" -ls -l /marklinux/boot/x86_64 2>&1

echo ""
echo "=== BOOT STRUCTURE ==="
xorriso -indev "$ISO" -ls -l /boot/grub 2>&1

echo ""
echo "=== EL TORITO BOOT INFO ==="
xorriso -indev "$ISO" -report_el_torito plain 2>&1

echo ""
echo "=== GRUB CONFIG (boot/grub/grub.cfg) ==="
xorriso -osirrox on -indev "$ISO" -extract /boot/grub/grub.cfg /tmp/final_grub.cfg 2>&1
cat /tmp/final_grub.cfg

echo ""
echo "=== EFI/mark/grub.cfg ==="
xorriso -osirrox on -indev "$ISO" -extract /EFI/mark/grub.cfg /tmp/final_efi_grub.cfg 2>&1
cat /tmp/final_efi_grub.cfg

echo ""
echo "=== EFI/BOOT/grub.cfg ==="
xorriso -osirrox on -indev "$ISO" -extract /EFI/BOOT/grub.cfg /tmp/final_boot_grub.cfg 2>&1
cat /tmp/final_boot_grub.cfg

echo ""
echo "=== SQUASHFS CONTENTS ==="
mkdir -p /mnt/iso_final
mount -o loop,ro "$ISO" /mnt/iso_final 2>&1
unsquashfs -s /mnt/iso_final/marklinux/x86_64/airootfs.sfs 2>&1 | grep -E "Filesystem size|Compression|Inodes"
echo ""
unsquashfs -ll /mnt/iso_final/marklinux/x86_64/airootfs.sfs 2>&1
umount /mnt/iso_final 2>/dev/null || true