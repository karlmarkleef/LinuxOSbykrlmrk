#!/bin/bash
set -e
IMAGE=/tmp/manual-build3.img
truncate -s 8G $IMAGE

# Setup loop
losetup -f --show -P $IMAGE
LOOP=$(losetup -j $IMAGE | cut -d: -f1)
echo "Loop device: $LOOP"

# Partitions
sgdisk -Z $IMAGE
sgdisk -n 1:0:+100M -t 1:ef00 -c 1:MARK-EFI $IMAGE
sgdisk -n 2:0:+1M -t 2:ef02 -c 2:MARK-BIOS-BOOT $IMAGE
sgdisk -n 3:0:+4G -t 3:8300 -c 3:MARK-RECOVERY $IMAGE
sgdisk -n 4:0:0 -t 4:8300 -c 4:MARK-PERSISTENCE $IMAGE

# Refresh loop
losetup -d $LOOP
losetup -f --show -P $IMAGE
LOOP=$(losetup -j $IMAGE | cut -d: -f1)
echo "Loop device: $LOOP"

# Format
mkfs.fat -F32 ${LOOP}p1
mkfs.ext4 -F -L MARK-RECOVERY ${LOOP}p3
mkfs.ext4 -F -L MARK-PERSISTENCE ${LOOP}p4

# Get filesystem UUID
RECOVERY_UUID=$(blkid -s UUID -o value ${LOOP}p3)
echo "Recovery UUID: $RECOVERY_UUID"

# Mount partitions
EFI_MOUNT=$(mktemp -d)
RECOVERY_MOUNT=$(mktemp -d)
PERSIST_MOUNT=$(mktemp -d)

mount ${LOOP}p1 $EFI_MOUNT
mount ${LOOP}p3 $RECOVERY_MOUNT
mount ${LOOP}p4 $PERSIST_MOUNT

# Install GRUB EFI
grub-install --target x86_64-efi --efi-directory $EFI_MOUNT --bootloader-id mark --removable --no-nvram

# Install GRUB BIOS
mkdir -p $EFI_MOUNT/boot/grub
grub-install --target i386-pc --boot-directory $EFI_MOUNT --recheck $IMAGE

# Generate GRUB config on recovery partition
cat > $RECOVERY_MOUNT/boot/grub/grub.cfg <<EOF
set default=0
set timeout=10
menuentry 'Test' {
    search --no-floppy --fs-uuid --set=root $RECOVERY_UUID
    linux /boot/vmlinuz root=UUID=$RECOVERY_UUID
    initrd /boot/initrd.img
}
EOF

# Copy kernel
mkdir -p $RECOVERY_MOUNT/boot
cp /boot/vmlinuz-linux $RECOVERY_MOUNT/boot/vmlinuz-linux-recovery
cp /boot/initramfs-linux.img $RECOVERY_MOUNT/boot/initramfs-linux-recovery.img

# Populate
mkdir -p $RECOVERY_MOUNT/usr/bin
echo '#!/bin/bash\necho test' > $RECOVERY_MOUNT/usr/bin/mark-recovery
chmod +x $RECOVERY_MOUNT/usr/bin/mark-recovery

# Unmount
sync
umount $EFI_MOUNT
umount $RECOVERY_MOUNT
umount $PERSIST_MOUNT

# Detach loop
losetup -d $LOOP

# Verify
echo "=== VERIFICATION ==="
losetup -f --show -P $IMAGE
LOOP2=$(losetup -j $IMAGE | cut -d: -f1)
mount ${LOOP2}p3 /mnt/test
ls -la /mnt/test/
cat /mnt/test/usr/bin/mark-recovery
umount /mnt/test
losetup -d $LOOP2