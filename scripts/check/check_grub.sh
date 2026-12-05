#!/bin/bash
LOOP=$(losetup -f --show -P /mnt/h/LinuxOSbykrlmrk/build/recovery-usb/mark-recovery.img)
echo "Loop device: $LOOP"
mkdir -p /mnt/test
mount ${LOOP}p1 /mnt/test
ls -la /mnt/test/EFI/
cat /mnt/test/EFI/mark/grub.cfg 2>&1
umount /mnt/test
losetup -d $LOOP