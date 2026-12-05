#!/bin/bash
echo "=== EFI directory tree ==="
ls -laR /tmp/m414331-forensic/extract/efi/ 2>&1
echo ""
echo "=== BOOT directory tree ==="
ls -laR /tmp/m414331-forensic/extract/boot/ 2>&1
echo ""
echo "=== marklinux directory tree ==="
ls -laR /tmp/m414331-forensic/extract/marklinux/ 2>&1
echo ""
echo "=== System directory tree ==="
ls -laR /tmp/m414331-forensic/extract/System/ 2>&1