#!/bin/bash
set -euo pipefail

ISO="/tmp/Mark-Linux-0.0.3_dev-021226_11911-M4.13.2.9.iso"

echo "========================================="
echo "SQUASHFS FORENSIC AUDIT"
echo "========================================="

# Mount ISO and extract squashfs
mkdir -p /mnt/iso_forensic
mount -o loop,ro "$ISO" /mnt/iso_forensic 2>&1

echo ""
echo "=== Squashfs file info ==="
ls -la /mnt/iso_forensic/recovery/recovery.sfs
file /mnt/iso_forensic/recovery/recovery.sfs

echo ""
echo "=== Squashfs summary ==="
unsquashfs -s /mnt/iso_forensic/recovery/recovery.sfs 2>&1

echo ""
echo "=== Squashfs full listing ==="
unsquashfs -ll /mnt/iso_forensic/recovery/recovery.sfs 2>&1 | head -200

echo ""
echo "=== Count files ==="
unsquashfs -ll /mnt/iso_forensic/recovery/recovery.sfs 2>&1 | wc -l

umount /mnt/iso_forensic 2>/dev/null || true