#!/bin/bash
LOOP=$(losetup -f --show -P /mnt/h/LinuxOSbykrlmrk/build/recovery-usb/mark-recovery.img)
echo "Loop device: $LOOP"
mkdir -p /mnt/test
mount ${LOOP}p3 /mnt/test
cat /mnt/test/boot/grub/grub.cfg 2>&1
umount /mnt/test
losetup -d $LOOP