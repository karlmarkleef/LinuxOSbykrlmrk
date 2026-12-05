#!/bin/bash
set -euo pipefail

ISO="/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.9.iso"

echo "========================================="
echo "FORENSIC AUDIT OF NEW ISO: $ISO"
echo "========================================="
echo ""
echo "File size: $(stat -c %s "$ISO") bytes ($(stat -c %s "$ISO" | awk '{printf "%.2f MB", $1/1024/1024}'))"
echo "SHA256: $(sha256sum "$ISO" | awk '{print $1}')"
echo ""

echo "=== XORRISO INSPECTION ==="
xorriso -indev "$ISO" -ls -l / 2>&1 | head -20

echo ""
echo "=== EFI DIRECTORY ==="
xorriso -indev "$ISO" -ls -l /EFI 2>&1
xorriso -indev "$ISO" -ls -l /EFI/BOOT 2>&1

echo ""
echo "=== MARKLINUX DIRECTORY ==="
xorriso -indev "$ISO" -ls -l /marklinux 2>&1 || echo "No /marklinux dir"
xorriso -indev "$ISO" -ls -l /marklinux/boot 2>&1 || echo "No /marklinux/boot dir"
xorriso -indev "$ISO" -ls -l /marklinux/boot/x86_64 2>&1 || echo "No /marklinux/boot/x86_64 dir"

echo ""
echo "=== BOOT DIRECTORY ==="
xorriso -indev "$ISO" -ls -l /boot 2>&1 || echo "No /boot dir"

echo ""
echo "=== EL TORITO BOOT INFO ==="
xorriso -indev "$ISO" -report_el_torito plain 2>&1

echo ""
echo "=== GRUB CONFIG EXTRACTION ==="
xorriso -osirrox on -indev "$ISO" -extract /boot/grub/grub.cfg /tmp/new_grub.cfg 2>&1
cat /tmp/new_grub.cfg

echo ""
echo "=== EFI MARK GRUB CONFIG ==="
xorriso -osirrox on -indev "$ISO" -extract /EFI/mark/grub.cfg /tmp/new_efi_grub.cfg 2>&1
cat /tmp/new_efi_grub.cfg

echo ""
echo "=== EFI BOOT GRUB CONFIG ==="
xorriso -osirrox on -indev "$ISO" -extract /EFI/BOOT/grub.cfg /tmp/new_boot_grub.cfg 2>&1
cat /tmp/new_boot_grub.cfg