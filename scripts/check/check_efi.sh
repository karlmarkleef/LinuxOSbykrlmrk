#!/bin/bash
LOOP=$(losetup -f --show -P /mnt/h/LinuxOSbykrlmrk/build/recovery-usb/mark-recovery.img)
echo "Loop device: $LOOP"
mkdir -p /mnt/test
mount ${LOOP}p1 /mnt/test
find /mnt/test -type f 2>/dev/null
umount /mnt/test
losetup -d $LOOP