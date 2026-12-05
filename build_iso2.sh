#!/bin/bash
set -e

echo "=== Setting up Live rootfs squashfs ==="
rm -rf /tmp/live-squashfs /tmp/m414_iso_extract
mkdir -p /tmp/live-squashfs /tmp/m414_iso_extract

echo "Extracting M4.14 ISO..."
xorriso -indev /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.iso -osirrox on -extract / /tmp/m414_iso_extract/ 2>&1 | tail -2

cp /tmp/m414_iso_extract/marklinux/x86_64/airootfs.sfs /tmp/live-squashfs/airootfs.sfs

echo ""
echo "=== Live rootfs squashfs ==="
ls -la /tmp/live-squashfs/airootfs.sfs
file /tmp/live-squashfs/airootfs.sfs

echo ""
echo "=== Building ISO ==="
cd /mnt/h/LinuxOSbykrlmrk
./target/release/mark-recovery-usb iso --image /mnt/h/LinuxOSbykrlmrk/build/mark-recovery-build-final/mark-recovery.img --output /mnt/h/LinuxOSbykrlmrk/builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.14.3.iso --verbose --hybrid 2>&1
