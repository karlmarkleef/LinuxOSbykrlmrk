#!/bin/bash
set -euo pipefail

echo "=== New ISO El Torito structure ==="
xorriso -indev /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso -report_el_torito plain 2>&1

echo ""
echo "=== New ISO root listing ==="
xorriso -indev /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso -ls -l / 2>&1 | grep "^'"

echo ""
echo '=== Check EFI/BOOT/ directory in ISO ==='
xorriso -indev /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso -ls -l /EFI/BOOT/ 2>&1

echo ""
echo '=== Check EFI directory in ISO ==='
xorriso -indev /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso -ls -l /EFI/ 2>&1

echo ""
echo '=== Extract and verify efiboot.img ==='
xorriso -osirrox on -indev /tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.12.iso -extract /EFI/BOOT/efiboot.img /tmp/efiboot_from_iso.img 2>&1
file /tmp/efiboot_from_iso.img 2>&1
ls -la /tmp/efiboot_from_iso.img 2>&1