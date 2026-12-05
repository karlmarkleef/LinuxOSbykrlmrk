#!/bin/bash
echo "=== M4.14 GRUB config (first 100 lines) ==="
head -100 /tmp/m414_iso/extract/boot/grub/grub.cfg
echo ""
echo "=== M4.14.3 GRUB config (first 100 lines) ==="
head -100 /tmp/m4143_iso/extract/boot/grub/grub.cfg
echo ""
echo "=== M4.14 EFI GRUB config ==="
cat /tmp/m414_iso/extract/EFI/BOOT/grub.cfg 2>/dev/null || echo "NOT FOUND"
echo ""
echo "=== M4.14.3 EFI GRUB config ==="
cat /tmp/m4143_iso/extract/EFI/BOOT/grub.cfg 2>/dev/null || echo "NOT FOUND"
