#!/bin/bash
set -e

echo "=== Setting up Live rootfs squashfs ==="
rm -rf /tmp/live-squashfs
mkdir -p /tmp/live-squashfs

# Check if we already have the M4.14 extracted files
if [ -d /tmp/m414_iso_extract ] && [ -f /tmp/m414_iso_extract/marklinux/x86_64/airootfs.sfs ]; then
    echo "Using existing M4.14 extraction..."
    cp /tmp/m414_iso_extract/marklinux/x86_64/airootfs.sfs /tmp/live-squashfs/airootfs.sfs
else
    echo "Extracting M4.14 ISO..."
    rm -rf /tmp/m414_iso_extract
    mkdir -p /tmp/m414_iso_extract
    xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.iso -osirrox on -extract / /tmp/m414_iso_extract/ 2>&1 | tail -2
    cp /tmp/m414_iso_extract/marklinux/x86_64/airootfs.sfs /tmp/live-squashfs/airootfs.sfs
fi

echo ""
echo "=== Live rootfs squashfs ==="
ls -la /tmp/live-squashfs/airootfs.sfs
echo ""
echo "=== File type ==="
file /tmp/live-squashfs/airootfs.sfs
